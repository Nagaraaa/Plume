//! A single product key, never its vendor. The original, renamed in place,
//! is the backup. No value data is serialized and no subtree is deleted.
use super::{marker, options, relative, App, Item, Res};
use crate::{
    cleanup, fingerprint,
    inventory::{self, ReferenceTarget},
    scope, shortcuts,
};
use sha2::{Digest, Sha256};
use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
    ptr,
};
use windows_sys::Win32::{
    Storage::FileSystem::DELETE,
    System::Registry::{
        RegQueryValueExW, KEY_CREATE_SUB_KEY, KEY_READ, KEY_WOW64_64KEY, KEY_WRITE,
        REG_OPTION_OPEN_LINK, REG_SZ,
    },
};
use winreg::{enums::HKEY_CURRENT_USER, RegKey};
#[path = "registry_products.rs"]
mod products;
use products::Product;
#[path = "registry_seven_zip.rs"]
mod seven_zip;

pub(super) fn seven_zip_executable(app: &App, exe: &Path) -> bool {
    seven_zip::matches(app, exe)
}

const PREFIX: &str = "hkcu-tree-v1:";
const INVALID: &str = "Clé modifiée ou indisponible.";
const MAX_DEPTH: usize = 6;
const MAX_KEYS: u32 = 64;

