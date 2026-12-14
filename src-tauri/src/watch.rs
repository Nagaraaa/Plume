//! Bounded read-only snapshots, not a transaction log or proof of ownership.
//! No file contents or registry value data are inspected. Keep these records
//! separate from cleanup::Item: a temporal match never authorizes a move.
use crate::{cleanup::envpath, native::local, Res};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs,
    io::{self, ErrorKind},
    os::windows::fs::MetadataExt,
    path::{Component, Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_ITEMS, FILETIME},
    System::Registry::{RegEnumKeyExW, RegQueryValueExW, REG_LINK, REG_OPTION_OPEN_LINK},
};
use winreg::{
    enums::{
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_ENUMERATE_SUB_KEYS, KEY_QUERY_VALUE,
        KEY_WOW64_32KEY, KEY_WOW64_64KEY,
    },
    RegKey,
};

const MAX_VISITS: usize = 36_000;
const PER_FOLDER: usize = 2_048;
const REPORT_LIMIT: usize = 1_500;
const TIME_LIMIT: Duration = Duration::from_secs(4);

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub started_at: String,
    pub scanned: usize,
    pub partial: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Change {
    pub path: String,
    pub kind: &'static str,
    pub change: &'static str,
    pub bytes: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub before: Summary,
    pub after: Summary,
    pub added: usize,
    pub changed: usize,
    pub removed: usize,
    pub truncated: bool,
    pub items: Vec<Change>,
    // This is negative evidence only: missing entries can be outside our scope.
    // Never expose the previous inventory to the WebView or to exported reports.
    #[serde(skip)]
    pub previous: Arc<HashSet<String>>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Verification {
    pub checked_at: String,
    pub partial: bool,
    pub states: Vec<Option<&'static str>>,
}

struct Entry {
    path: String,
    kind: &'static str,
    bytes: u64,
    modified: u64,
    created: u64,
}

#[derive(Default)]
struct Snapshot {
    started_at: String,
    partial: bool,
    entries: HashMap<String, Entry>,
    // Absence is evidence only when the corresponding parent was fully read.
    complete: HashSet<String>,
    roots: HashSet<String>,
    opaque: HashSet<String>,
    missing_keys: HashSet<String>,
}

impl Snapshot {
    fn new() -> Self {
        Self {
            started_at: chrono::Local::now().format("%d/%m/%Y %H:%M:%S").to_string(),
            ..Self::default()
        }
    }

    fn summary(&self) -> Summary {
        Summary {
            started_at: self.started_at.clone(),
            scanned: self.entries.len(),
            partial: self.partial,
        }
    }

    fn absent(&self, mut path: &str) -> bool {
        if self.missing_keys.contains(path) {
            return true;
        }
        if self.roots.contains(path) {
            return false;
        }
        while let Some((parent, _)) = path.rsplit_once('\\') {
            if self.opaque.contains(path) {
                return false;
            }
            if self.complete.contains(parent) {
                return true;
            }
            if self.entries.contains_key(parent) || self.roots.contains(parent) {
                break;
            }
            path = parent;
        }
        false
    }

    // Look up paths only in this freshly captured index. A matching type and
    // path do not establish that the same file or registry key survived.
    fn verification(&self, report: &Report) -> Verification {
        let mut partial = self.partial;
        let mut checked = 0;
        let states = report
            .items
            .iter()
            .map(|item| {
                if item.change != "added" {
                    return None;
                }
                checked += 1;
                let key = item.path.to_lowercase();
                Some(match self.entries.get(&key) {
                    Some(current) if current.kind == item.kind => "present",
                    None if self.absent(&key) => "absent",
                    _ => {
                        partial = true;
                        "unknown"
                    }
                })
            })
            .collect();
        Verification {
            checked_at: self.started_at.clone(),
            partial: partial || checked < report.added,
            states,
        }
    }

    fn diff(&self, after: &Self) -> Report {
        let mut report = Report {
            before: self.summary(),
            after: after.summary(),
            added: 0,
            changed: 0,
            removed: 0,
            truncated: false,
            items: vec![],
            previous: Arc::default(),
        };
        let mut record = |entry: &Entry, change| {
            report.items.push(Change {
                path: entry.path.clone(),
                kind: entry.kind,
                change,
                bytes: entry.bytes,
            });
        };
        for (key, entry) in &after.entries {
            match self.entries.get(key) {
                None if self.absent(key) => {
                    report.added += 1;
                    record(entry, "added");
                }
                Some(old)
                    if (old.kind, old.bytes, old.modified, old.created)
                        != (entry.kind, entry.bytes, entry.modified, entry.created) =>
                {
                    report.changed += 1;
                    record(entry, "changed");
                }
                _ => {}
            }
        }
        for (key, entry) in &self.entries {
            if !after.entries.contains_key(key) && after.absent(key) {
                report.removed += 1;
                record(entry, "removed");
            }
        }
        if report
            .items
            .iter()
            .any(|i| i.kind == "registration" && i.change == "added")
        {
            report.previous = Arc::new(
                self.entries
                    .iter()
                    .filter(|(_, item)| matches!(item.kind, "directory" | "registry"))
                    .map(|(key, _)| key.clone())
                    .collect(),
            );
        }
        // A large payload must not crowd registrations or top-level folders out.
        let priority = |item: &Change| {
            let priority = match item.kind {
                "registration" => 0,
                "registry" => 1,
                "directory" => 2,
                _ if item
                    .path
                    .rsplit('.')
                    .next()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("exe")) =>
                {
                    3
                }
                _ => 4,
            };
            (
                priority,
                item.change != "added",
                item.path.matches('\\').count(),
            )
        };
        report.items.sort_unstable_by(|a, b| {
            priority(a)
                .cmp(&priority(b))
                .then_with(|| a.path.cmp(&b.path))
        });
        report.truncated = report.items.len() > REPORT_LIMIT;
        report.items.truncate(REPORT_LIMIT);
        report
    }
}

