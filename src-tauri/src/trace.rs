//! Match only newly created, byte-identical copies of a vendor uninstaller in Temp.
//! No persistent inventory of unrelated programs or temporary files.
use crate::cleanup::{self, Item};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

pub const CATEGORY: &str = "Copie du désinstalleur";
const MAX: u64 = 128 * 1024 * 1024;
const MAX_CANDIDATES: usize = 1024;

#[derive(Default)]
pub struct Snapshot {
    root: PathBuf,
    size: u64,
    hash: String,
    existing: HashSet<String>,
    pub(crate) shortcuts: Vec<crate::shortcuts::Proof>,
    pub(crate) machine: Option<crate::machine_key::Proof>,
    pub(crate) machine_data: Option<crate::machine_key::data::Proof>,
    pub(crate) user_tree: Option<crate::registry::tree::Proof>,
    pub(crate) user_alias: Option<crate::registry::alias::Proof>,
    pub(crate) values: Vec<crate::registry::value::Proof>,
    pub(crate) residues: Option<crate::residue::Proof>,
    pub(crate) companions: Option<[String; 3]>,
}
fn candidate(root: &Path, path: &Path) -> Option<String> {
    if path.parent() != Some(root) || !path.extension()?.eq_ignore_ascii_case("exe") {
        return None;
    }
    let name = path.file_name()?.to_str()?.to_lowercase();
    name.contains("unins").then_some(name)
}
// The top level of TEMP may have tens of thousands of unrelated entries.
// Never silently treat an incomplete baseline as an empty one.
fn baseline(
    root: &Path,
    entries: impl Iterator<Item = std::io::Result<PathBuf>>,
) -> Option<HashSet<String>> {
    let mut existing = HashSet::new();
    for entry in entries {
        if let Some(name) = candidate(root, &entry.ok()?) {
            existing.insert(name);
            if existing.len() > MAX_CANDIDATES {
                return None;
            }
        }
    }
    Some(existing)
}
pub(crate) fn hash_file(path: &Path, size: u64) -> Option<String> {
    if !(1..=MAX).contains(&size) || !cleanup::plain(path) {
        return None;
    }
    let mut file = fs::File::open(path).ok()?.take(size + 1);
    let mut hash = Sha256::new();
    let mut chunk = [0u8; 65536];
    let mut read = 0;
    loop {
        if crate::cancelled() {
            return None;
        }
        let n = file.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        read += n as u64;
        hash.update(&chunk[..n]);
    }
    (read == size).then(|| {
        use std::fmt::Write as _;
        let mut digest = String::with_capacity(64);
        for b in hash.finalize() {
            write!(&mut digest, "{b:02x}").expect("write string");
        }
        digest
    })
}
impl Snapshot {
    // msiexec.exe belongs to Windows. A Windows Installer receipt can
    // retain app-specific settings and history, never msiexec itself.
    pub(crate) fn for_msi(app: &crate::inventory::App) -> Option<Self> {
        if app.kind != "MSI" {
            return None;
        }
        let values = crate::registry::value::capture(app);
        let user_tree = crate::registry::tree::capture(app);
        let residues = crate::residue::capture(app);
        (!values.is_empty() || user_tree.is_some() || residues.is_some()).then_some(Self {
            residues,
            values,
            user_tree,
            ..Self::default()
        })
    }

    pub fn capture(exe: &Path) -> Option<Self> {
        Self::at(exe, std::env::temp_dir())
    }
    fn at(exe: &Path, root: PathBuf) -> Option<Self> {
        if !cleanup::plain(&root)
            || !cleanup::plain(exe)
            || !exe.is_file()
            || !exe.extension()?.eq_ignore_ascii_case("exe")
        {
            return None;
        }
        let size = exe.metadata().ok()?.len();
        let hash = hash_file(exe, size)?;
        let existing = baseline(
            &root,
            fs::read_dir(&root)
                .ok()?
                .map(|entry| entry.map(|e| e.path())),
        )?;
        Some(Self {
            root,
            size,
            hash,
            existing,
            ..Self::default()
        })
    }
    pub(crate) fn capture_machine(&mut self, app: &crate::inventory::App) {
        self.machine = crate::machine_key::capture(app);
        self.machine_data = self
            .machine
            .as_ref()
            .and_then(|p| crate::machine_key::data::capture(p, app));
    }
    pub(crate) fn capture_shortcuts(&mut self, app: &crate::inventory::App) {
        self.shortcuts = crate::shortcuts::capture(app);
        self.user_alias = crate::registry::alias::capture(app);
        self.values = crate::registry::value::capture(app);
    }
    pub(crate) fn capture_options(&mut self, exe: &Path) {
        if let Some(dir) = exe.parent() {
            if let Some(hashes) = crate::reviewed::companion_hashes(dir) {
                if hashes[0] == self.hash {
                    self.companions = Some(hashes);
                }
            }
        }
    }