pub(crate) fn is_tree(it: &Item) -> bool {
    it.category == "Registre"
        && it.path.starts_with(r"HKCU\Software\")
        && it.digest.starts_with(PREFIX)
}

fn product_segment(name: &str) -> bool {
    !name.trim().is_empty()
        && !name.contains(['\\', '/', '\0'])
        && ["Shared", "Common", "Partagé", "Partage", "Commun"]
            .iter()
            .all(|label| cleanup::same_windows_name(name.trim(), label) == Some(false))
}

pub(super) fn parts(path: &str) -> Option<(&str, &str)> {
    let (parent, name) = relative(path)?;
    let vendor = parent.strip_prefix(r"Software\")?;
    (scope::profile_product(name)
        && product_segment(name)
        && !vendor.eq_ignore_ascii_case(seven_zip::NAME)
        && cleanup::same_windows_name(vendor, name) == Some(false)
        && !path.eq_ignore_ascii_case(options::PATH))
    .then_some((vendor, name))
}

fn leaf(path: &str) -> Option<&str> {
    if let Some(product) = Product::at(path) {
        return Some(product.name());
    }
    if path == seven_zip::PATH {
        return Some(seven_zip::NAME);
    }
    Some(parts(path)?.1)
}

pub(super) fn reserved(path: &str) -> bool {
    products::reserved(path)
        || path
            .strip_prefix(r"HKCU\Software\")
            .and_then(|rel| rel.split('\\').next())
            .is_some_and(|root| root.eq_ignore_ascii_case(seven_zip::NAME))
}

pub(super) fn parent(path: &str, write: bool) -> Option<RegKey> {
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let rights = if write { KEY_CREATE_SUB_KEY } else { 0 };
    if let Some(product) = Product::at(path) {
        return product.parent(&root, rights);
    }
    if path == seven_zip::PATH {
        return options::open(&root, "Software", rights);
    }
    let (vendor, _) = parts(path)?;
    let software = options::open(&root, "Software", 0)?;
    options::open(&software, vendor, rights)
}

// Require exact, terminated REG_SZ metadata. No expansion, inferred paths
// or publisher-only matches. Only the product key is queried.
pub(crate) fn matches_text(key: &RegKey, name: &str, text: &str) -> bool {
    let name: Vec<_> = name.encode_utf16().chain([0]).collect();
    let expected: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let mut buffer = vec![0u16; expected.len()];
    let mut size = (buffer.len() * 2) as u32;
    let mut kind = 0;
    // SAFETY: size is the allocated byte count. Larger or changing values fail.
    let result = unsafe {
        RegQueryValueExW(
            key.raw_handle(),
            name.as_ptr(),
            ptr::null(),
            &mut kind,
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    result == 0 && kind == REG_SZ && size as usize == expected.len() * 2 && buffer == expected
}

struct Budget {
    keys: u32,
    values: u32,
    bytes: usize,
}

fn visit(key: &RegKey, depth: usize, budget: &mut Budget, hash: &mut Sha256) -> Option<u64> {
    let info = key.query_info().ok()?;
    if (depth == 0 && info.sub_keys == 0) || (depth == MAX_DEPTH && info.sub_keys != 0) {
        return None;
    }
    budget.keys = budget.keys.checked_sub(info.sub_keys)?;
    budget.values = budget.values.checked_sub(info.values)?;
    options::values(key, &info, &mut budget.bytes, hash)?;
    hash.update(info.sub_keys.to_le_bytes());
    let mut names = key
        .enum_keys()
        .take(info.sub_keys as usize)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    if names.len() != info.sub_keys as usize {
        return None;
    }
    names.sort_unstable();
    for child in names {
        if !product_segment(&child) {
            return None;
        }
        let sub = options::open(key, &child, 0)?;
        hash.update((child.len() as u32).to_le_bytes());
        hash.update(child.as_bytes());
        visit(&sub, depth + 1, budget, hash)?;
    }
    let stamp = options::modified(&info);
    (stamp != 0 && stamp == options::modified(&key.query_info().ok()?)).then_some(stamp)
}

#[derive(PartialEq)]
struct State {
    stamp: u64,
    digest: String,
}

fn snapshot(key: &RegKey, path: &str, before: Option<&App>) -> Option<State> {
    let read = || {
        let mut budget = Budget {
            keys: MAX_KEYS - 1,
            values: 512,
            bytes: 2 * 1024 * 1024,
        };
        let mut hash = Sha256::new();
        hash.update(PREFIX.as_bytes());
        hash.update((path.len() as u32).to_le_bytes());
        hash.update(path.as_bytes());
        let stamp = if path == seven_zip::PATH {
            // Only Path and Path64 may disappear during uninstall. The
            // unchanged FM subtree supplies both the content and time proof.
            let root = options::modified(&key.query_info().ok()?);
            let fm = seven_zip::settings(key, before)?;
            hash.update(b"FM\0");
            budget.keys -= 1;
            let stamp = visit(&fm, 1, &mut budget, &mut hash)?;
            if root == 0 || root != options::modified(&key.query_info().ok()?) {
                return None;
            }
            stamp
        } else if let Some(product) = Product::at(path) {
            let root = options::modified(&key.query_info().ok()?);
            products::validate(product, key)?;
            // A product with only named values (HeidiSQL) is accepted only
            // through its specific schema, never by relaxing visit's root rule.
            let stamp = visit(key, 1, &mut budget, &mut hash)?;
            if stamp != root {
                return None;
            }
            stamp
        } else {
            visit(key, 0, &mut budget, &mut hash)?
        };
        use std::fmt::Write;
        let mut digest = PREFIX.to_owned();
        for byte in hash.finalize() {
            write!(&mut digest, "{byte:02x}").ok()?;
        }
        Some(State { stamp, digest })
    };
    let first = read()?;
    (first == read()?).then_some(first)
}

pub(crate) struct Proof {
    path: String,
    exe: PathBuf,
    state: State,
}

pub(super) fn product(app: &App) -> Option<(String, PathBuf)> {
    if app.kind != "EXE"
        || app.scope != "Session"
        || app.inferred_metadata
        || app.protected
        || app.missing
        || !app.shared.is_empty()
        || app.id.strip_prefix("HKCU:")? != super::orphan_leaf(&app.key)?
    {
        return None;
    }
    let path = format!(r"HKCU\Software\{}\{}", app.publisher, app.name);
    // Reserve the new families at capture time. Keep parts() compatible
    // with an older tree or alias receipt beneath one of those parents.
    if products::reserved(&path) {
        return None;
    }
    let (vendor, name) = parts(&path)?;
    let dir = Path::new(&app.location);
    if vendor != app.publisher
        || name != app.name
        || !scope::is_program_folder(dir)
        || !fingerprint::valid_path(dir)
        || dir.file_name()?.to_str()? != name
    {
        return None;
    }
    let folder = inventory::reference_path(&app.location)?;
    let exe = ReferenceTarget::icon_executable(&app.icon)?;
    let uninstall = inventory::reference_path(&app.plan().ok()?.0)?;
    (exe != uninstall
        && exe.parent()? == folder
        && uninstall.parent()? == folder
        && fingerprint::valid_path(&exe)
        && cleanup::plain(&exe)
        && exe.is_file())
    .then_some((path, exe))
}

fn read_product(path: &str, app: &App, before: bool) -> Option<State> {
    let name = leaf(path)?;
    let key = options::open(&parent(path, false)?, name, 0)?;
    if let Some(product) = Product::at(path) {
        product.verify_path(&key, name)?;
        return snapshot(&key, path, None);
    }
    if path == seven_zip::PATH {
        return snapshot(&key, path, before.then_some(app));
    }
    let belongs = || {
        matches_text(&key, "InstallLocation", &app.location)
            && matches_text(&key, "ProductName", &app.name)
            && matches_text(&key, "Publisher", &app.publisher)
    };
    if !belongs() {
        return None;
    }
    let state = snapshot(&key, path, None)?;
    belongs().then_some(state)
}

pub(crate) fn capture(app: &App) -> Option<Proof> {
    let (path, exe) = if app.id == seven_zip::ID {
        (seven_zip::PATH.to_owned(), seven_zip::capture(app)?)
    } else if let Some(product) = Product::registered(&app.id) {
        (product.path().to_owned(), product.capture(app)?)
    } else {
        product(app)?
    };
    let state = read_product(&path, app, true)?;
    shortcuts::exclusive_install(app, &exe, &inventory::desktop()).then_some(Proof {
        path,
        exe,
        state,
    })
}

impl Proof {
    fn valid(&self, app: &App, current: &[App]) -> bool {
        let matches = if self.path == seven_zip::PATH {
            seven_zip::matches(app, &self.exe) && seven_zip::absent()
        } else if let Some(product) = Product::at(&self.path) {
            product.removed(app, &self.exe, current)
        } else {
            self.path == format!(r"HKCU\Software\{}\{}", app.publisher, app.name)
        };
        matches
            && crate::reviewed::unique(app, current)
            && shortcuts::executable_absent(&self.exe)
            && shortcuts::exclusive_install(app, &self.exe, current)
            && read_product(&self.path, app, false).as_ref() == Some(&self.state)
    }

    pub(crate) fn offer(&self, rows: &mut Vec<Item>, app: &App, current: &[App]) {
        let Some(name) = leaf(&self.path) else {
            return;
        };
        if !self.valid(app, current) {
            return;
        }
        // A versioned display name does not yield this key on a normal scan.
        // Emit it only after validating the exact, pre-uninstall proof.
        if (self.path == seven_zip::PATH || Product::at(&self.path).is_some())
            && !rows
                .iter()
                .any(|row| row.path.eq_ignore_ascii_case(&self.path))
        {
            rows.push(Item {
                id: self.path.clone(),
                path: self.path.clone(),
                name: name.into(),
                category: "Registre".into(),
                bytes: 0,
                partial: false,
                movable: false,
                modified: 0,
                note: String::new(),
                date: String::new(),
                digest: String::new(),
                reviewed: false,
                system_bin: false,
                safety: None,
            });
        }
        let Some(row) = rows.iter_mut().find(|row| {
            row.category == "Registre"
                && row.path == self.path
                && row.name == name
                && !row.partial
                && !row.movable
                && !row.reviewed
                && !row.system_bin
                && row.bytes == 0
                && row.digest.is_empty()
        }) else {
            return;
        };
        row.digest.clone_from(&self.state.digest);
        row.modified = self.state.stamp;
        row.movable = true;
        row.note = "Clé utilisateur · renommage réversible".into();
    }
}

pub(crate) fn recheck(
    chosen: &[&Item],
    app: &App,
    current: &[App],
    proof: Option<&Proof>,
) -> Res<()> {
    let proof = proof.ok_or(INVALID)?;
    if !proof.valid(app, current)
        || chosen.iter().filter(|row| is_tree(row)).any(|row| {
            row.path != proof.path
                || leaf(&row.path) != Some(row.name.as_str())
                || row.digest != proof.state.digest
                || row.modified != proof.state.stamp
        })
    {
        return Err(INVALID.into());
    }
    Ok(())
}

fn saved_name(it: &Item) -> Option<String> {
    let name = leaf(&it.path)?;
    let hash = it.digest.strip_prefix(PREFIX)?;
    let (time, process) = it.id.split_once('-')?;
    if !is_tree(it)
        || !it.movable
        || it.partial
        || it.system_bin
        || it.reviewed
        || it.bytes != 0
        || it.modified == 0
        || it.name != name
        || hash.len() != 64
        || !hash.bytes().all(|c| c.is_ascii_hexdigit())
        || time.is_empty()
        || process.is_empty()
        || process.contains('-')
    {
        return None;
    }
    Some(format!("{}-UserTree", marker(&it.id)?))
}

pub(super) fn retained(it: &Item) -> bool {
    saved_name(it)
        .and_then(|saved| options::open(&parent(&it.path, false)?, &saved, 0))
        .is_some()
}

pub(super) fn exchange(it: &Item, restore: bool) -> Res<()> {
    let saved = saved_name(it).ok_or("Clé non prise en charge.")?;
    if !restore && products::reserved(&it.path) && Product::at(&it.path).is_none() {
        return Err("Clé non prise en charge.".into());
    }
    if (it.path == seven_zip::PATH && !seven_zip::absent())
        || Product::at(&it.path).is_some_and(|p| !p.absent())
    {
        return Err("Une application a changé. Relancez l’analyse.".into());
    }
    let base = parent(&it.path, true).ok_or(INVALID)?;
    exchange_in(&base, it, &saved, restore)
}

fn exchange_in(base: &RegKey, it: &Item, saved: &str, restore: bool) -> Res<()> {
    let (from, to) = if restore {
        (saved, it.name.as_str())
    } else {
        (it.name.as_str(), saved)
    };
    let key = options::open(base, from, KEY_WRITE | DELETE).ok_or(INVALID)?;
    if let Some(product) = Product::at(&it.path) {
        product.verify_path(&key, from).ok_or(INVALID)?;
    }
    if !matches!(
        base.open_subkey_with_options_flags(to, REG_OPTION_OPEN_LINK, KEY_READ | KEY_WOW64_64KEY),
        Err(e) if e.kind() == ErrorKind::NotFound
    ) {
        return Err("La destination existe ou est inaccessible.".into());
    }
    // A rename can change the root timestamp. The original logical path,
    // all subkeys (including empty ones), types and bytes must always match.
    let state = snapshot(&key, &it.path, None).ok_or(INVALID)?;
    if state.digest != it.digest || (!restore && state.stamp != it.modified) {
        return Err(INVALID.into());
    }
    options::rename(&key, to)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Pure policy tests. The end-to-end fixture writes only in the isolated VM.
    fn receipt() -> Item {
        Item {
            id: "123456789012345-18".into(),
            path: r"HKCU\Software\Opale Lab\Opale Atlas".into(),
            name: "Opale Atlas".into(),
            category: "Registre".into(),
            bytes: 0,
            partial: false,
            movable: true,
            modified: 13,
            note: String::new(),
            date: String::new(),
            digest: format!("{PREFIX}{}", "a".repeat(64)),
            reviewed: false,
            system_bin: false,
            safety: None,
        }
    }

    #[test]
    fn only_the_proven_user_root_is_a_7zip_destination() {
        let mut it = receipt();
        it.path = seven_zip::PATH.into();
        it.name = seven_zip::NAME.into();
        assert!(saved_name(&it).is_some());
        assert!(reserved(&it.path));
        assert!(reserved(r"HKCU\Software\7-ZIP\FM"));
        assert!(!reserved(r"HKCU\Software\7-Zip Beta"));
        assert!(recheck(&[&it], &App::default(), &[], None).is_err());
        for path in [
            r"HKLM\Software\7-Zip",
            r"HKCU\Software\7-Zip\FM",
            r"HKCU\Software\7-Zip\Columns",
            r"HKCU\Software\7-Zip Beta",
            r"HKCU\Software\Igor Pavlov",
        ] {
            it.path = path.into();
            it.name = path.rsplit('\\').next().unwrap().into();
            assert!(saved_name(&it).is_none());
        }
    }

    #[test]
    fn shared_descendants_veto_the_whole_tree() {
        for label in [
            "Shared",
            "COMMON",
            "Partagé",
            " PARTAGÉ ",
            "Commun",
            "A\\B",
            "",
        ] {
            assert!(!product_segment(label), "{label}");
        }
        assert!(product_segment("FM"));
        assert!(product_segment("Colonnes"));
    }

    #[test]
    fn refuses_parent_sibling_shared_system_and_special_paths() {
        let mut it = receipt();
        assert_eq!(
            saved_name(&it).as_deref(),
            Some("Plume-Saved-123456789012345-18-UserTree")
        );
        for path in [
            r"HKCU\Software\Opale Lab",
            r"HKCU\Software\Opale Lab\Opale Atlas Beta",
            r"HKCU\Software\Opale Lab\Opale Atlas\FM",
            r"HKCU\Software\Opale Lab\Shared",
            r"HKCU\Software\Opale Atlas\Opale Atlas",
            r"HKCU\Software\Microsoft\Opale Atlas",
            r"HKCU\Software\Classes\Opale Atlas",
            r"HKLM\Software\Opale Lab\Opale Atlas",
            options::PATH,
        ] {
            it.path = path.into();
            assert!(saved_name(&it).is_none(), "{path}");
        }
        assert!(parts(options::PATH).is_none());
    }

    #[test]
    fn receipt_cannot_fall_back_to_leaf_or_options_format() {
        let mut it = receipt();
        for bad in ["", "hkcu-tree-v1:1234", &"f".repeat(64)] {
            it.digest = bad.into();
            assert!(saved_name(&it).is_none());
        }
        let mut it = receipt();
        it.reviewed = true;
        assert!(saved_name(&it).is_none());
        it.reviewed = false;
        it.id.push_str("-1");
        assert!(saved_name(&it).is_none());
        let it = receipt();
        assert!(recheck(&[&it], &App::default(), &[], None).is_err());
    }

    #[test]
    fn tree_digest_does_not_bypass_other_edition_veto() {
        let app = |name: &str| App {
            name: name.into(),
            ..Default::default()
        };
        let mut row = receipt();
        super::super::protect_shared(std::slice::from_mut(&mut row), &[app("Opale Atlas Beta")]);
        assert!(row.movable);
        for other in ["Opale Atlas", "Opale Atlas 2.4.0", "Opale Lab Opale Atlas"] {
            let peers = [app(other)];
            assert!(
                super::super::recheck_shared(&[&row], &peers).is_err(),
                "{other}"
            );
            let mut rows = [row.clone()];
            super::super::protect_shared(&mut rows, &peers);
            assert!(!rows[0].movable, "{other}");
        }
    }
}