struct Scan<'a> {
    stop: &'a AtomicBool,
    begin: Instant,
    visits: usize,
    data: Snapshot,
}

#[derive(Clone, Copy, PartialEq)]
enum Scope {
    Programs,
    Menu,
    Data,
}

fn allowed(scope: Scope, name: &str, directory: bool) -> bool {
    let n = name.to_lowercase();
    if n.starts_with('.') || n.ends_with(['.', ' ']) || n.chars().any(char::is_control) {
        return false;
    }
    if !directory {
        return match scope {
            Scope::Menu => n.ends_with(".lnk"),
            Scope::Data => false,
            Scope::Programs => !n.ends_with(".log") && !n.ends_with(".tmp"),
        };
    }
    if matches!(
        n.as_str(),
        "plume-data"
            | "org.plume.uninstaller"
            | "temp"
            | "tmp"
            | "cache"
            | "logs"
            | "crashdumps"
            | "user data"
            | "profiles"
            | "userdata"
            | "windowsapps"
            | "modifiablewindowsapps"
            | "package cache"
            | "packages"
            | "credentials"
            | "documents"
            | "downloads"
            | "desktop"
            | "pictures"
    ) {
        return false;
    }
    scope != Scope::Data
        || !matches!(
            n.as_str(),
            "microsoft"
                | "programs"
                | "application data"
                | "history"
                | "temporary internet files"
                | "d3dscache"
                | "connecteddevicesplatform"
        )
}

// Check the drive and every ancestor in root-to-leaf order. Never enumerate a
// redirected folder, even when a junction appeared after it was queued.
fn eligible(path: &Path) -> io::Result<()> {
    if !local(path)
        || path.components().count() < 3
        || path.components().any(|c| matches!(c, Component::ParentDir))
        || path == envpath("USERPROFILE")
        || path == envpath("WINDIR")
    {
        return Err(ErrorKind::InvalidInput.into());
    }
    let mut prefix = PathBuf::new();
    for c in path.components() {
        prefix.push(c);
        if matches!(c, Component::Normal(_)) {
            let meta = fs::symlink_metadata(&prefix)?;
            if !meta.is_dir() || meta.file_attributes() & 0x400 != 0 {
                return Err(ErrorKind::InvalidInput.into());
            }
        }
    }
    Ok(())
}