    pub fn extend(&self, out: &mut Vec<Item>) {
        if self.size == 0 || !cleanup::plain(&self.root) {
            return;
        }
        let Ok(entries) = fs::read_dir(&self.root) else {
            return;
        };
        let mut budget = 8;
        for entry in entries.flatten() {
            if crate::cancelled() || budget == 0 {
                break;
            }
            let p = entry.path();
            let Some(name) = candidate(&self.root, &p) else {
                continue;
            };
            if self.existing.contains(&name)
                || !entry
                    .metadata()
                    .is_ok_and(|m| m.is_file() && m.len() == self.size)
            {
                continue;
            }
            budget -= 1;
            if hash_file(&p, self.size).as_ref() != Some(&self.hash) {
                continue;
            }
            if let Some(mut item) = cleanup::inspect(
                p,
                CATEGORY,
                "Copie temporaire créée pendant la désinstallation · SHA-256 identique",
                true,
            ) {
                if item.bytes != self.size
                    || out.iter().any(|v| v.path.eq_ignore_ascii_case(&item.path))
                {
                    continue;
                }
                item.digest = self.hash.clone();
                out.push(item);
            }
        }
    }
}
pub fn verify(it: &Item, content: &Path) -> bool {
    it.category == CATEGORY
        && candidate(&std::env::temp_dir(), Path::new(&it.path)).is_some()
        && it.digest.len() == 64
        && hash_file(content, it.bytes).as_ref() == Some(&it.digest)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unrelated_files_do_not_consume_the_candidate_budget() {
        let root = Path::new(r"C:\Temp");
        let files = (0..20000)
            .map(|i| Ok(root.join(format!("noise-{i}.tmp"))))
            .chain(std::iter::once(Ok(root.join("Prior-Uninstaller.exe"))));
        let set = baseline(root, files).unwrap();
        assert_eq!(set.len(), 1);
        assert!(set.contains("prior-uninstaller.exe"));
        let overflow = (0..=MAX_CANDIDATES).map(|i| Ok(root.join(format!("Uninstall{i}.exe"))));
        assert!(baseline(root, overflow).is_none());
        let err = std::io::ErrorKind::PermissionDenied.into();
        assert!(baseline(root, std::iter::once(Err(err))).is_none());
    }
    #[test]
    fn only_a_new_identical_temp_executable_qualifies() {
        let dir = std::env::current_dir()
            .unwrap()
            .join("target")
            .join("qa")
            .join(crate::stamp());
        let root = dir.join("tmp");
        fs::create_dir_all(&root).unwrap();
        let src = dir.join("Demo.exe");
        fs::write(&src, b"fixture data").unwrap();
        fs::copy(&src, root.join("older-uninstaller.exe")).unwrap();
        let trace = Snapshot::at(&src, root.clone()).unwrap();
        fs::write(root.join("Other-uninstall.exe"), b"fixture fake").unwrap();
        fs::copy(&src, root.join("unins.dat")).unwrap();
        fs::copy(&src, root.join("independent.exe")).unwrap();
        let new_file = root.join("App-Uninstaller.exe");
        fs::copy(&src, &new_file).unwrap();
        let mut hits = vec![];
        trace.extend(&mut hits);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "App-Uninstaller.exe");
        assert_eq!(hits[0].digest.len(), 64);
        assert!(!verify(&hits[0], &new_file)); // fixture outside the real TEMP
        fs::write(new_file, b"fixture fake").unwrap();
        let mut second = vec![];
        trace.extend(&mut second);
        assert!(second.is_empty());
    }
}