impl<'a> Scan<'a> {
    fn new(stop: &'a AtomicBool) -> Self {
        Self {
            stop,
            begin: Instant::now(),
            visits: 0,
            data: Snapshot::new(),
        }
    }

    fn spent(&mut self) -> bool {
        if self.stop.load(Ordering::Relaxed)
            || self.visits >= MAX_VISITS
            || self.begin.elapsed() >= TIME_LIMIT
        {
            self.data.partial = true;
            true
        } else {
            false
        }
    }

    fn folders(&mut self, roots: Vec<(PathBuf, Scope, usize)>) {
        let mut queue = VecDeque::new();
        for (path, scope, depth) in roots {
            let Some(name) = path.to_str() else {
                self.data.partial = true;
                continue;
            };
            if self.data.roots.insert(name.to_lowercase()) {
                queue.push_back((path, scope, depth));
            }
        }
        while let Some((path, scope, depth)) = queue.pop_front() {
            if self.spent() {
                break;
            }
            let key = path.to_string_lossy().to_lowercase();
            let children = match eligible(&path).and_then(|_| fs::read_dir(&path)) {
                Ok(children) => children,
                Err(e) if e.kind() == ErrorKind::NotFound && self.data.roots.contains(&key) => {
                    self.data.complete.insert(key);
                    continue;
                }
                Err(_) => {
                    self.data.partial = true;
                    continue;
                }
            };
            let mut complete = true;
            for (index, child) in children.enumerate() {
                if index >= PER_FOLDER || self.spent() {
                    complete = false;
                    break;
                }
                self.visits += 1;
                let Ok(child) = child else {
                    complete = false;
                    continue;
                };
                let Ok(meta) = child.metadata() else {
                    complete = false;
                    continue;
                };
                let Ok(name) = child.file_name().into_string() else {
                    complete = false;
                    continue;
                };
                if !allowed(scope, &name, meta.is_dir()) {
                    // A directory may have been replaced by an otherwise
                    // ignored file in an application-data or Start menu root.
                    if allowed(scope, &name, !meta.is_dir()) {
                        self.data
                            .opaque
                            .insert(child.path().to_string_lossy().to_lowercase());
                    }
                    continue;
                }
                let location = child.path();
                if location.as_os_str().len() > 1024 {
                    complete = false;
                    continue;
                }
                if meta.file_attributes() & 0x400 != 0 {
                    self.data
                        .opaque
                        .insert(location.to_string_lossy().to_lowercase());
                    self.data.partial = true;
                    continue;
                }
                let display = location.to_string_lossy().into_owned();
                let entry = Entry {
                    path: display,
                    kind: if meta.is_dir() { "directory" } else { "file" },
                    bytes: if meta.is_dir() { 0 } else { meta.len() },
                    modified: meta.last_write_time(),
                    created: meta.creation_time(),
                };
                self.data.entries.insert(entry.path.to_lowercase(), entry);
                if depth > 1 && meta.is_dir() {
                    queue.push_back((location, scope, depth - 1));
                }
            }
            if complete {
                self.data.complete.insert(key);
            } else {
                self.data.partial = true;
            }
        }
    }

    fn registry(&mut self, hive: &RegKey, tag: &str, view: u32) {
        const BASE: &str = r"Software\Microsoft\Windows\CurrentVersion";
        for (suffix, kind) in [
            ("Uninstall", "registration"),
            ("App Paths", "registry"),
            ("Run", "registry"),
            ("RunOnce", "registry"),
            ("", "registry"),
        ] {
            let sub = if suffix.is_empty() {
                "Software".into()
            } else {
                format!(r"{BASE}\{suffix}")
            };
            let path = if view == KEY_WOW64_32KEY {
                format!(
                    r"{tag}\{}",
                    sub.replacen("Software", r"Software\WOW6432Node", 1)
                )
            } else {
                format!(r"{tag}\{sub}")
            };
            let key = path.to_lowercase();
            let single = matches!(suffix, "Run" | "RunOnce");
            // Run and RunOnce are only key-level timestamps. Missing and
            // inaccessible keys are distinct without reading any value data.
            self.data.roots.insert(key.clone());
            // Even an unvisited WOW64 view must be a boundary. Otherwise a
            // complete 64-bit Software parent could imply an erroneous absence.
            if self.spent() {
                continue;
            }
            let parent = match open_registry(hive, &sub, view) {
                Ok(parent) => parent,
                Err(e) if e.kind() == ErrorKind::NotFound => {
                    if single {
                        self.data.missing_keys.insert(key);
                    } else {
                        self.data.complete.insert(key);
                    }
                    continue;
                }
                Err(_) => {
                    self.data.partial = true;
                    continue;
                }
            };
            if single {
                if let Ok(info) = parent.query_info() {
                    let t = info.last_write_time;
                    self.data.entries.insert(
                        key,
                        Entry {
                            path,
                            kind,
                            bytes: 0,
                            created: 0,
                            modified: ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64,
                        },
                    );
                } else {
                    self.data.partial = true;
                }
                continue;
            }

            let mut names = [0u16; 256];
            let mut complete = false;
            for index in 0..=PER_FOLDER {
                if self.spent() {
                    break;
                }
                let mut len = names.len() as u32;
                let mut written = FILETIME::default();
                // Only immediate subkey names and last-write timestamps. No
                // child handles are opened and no registry values are copied.
                let code = unsafe {
                    RegEnumKeyExW(
                        parent.raw_handle(),
                        index as u32,
                        names.as_mut_ptr(),
                        &mut len,
                        std::ptr::null(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        &mut written,
                    )
                };
                if code == ERROR_NO_MORE_ITEMS {
                    complete = true;
                    break;
                }
                if code != 0 || index == PER_FOLDER {
                    break;
                }
                self.visits += 1;
                let Ok(name) = String::from_utf16(&names[..len as usize]) else {
                    break;
                };
                if name.chars().any(char::is_control)
                    || (suffix.is_empty()
                        && matches!(
                            name.to_ascii_lowercase().as_str(),
                            "microsoft"
                                | "classes"
                                | "wow6432node"
                                | "policies"
                                | "plume"
                                | "registeredapplications"
                        ))
                {
                    continue;
                }
                let full = format!(r"{path}\{name}");
                self.data.entries.insert(
                    full.to_lowercase(),
                    Entry {
                        path: full,
                        kind,
                        bytes: 0,
                        created: 0,
                        modified: ((written.dwHighDateTime as u64) << 32)
                            | written.dwLowDateTime as u64,
                    },
                );
            }
            if complete {
                self.data.complete.insert(key);
            } else {
                self.data.partial = true;
            }
        }
    }

    fn capture(mut self) -> Res<Snapshot> {
        self.registry(&RegKey::predef(HKEY_CURRENT_USER), "HKCU", KEY_WOW64_64KEY);
        for view in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
            self.registry(&RegKey::predef(HKEY_LOCAL_MACHINE), "HKLM", view);
        }
        let menu = r"Microsoft\Windows\Start Menu\Programs";
        self.folders(vec![
            (envpath("LOCALAPPDATA").join("Programs"), Scope::Programs, 3),
            (envpath("ProgramFiles"), Scope::Programs, 3),
            (envpath("ProgramFiles(x86)"), Scope::Programs, 3),
            (envpath("APPDATA").join(menu), Scope::Menu, 4),
            (envpath("ProgramData").join(menu), Scope::Menu, 4),
            (envpath("LOCALAPPDATA"), Scope::Data, 1),
            (envpath("APPDATA"), Scope::Data, 1),
            (envpath("ProgramData"), Scope::Data, 1),
        ]);
        if self.stop.load(Ordering::Relaxed) {
            return Err("Mesure annulée.".into());
        }
        if self.data.complete.is_empty() {
            return Err("Aucun emplacement n’a pu être mesuré.".into());
        }
        Ok(self.data)
    }
}

// Open fixed path segments one at a time without following registry links.
// Query the special value's type only. No value data is requested or stored.
fn open_registry(base: &RegKey, sub: &str, view: u32) -> io::Result<RegKey> {
    let mut current: Option<RegKey> = None;
    for segment in sub.split('\\') {
        let next = current
            .as_ref()
            .unwrap_or(base)
            .open_subkey_with_options_flags(
                segment,
                REG_OPTION_OPEN_LINK,
                KEY_ENUMERATE_SUB_KEYS | KEY_QUERY_VALUE | view,
            )?;
        let mut ty = 0;
        let result = unsafe {
            RegQueryValueExW(
                next.raw_handle(),
                windows_sys::w!("SymbolicLinkValue"),
                std::ptr::null(),
                &mut ty,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if (result != ERROR_FILE_NOT_FOUND && result != 0) || ty == REG_LINK {
            return Err(ErrorKind::PermissionDenied.into());
        }
        current = Some(next);
    }
    current.ok_or_else(|| ErrorKind::InvalidInput.into())
}

// Only session transitions are synchronized. The comparatively slow filesystem
// work runs outside the lock and cancellation never needs to wait for it.
struct Session {
    before: Option<Arc<Snapshot>>,
    busy: Option<Arc<AtomicBool>>,
}
static SESSION: Mutex<Session> = Mutex::new(Session {
    before: None,
    busy: None,
});

fn session() -> std::sync::MutexGuard<'static, Session> {
    SESSION.lock().unwrap_or_else(|e| e.into_inner())
}

struct Job(Arc<AtomicBool>);
impl Job {
    fn begin(finishing: bool) -> Res<(Self, Option<Arc<Snapshot>>)> {
        let mut state = session();
        if state.busy.is_some() {
            return Err("Une mesure est déjà en cours.".into());
        }
        if !finishing && state.before.is_some() {
            return Err("Un suivi est déjà actif.".into());
        }
        if finishing && state.before.is_none() {
            return Err("Aucun suivi en cours.".into());
        }
        let stop = Arc::new(AtomicBool::new(false));
        state.busy = Some(stop.clone());
        Ok((Self(stop), state.before.clone()))
    }
    fn commit(&self, before: Option<Arc<Snapshot>>) -> Res<()> {
        let mut state = session();
        if self.0.load(Ordering::Relaxed) {
            return Err("Mesure annulée.".into());
        }
        state.before = before;
        Ok(())
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        session().busy = None;
    }
}

pub fn start() -> Res<Summary> {
    let (job, _) = Job::begin(false)?;
    let snapshot = Scan::new(&job.0).capture()?;
    let summary = snapshot.summary();
    job.commit(Some(Arc::new(snapshot)))?;
    Ok(summary)
}

pub fn finish() -> Res<Report> {
    let (job, before) = Job::begin(true)?;
    let after = Scan::new(&job.0).capture()?;
    let report = before.as_ref().ok_or("Aucun suivi en cours.")?.diff(&after);
    job.commit(None)?;
    Ok(report)
}

pub fn verify(report: &Report) -> Res<Verification> {
    verify_with(report, |stop| Scan::new(stop).capture())
}

fn verify_with(
    report: &Report,
    capture: impl FnOnce(&AtomicBool) -> Res<Snapshot>,
) -> Res<Verification> {
    if !report.items.iter().any(|item| item.change == "added") {
        return Err("Aucun ajout à vérifier dans ce rapport.".into());
    }
    let (job, _) = Job::begin(false)?;
    let result = capture(&job.0)?.verification(report);
    job.commit(None)?;
    Ok(result)
}

pub fn cancel() -> Res<()> {
    let mut state = session();
    if let Some(stop) = &state.busy {
        stop.store(true, Ordering::Relaxed);
    } else if state.before.is_none() {
        return Err("Aucun suivi en cours.".into());
    }
    state.before = None;
    Ok(())
}

pub fn status() -> Option<Summary> {
    session().before.as_ref().map(|s| s.summary())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isolated_installation_metadata_only() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("qa")
            .join(crate::stamp());
        let programs = root.join("Programs");
        let data = root.join("Data");
        let existing = programs.join("Existing.exe");
        fs::create_dir_all(&programs).unwrap();
        fs::create_dir_all(&data).unwrap();
        fs::create_dir(data.join("PreExisting")).unwrap();
        assert!(crate::cleanup::plain(&root));
        fs::write(&existing, b"old").unwrap();
        let hive = RegKey::load_app_key(root.join("private.dat"), true).unwrap();
        hive.create_subkey(r"Software\EarlierProduct").unwrap();
        let stop = AtomicBool::new(false);
        let sample = || {
            let mut scan = Scan::new(&stop);
            scan.registry(&hive, "HKCU", KEY_WOW64_64KEY);
            scan.folders(vec![
                (programs.clone(), Scope::Programs, 3),
                (data.clone(), Scope::Data, 1),
            ]);
            scan.data
        };
        let before = sample();
        let app = programs.join("Watch Fixture");
        fs::create_dir(&app).unwrap();
        fs::write(app.join("Example.exe"), b"never executed").unwrap();
        fs::write(&existing, b"larger").unwrap();
        fs::create_dir(data.join("Example")).unwrap();
        fs::write(data.join("Example").join("private.txt"), b"ignored").unwrap();
        let key = hive
            .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Example")
            .unwrap()
            .0;
        key.set_value("PrivateValueName", &"UnreportedPayload")
            .unwrap();
        let after = sample();
        let report = before.diff(&after);
        let has = |kind, change, suffix: &str| {
            report
                .items
                .iter()
                .any(|i| i.kind == kind && i.change == change && i.path.ends_with(suffix))
        };
        assert!(has("registration", "added", r"\Uninstall\Example"));
        assert!(has("directory", "added", r"\Watch Fixture"));
        assert!(has("file", "added", r"\Watch Fixture\Example.exe"));
        assert!(has("file", "changed", r"\Existing.exe"));
        assert!(has("directory", "added", r"\Data\Example"));
        assert!(report.previous.contains(r"hkcu\software\earlierproduct"));
        assert!(report
            .previous
            .contains(&data.join("PreExisting").to_string_lossy().to_lowercase()));
        assert!(!report
            .previous
            .contains(&existing.to_string_lossy().to_lowercase()));
        assert!(after.diff(&before).previous.is_empty());
        for (index, item) in report.items.iter().enumerate() {
            assert_eq!(
                before.verification(&report).states[index],
                (item.change == "added").then_some("absent")
            );
            assert_eq!(
                after.verification(&report).states[index],
                (item.change == "added").then_some("present")
            );
        }
        let encoded = serde_json::to_string(&report).unwrap();
        for sensitive in [
            "PrivateValueName",
            "UnreportedPayload",
            "private.txt",
            "earlierproduct",
            "preexisting",
            "previous",
        ] {
            assert!(!encoded.contains(sensitive));
        }
        assert_eq!(report.removed, 0);
        assert_eq!(after.diff(&before).removed, report.added);
        assert_eq!(after.diff(&after).items.len(), 0);
    }

    fn entry(path: String, kind: &'static str) -> Entry {
        Entry {
            path,
            kind,
            created: 0,
            modified: 1,
            bytes: 0,
        }
    }

    fn verification_sample() -> Report {
        let mut before = Snapshot::new();
        before.complete.insert(r"c:\programs".into());
        let mut after = Snapshot::new();
        for n in ["A", "B", "C", "D"] {
            let path = format!(r"C:\Programs\{n}");
            after
                .entries
                .insert(path.to_lowercase(), entry(path, "directory"));
        }
        before.diff(&after)
    }

    #[test]
    fn verification_distinguishes_absence_from_an_unreadable_or_replaced_path() {
        let report = verification_sample();
        let mut third = Snapshot::new();
        assert_eq!(third.verification(&report).states, vec![Some("unknown"); 4]);
        third.complete.insert(r"c:\programs".into());
        third.opaque.insert(r"c:\programs\c".into());
        let mut changed = entry(r"c:\programs\a".into(), "directory");
        changed.modified = 987;
        third.entries.insert(changed.path.clone(), changed);
        let replaced = entry(r"c:\programs\d".into(), "file");
        third.entries.insert(replaced.path.clone(), replaced);
        let result = third.verification(&report);
        assert!(result.partial);
        assert_eq!(
            result.states,
            vec![
                Some("present"),
                Some("absent"),
                Some("unknown"),
                Some("unknown")
            ]
        );
        assert_eq!(report.items.len(), 4);
        assert!(report.previous.is_empty());
    }

    #[test]
    fn verification_rejects_an_active_session_and_drops_cancelled_capture() {
        let report = verification_sample();
        let (job, _) = Job::begin(false).unwrap();
        job.commit(Some(Arc::new(Snapshot::new()))).unwrap();
        drop(job);
        assert!(verify_with(&report, |_| panic!("unexpected capture")).is_err());
        assert!(status().is_some());
        cancel().unwrap();
        let cancelled = verify_with(&report, |stop| {
            cancel().unwrap();
            assert!(stop.load(Ordering::Relaxed));
            Ok(Snapshot::new())
        });
        assert!(cancelled.is_err());
        assert!(verify_with(&report, |_| Err("interrupted".into())).is_err());
        assert!(verify_with(&report, |_| Ok(Snapshot::new())).is_ok());
        let empty = Snapshot::new().diff(&Snapshot::new());
        assert!(verify_with(&empty, |_| panic!("no added rows")).is_err());
    }

    #[test]
    fn inaccessible_or_redirected_parents_never_infer_removal() {
        let mut before = Snapshot::new();
        let mut after = Snapshot::new();
        let folder = r"c:\programs\example";
        let file = format!(r"{folder}\app.exe");
        before.entries.insert(file.clone(), entry(file, "file"));
        after.roots.insert(r"c:\programs".into());
        after.partial = true;
        assert!(before.diff(&after).items.is_empty());
        assert!(after.diff(&before).items.is_empty());
        after.complete.insert(r"c:\programs".into());
        after.opaque.insert(folder.into());
        assert!(before.diff(&after).items.is_empty());
        assert!(after.diff(&before).items.is_empty());
    }

    #[test]
    fn large_installs_keep_registration_and_full_counts() {
        let mut before = Snapshot::new();
        before.complete.insert(r"c:\programs".into());
        before.complete.insert(r"hkcu\uninstall".into());
        let mut after = Snapshot::new();
        for i in 0..REPORT_LIMIT {
            let path = format!(r"c:\programs\file{i}.dll");
            after.entries.insert(path.clone(), entry(path, "file"));
        }
        let path = r"hkcu\uninstall\example".to_string();
        after
            .entries
            .insert(path.clone(), entry(path, "registration"));
        let r = before.diff(&after);
        assert_eq!(r.items.len(), REPORT_LIMIT);
        assert_eq!(r.added, REPORT_LIMIT + 1);
        assert_eq!(r.items[0].kind, "registration");
        assert!(r.truncated);
    }

    #[test]
    fn cancelled_scan_has_no_usable_snapshot() {
        let stop = AtomicBool::new(true);
        assert!(Scan::new(&stop).capture().is_err());
    }

    #[test]
    #[ignore = "Reads local program metadata and software registry keys. Prints only counts."]
    fn live_readonly() {
        let now = Instant::now();
        let before = start().unwrap();
        assert!(before.scanned > 0);
        assert_eq!(status().unwrap().scanned, before.scanned);
        assert!(start().is_err());
        let report = finish().unwrap();
        assert!(status().is_none());
        assert!(report.after.scanned > 0);
        println!(
            "scanned={} -> {}, partial={} -> {}, differences={}, elapsed_ms={}",
            before.scanned,
            report.after.scanned,
            before.partial,
            report.after.partial,
            report.items.len(),
            now.elapsed().as_millis()
        );
        start().unwrap();
        cancel().unwrap();
        assert!(status().is_none());
        assert!(finish().is_err());
    }
}
