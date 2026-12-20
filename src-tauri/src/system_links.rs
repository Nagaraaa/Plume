//! Read-only references, not proof that a service or task is active or orphaned.
//! Never resolve, open or launch a referenced binary. Only totals leave this module.
use crate::{
    cleanup::Item,
    inventory::{reference_path, App, ReferenceTarget},
};
use quick_xml::{
    escape::unescape,
    events::Event,
    name::{Namespace, ResolveResult},
    NsReader,
};
use std::{
    borrow::Cow,
    collections::VecDeque,
    fs,
    io::{self, Read},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};
use windows::{
    core::{Interface, BSTR},
    Win32::System::{
        Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
            COINIT_MULTITHREADED,
        },
        TaskScheduler::{
            IExecAction, IRegisteredTask, ITaskService, TaskScheduler, TASK_ACTION_EXEC,
            TASK_ACTION_TYPE, TASK_ENUM_HIDDEN,
        },
        Variant::VARIANT,
    },
};
use windows_sys::Win32::{
    Foundation::ERROR_SUCCESS,
    Storage::FileSystem::{
        FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
        FILE_ATTRIBUTE_RECALL_ON_OPEN, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_NO_RECALL,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
    },
    System::Registry::{RegQueryValueExW, REG_DWORD, REG_EXPAND_SZ, REG_SZ},
};
use winreg::{
    enums::{HKEY_LOCAL_MACHINE, KEY_ENUMERATE_SUB_KEYS, KEY_QUERY_VALUE, KEY_WOW64_64KEY},
    RegKey,
};

const SERVICES: &str = r"SYSTEM\CurrentControlSet\Services";
const MAX_SERVICES: usize = 4096;
const MAX_ENTRIES: usize = 2048;
const MAX_FILE: u64 = 128 * 1024;
const MAX_TOTAL: u64 = 8 * 1024 * 1024;
const TASK_NS: &str = "http://schemas.microsoft.com/windows/2004/02/mit/task";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Service,
    Driver,
    Task,
}

impl Kind {
    fn from_type(value: u32) -> Option<Self> {
        match value {
            1 | 2 => Some(Self::Driver),
            // Own/shared processes, including interactive and per-user variants.
            0x10 | 0x20 | 0x110 | 0x120 | 0x50 | 0x60 | 0xd0 | 0xe0 => Some(Self::Service),
            _ => None,
        }
    }

    fn matches(self, target: &ReferenceTarget, raw: &str, expandable: bool) -> bool {
        if raw.contains(['\0', '\r', '\n']) {
            return false;
        }
        let value = raw.trim();
        let path = if let Some(quoted) = value.strip_prefix('"') {
            let Some((path, tail)) = quoted.split_once('"') else {
                return false;
            };
            if !tail.is_empty() && (self != Self::Service || !tail.starts_with([' ', '\t'])) {
                return false;
            }
            path
        } else if self == Self::Service {
            // Do not guess where a command with an unquoted space ends.
            value.split_ascii_whitespace().next().unwrap_or("")
        } else {
            // Driver paths and a task's Command field have no argument portion.
            value
        };
        let path = if self == Self::Driver {
            path.strip_prefix(r"\??\").unwrap_or(path)
        } else {
            path
        };
        // The account running a task or service may not be the current user.
        // Only resolve a machine-wide installation prefix, never its arguments.
        let expanded;
        let path = if let Some(prefix) = path.strip_prefix('%').filter(|_| expandable) {
            let Some((var, tail)) = prefix.split_once('%') else {
                return false;
            };
            if !matches!(
                var.to_ascii_lowercase().as_str(),
                "programfiles" | "programfiles(x86)" | "programw6432"
            ) || !tail.starts_with('\\')
                || tail.contains('%')
            {
                return false;
            }
            expanded = crate::native::expand(path);
            expanded.as_str()
        } else {
            path
        };
        if self != Self::Service {
            let lower = path.to_ascii_lowercase();
            if lower.contains(".exe ") || lower.contains(".sys ") {
                return false;
            }
        }
        let Some(file) = reference_path(path) else {
            return false;
        };
        let ext = if self == Self::Driver { "sys" } else { "exe" };
        file.extension().is_some_and(|e| e == ext) && target.matches(&file)
    }
}

#[derive(Default)]
struct Counts {
    services: usize,
    drivers: usize,
    tasks: usize,
    services_partial: bool,
    tasks_partial: bool,
    keys_seen: usize,
    entries_seen: usize,
}

impl Counts {
    fn append(&self, out: &mut Vec<Item>) {
        // Partial coverage is independent per source and never adds a finding.
        for (label, count, partial) in [
            ("Services Windows", self.services, self.services_partial),
            ("Pilotes Windows", self.drivers, self.services_partial),
            ("Planificateur de tâches", self.tasks, self.tasks_partial),
        ] {
            if count == 0 || out.iter().any(|it| it.path == label) {
                continue;
            }
            let suffix = if count == 1 { "" } else { "s" };
            out.push(Item {
                id: label.into(),
                path: label.into(),
                name: label.into(),
                category: "Référence système".into(),
                bytes: 0,
                partial,
                movable: false,
                modified: 0,
                digest: String::new(),
                reviewed: false,
                system_bin: false,
                safety: None,
                date: String::new(),
                note: format!("{count} référence{suffix} · lecture seule"),
            });
        }
    }
}

// Fixed buffers also bound malformed registry values before any decoding.
fn query<'a>(key: &RegKey, name: &str, buf: &'a mut [u8]) -> io::Result<(u32, &'a [u8])> {
    let wide: Vec<_> = name.encode_utf16().chain([0]).collect();
    let mut ty = 0;
    let mut len = buf.len() as u32;
    // The key, nul-terminated name and output buffers remain live for this call.
    let status = unsafe {
        RegQueryValueExW(
            key.raw_handle(),
            wide.as_ptr(),
            std::ptr::null(),
            &mut ty,
            buf.as_mut_ptr(),
            &mut len,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    Ok((ty, &buf[..len as usize]))
}

fn service_match(
    key: &RegKey,
    target: &ReferenceTarget,
    buf: &mut [u8],
) -> io::Result<Option<Kind>> {
    let (REG_DWORD, [a, b, c, d]) = query(key, "Type", &mut buf[..4])? else {
        return Ok(None);
    };
    let Some(kind) = Kind::from_type(u32::from_le_bytes([*a, *b, *c, *d])) else {
        return Ok(None);
    };
    if kind == Kind::Driver && matches!(target, ReferenceTarget::Exact(_)) {
        return Ok(None);
    }
    let (ty, image) = query(key, "ImagePath", buf)?;
    if !matches!(ty, REG_SZ | REG_EXPAND_SZ) || !image.len().is_multiple_of(2) {
        return Ok(None);
    }
    let words = image
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| u16::from_le_bytes(*p))
        .collect::<Vec<_>>();
    let image = String::from_utf16(&words).map_err(|_| io::ErrorKind::InvalidData)?;
    Ok(kind
        .matches(target, image.trim_end_matches('\0'), ty == REG_EXPAND_SZ)
        .then_some(kind))
}

fn services(target: &ReferenceTarget, counts: &mut Counts) {
    let deadline = Instant::now() + Duration::from_millis(400);
    let Ok(root) = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(SERVICES, KEY_ENUMERATE_SUB_KEYS | KEY_WOW64_64KEY)
    else {
        counts.services_partial = true;
        return;
    };
    let mut buf = vec![0; 16384];
    for entry in root.enum_keys() {
        if counts.keys_seen >= MAX_SERVICES || Instant::now() >= deadline || crate::cancelled() {
            counts.services_partial = true;
            break;
        }
        counts.keys_seen += 1;
        let result = entry
            .and_then(|name| root.open_subkey_with_flags(name, KEY_QUERY_VALUE | KEY_WOW64_64KEY))
            .and_then(|key| service_match(&key, target, &mut buf));
        match result {
            Ok(Some(Kind::Service)) => counts.services += 1,
            Ok(Some(Kind::Driver)) => counts.drivers += 1,
            Err(e) if e.kind() != io::ErrorKind::NotFound => counts.services_partial = true,
            _ => {}
        }
    }
}

fn decode(bytes: &[u8]) -> Option<Cow<'_, str>> {
    if let Some(data) = bytes.strip_prefix(&[0xff, 0xfe]) {
        let (words, tail) = data.as_chunks::<2>();
        if !tail.is_empty() {
            return None;
        }
        let text = char::decode_utf16(words.iter().map(|p| u16::from_le_bytes(*p)))
            .collect::<Result<String, _>>()
            .ok()?;
        Some(Cow::Owned(text))
    } else {
        Some(Cow::Borrowed(
            std::str::from_utf8(bytes)
                .ok()?
                .trim_start_matches('\u{feff}'),
        ))
    }
}

// A task counts at most once. Do not match text in Arguments, descriptions,
// triggers, custom Data elements, foreign namespaces or incomplete documents.
fn task_match(bytes: &[u8], target: &ReferenceTarget) -> Option<bool> {
    const TAGS: [&str; 4] = ["Task", "Actions", "Exec", "Command"];
    let xml = decode(bytes)?;
    if xml.contains('\0') {
        return None;
    }
    let mut reader = NsReader::from_str(&xml);
    let (mut depth, mut prefix) = (0usize, 0usize);
    let (mut seen_root, mut found) = (false, false);
    for _ in 0..8192 {
        let (ns, event) = reader.read_resolved_event().ok()?;
        match event {
            Event::Start(tag) => {
                if depth >= 32 || (depth == 0 && seen_root) {
                    return None;
                }
                if prefix == depth
                    && TAGS.get(depth).copied() == Some(tag.local_name().into_inner())
                    && ns == ResolveResult::Bound(Namespace(TASK_NS))
                {
                    if depth == 3 {
                        let text = reader.read_text(tag.name()).ok()?;
                        if text.len() > 4096 || text.contains('<') {
                            return None;
                        }
                        found |= Kind::Task.matches(target, &unescape(&text).ok()?, true);
                        continue;
                    }
                    prefix += 1;
                } else if depth == 0 {
                    return None;
                }
                seen_root = true;
                depth += 1;
            }
            Event::End(_) => {
                depth = depth.checked_sub(1)?;
                prefix = prefix.min(depth);
            }
            Event::DocType(_) => return None,
            Event::Eof => return (seen_root && depth == 0).then_some(found),
            Event::Comment(_) | Event::Decl(_) | Event::PI(_) => {}
            Event::Text(s) if s.trim().is_empty() => {}
            _ if depth == 0 => return None,
            _ => {}
        }
    }
    None
}

fn safe(meta: &fs::Metadata) -> bool {
    meta.file_attributes()
        & (FILE_ATTRIBUTE_REPARSE_POINT
            | FILE_ATTRIBUTE_OFFLINE
            | FILE_ATTRIBUTE_RECALL_ON_OPEN
            | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS)
        == 0
}

fn task_file(path: &Path, remaining: &mut u64, target: &ReferenceTarget) -> Option<bool> {
    let file = fs::File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_NO_RECALL | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .ok()?;
    let meta = file.metadata().ok()?;
    if !safe(&meta) || !meta.is_file() || meta.len() > MAX_FILE {
        return None;
    }
    *remaining = remaining.checked_sub(meta.len())?;
    let mut data = Vec::with_capacity(meta.len() as usize);
    file.take(meta.len()).read_to_end(&mut data).ok()?;
    if data.len() as u64 != meta.len() {
        return None;
    }
    task_match(&data, target)
}

fn tasks(root: &Path, target: &ReferenceTarget, counts: &mut Counts) {
    let mut budget = TaskBudget::new(Instant::now(), FILE_IDLE);
    if !crate::fingerprint::valid_path(root)
        || !root
            .ancestors()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .all(|p| fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && safe(&m)))
    {
        counts.tasks_partial = true;
        return;
    }
    let mut pending = VecDeque::from([(root.to_path_buf(), 0)]);
    let mut remaining = MAX_TOTAL;
    while let Some((dir, depth)) = pending.pop_front() {
        if crate::cancelled() || Instant::now() >= budget.until {
            counts.tasks_partial = true;
            return;
        }
        // The directory may have changed since we queued it.
        if !fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir() && safe(&m)) {
            counts.tasks_partial = true;
            continue;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            counts.tasks_partial = true;
            continue;
        };
        for entry in entries {
            if counts.entries_seen >= MAX_ENTRIES
                || remaining == 0
                || crate::cancelled()
                || Instant::now() >= budget.until
            {
                counts.tasks_partial = true;
                return;
            }
            counts.entries_seen += 1;
            let Ok((path, meta)) = entry.and_then(|e| Ok((e.path(), e.metadata()?))) else {
                counts.tasks_partial = true;
                continue;
            };
            if !safe(&meta) || path.as_os_str().len() > 1024 {
                counts.tasks_partial = true;
            } else if meta.is_dir() && depth < 8 {
                pending.push_back((path, depth + 1));
            } else if meta.is_file() && meta.len() <= MAX_FILE {
                match task_file(&path, &mut remaining, target) {
                    Some(true) => counts.tasks += 1,
                    Some(false) => {}
                    None => counts.tasks_partial = true,
                }
            } else {
                counts.tasks_partial = true;
            }
            budget.record(counts.entries_seen, Instant::now());
        }
    }
}

// Standard users often cannot enumerate System32\Tasks. The fallback runs in
// its own apartment. COM objects and paths stay there, only counters cross back.
const MAX_FOLDERS: usize = 384;
const MAX_ACTIONS: usize = 4096;
// A slow machine can keep making progress even after the first timeout.
// Bound both inactivity and total time for each enumeration method.
const FILE_IDLE: Duration = Duration::from_millis(700);
const RPC_IDLE: Duration = Duration::from_millis(1500);
const TASK_MAX: Duration = Duration::from_secs(4);
static SCHEDULER_BUSY: AtomicBool = AtomicBool::new(false);

#[derive(Default, Debug, Clone, Copy)]
struct Coverage {
    folders: usize,
    seen: usize,
    paths: usize,
    hits: usize,
    partial: bool,
}

// A stalled RPC may outlive the caller. Never start a second worker while
// that one still owns COM objects, and never retain the scan operation lock.
struct Slot;
impl Drop for Slot {
    fn drop(&mut self) {
        SCHEDULER_BUSY.store(false, Ordering::Release);
    }
}
struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        // This guard is created on the worker only after CoInitializeEx succeeds.
        unsafe { CoUninitialize() };
    }
}

struct Probe {
    target: ReferenceTarget,
    deadline: Instant,
    stop: Arc<AtomicBool>,
    updates: mpsc::Sender<Coverage>,
    counts: Coverage,
    actions: usize,
}

impl Probe {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Acquire) || Instant::now() >= self.deadline
    }

    fn progress(&self) {
        let _ = self.updates.send(Coverage {
            partial: true,
            ..self.counts
        });
    }

    fn inspect(&mut self, task: &IRegisteredTask) -> windows::core::Result<()> {
        // All pointers belong to this COM apartment. Out parameters live for
        // the call. Only read the action type and Exec.Path, never arguments.
        unsafe {
            let actions = task.Definition()?.Actions()?;
            let mut count = 0;
            actions.Count(&mut count)?;
            if count < 0 {
                self.counts.partial = true;
            }
            for index in 1..=count {
                if self.stopped() || self.actions >= MAX_ACTIONS {
                    self.counts.partial = true;
                    break;
                }
                self.actions += 1;
                let action = actions.get_Item(index)?;
                let mut kind = TASK_ACTION_TYPE::default();
                action.Type(&mut kind)?;
                if kind != TASK_ACTION_EXEC {
                    continue;
                }
                let mut path = BSTR::new();
                action.cast::<IExecAction>()?.Path(&mut path)?;
                self.counts.paths += 1;
                if path.len() > 4096 {
                    self.counts.partial = true;
                    continue;
                }
                let Ok(path) = String::from_utf16(&path) else {
                    self.counts.partial = true;
                    continue;
                };
                if Kind::Task.matches(&self.target, &path, true) {
                    self.counts.hits += 1;
                    break; // A task can have several matching actions.
                }
            }
        }
        Ok(())
    }

    fn walk(&mut self) -> windows::core::Result<()> {
        // No interface escapes this scope. Empty variants request the local
        // scheduler using the current token, without a remote server or login.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let _apartment = Apartment;
            let scheduler: ITaskService =
                CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
            let empty = VARIANT::default();
            scheduler.Connect(&empty, &empty, &empty, &empty)?;
            let root = scheduler.GetFolder(&BSTR::from("\\"))?;
            let mut queue = VecDeque::from([(root, 0usize)]);
            let mut requested = 1;
            while let Some((folder, depth)) = queue.pop_front() {
                if self.stopped() {
                    self.counts.partial = true;
                    break;
                }
                self.counts.folders += 1;
                self.progress();
                let list = folder
                    .GetTasks(TASK_ENUM_HIDDEN.0)
                    .and_then(|list| list.Count().map(|count| (list, count)));
                if let Ok((list, count)) = list {
                    for index in 1..=count {
                        if self.stopped()
                            || self.counts.seen >= MAX_ENTRIES
                            || self.actions >= MAX_ACTIONS
                        {
                            self.counts.partial = true;
                            return Ok(());
                        }
                        self.counts.seen += 1;
                        if list
                            .get_Item(&VARIANT::from(index))
                            .and_then(|task| self.inspect(&task))
                            .is_err()
                        {
                            self.counts.partial = true;
                        }
                        self.progress();
                    }
                } else {
                    self.counts.partial = true;
                }
                if self.stopped() {
                    self.counts.partial = true;
                    break;
                }
                let children = folder
                    .GetFolders(0)
                    .and_then(|list| list.Count().map(|count| (list, count)));
                let Ok((children, count)) = children else {
                    self.counts.partial = true;
                    continue;
                };
                for index in 1..=count {
                    if self.stopped() || depth >= 8 || requested >= MAX_FOLDERS {
                        self.counts.partial = true;
                        break;
                    }
                    requested += 1;
                    match children.get_Item(&VARIANT::from(index)) {
                        Ok(child) => queue.push_back((child, depth + 1)),
                        Err(_) => self.counts.partial = true,
                    }
                }
            }
        }
        Ok(())
    }
}

struct TaskBudget {
    idle: Duration,
    until: Instant,
    hard_limit: Instant,
    progress: usize,
}

impl TaskBudget {
    fn new(start: Instant, idle: Duration) -> Self {
        Self {
            idle,
            until: start + idle,
            hard_limit: start + TASK_MAX,
            progress: 0,
        }
    }

    fn observe(&mut self, update: &Coverage, now: Instant) {
        self.record(update.folders + update.seen, now);
    }

    fn record(&mut self, progress: usize, now: Instant) {
        if progress > self.progress && now < self.until {
            self.progress = progress;
            self.until = (now + self.idle).min(self.hard_limit);
        }
    }
}

fn collect_updates(
    rx: mpsc::Receiver<Coverage>,
    mut budget: TaskBudget,
    stop: &AtomicBool,
) -> Option<Coverage> {
    let mut last = None;
    loop {
        let remaining = budget.until.saturating_duration_since(Instant::now());
        if remaining.is_zero() || crate::cancelled() {
            stop.store(true, Ordering::Release);
            return rx.try_iter().last().or(last);
        }
        match rx.recv_timeout(remaining.min(Duration::from_millis(15))) {
            Ok(update) => {
                budget.observe(&update, Instant::now());
                last = Some(update);
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return last,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
}

fn scheduler(target: &ReferenceTarget) -> Option<Coverage> {
    SCHEDULER_BUSY
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .ok()?;
    let slot = Slot;
    let budget = TaskBudget::new(Instant::now(), RPC_IDLE);
    let stop = Arc::new(AtomicBool::new(false));
    let (updates, rx) = mpsc::channel();
    let mut probe = Probe {
        target: match target {
            ReferenceTarget::Directory(dir) => ReferenceTarget::Directory(dir.clone()),
            ReferenceTarget::Exact(exe) => ReferenceTarget::Exact(exe.clone()),
        },
        deadline: budget.hard_limit,
        stop: Arc::clone(&stop),
        updates,
        counts: Coverage::default(),
        actions: 0,
    };
    std::thread::Builder::new()
        .name("plume-task-reader".into())
        .spawn(move || {
            let _slot = slot;
            if probe.walk().is_ok() {
                let _ = probe.updates.send(probe.counts);
            }
        })
        .ok()?;
    collect_updates(rx, budget, &stop)
}

fn scheduled_tasks(target: &ReferenceTarget, counts: &mut Counts) -> Option<Coverage> {
    #[cfg(test)]
    if std::env::var_os("PLUME_HIVE_CASE").is_some() {
        tasks(
            &crate::cleanup::envpath("LOCALAPPDATA").join("FixtureTasks"),
            target,
            counts,
        );
        return None;
    }
    tasks(&crate::native::system().join("Tasks"), target, counts);
    // Never combine the two sources: a task may be visible through both.
    if !counts.tasks_partial || counts.entries_seen != 0 || crate::cancelled() {
        return None;
    }
    let coverage = scheduler(target)?;
    counts.entries_seen = coverage.seen;
    counts.tasks = coverage.hits;
    counts.tasks_partial = coverage.partial;
    Some(coverage)
}

pub fn extend(out: &mut Vec<Item>, app: &App, incomplete: &mut Vec<&'static str>) {
    let Some(target) = ReferenceTarget::for_shortcut(app) else {
        return;
    };
    if crate::cancelled() {
        return;
    }
    let mut counts = Counts::default();
    services(&target, &mut counts);
    if !crate::cancelled() {
        let _ = scheduled_tasks(&target, &mut counts);
    }
    counts.append(out);
    if counts.services_partial {
        incomplete.push("Services et pilotes");
    }
    if counts.tasks_partial {
        incomplete.push("Tâches planifiées");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn product() -> ReferenceTarget {
        ReferenceTarget::Directory(reference_path(r"C:\Programs\Atlas Suite").unwrap())
    }

    #[test]
    fn service_and_driver_paths_are_distinct_and_never_resolved() {
        let target = product();
        assert_eq!(Kind::from_type(0x10), Some(Kind::Service));
        assert_eq!(Kind::from_type(0x20), Some(Kind::Service));
        assert_eq!(Kind::from_type(1), Some(Kind::Driver));
        assert_eq!(Kind::from_type(2), Some(Kind::Driver));
        assert_eq!(Kind::from_type(0x11), None);
        assert!(Kind::Service.matches(
            &target,
            r#""C:\Programs\Atlas Suite\Bin\Helper.exe" --start"#,
            false
        ));
        assert!(Kind::Driver.matches(
            &target,
            r"\??\C:\PROGRAMS\ATLAS SUITE\bin\driver.SYS",
            false
        ));
        for raw in [
            r"C:\Programs\Atlas Suite\Bin\Helper.exe",
            r#""C:\Programs\Atlas Suite 2\Helper.exe""#,
            r#""C:\Programs\Atlas Suite\..\Other\Helper.exe""#,
            r#""C:\Programs\Atlas Suite\driver.sys""#,
            r#""C:\Programs\Atlas Suite\app.exe"tail"#,
            r#""C:\Other\Host.exe" "C:\Programs\Atlas Suite\Bin\Helper.exe""#,
            r"\\server\Atlas Suite\Helper.exe",
            r#""%LOCALAPPDATA%\Atlas Suite\Helper.exe""#,
        ] {
            assert!(!Kind::Service.matches(&target, raw, true));
        }
        assert!(!Kind::Driver.matches(&target, r"C:\Programs\Atlas Suite\Helper.exe", false));
        assert!(!Kind::Driver.matches(&target, r"System32\drivers\Atlas.sys", false));
        assert!(!Kind::Driver.matches(
            &target,
            r"C:\Programs\Atlas Suite\driver.sys --test",
            false
        ));
    }

    #[test]
    fn only_a_known_location_or_independent_exact_binary_can_match() {
        let app = App {
            name: "Atlas Suite".into(),
            ..App::default()
        };
        assert!(ReferenceTarget::for_shortcut(&app).is_none());
        let mut code = crate::inventory::code_fixture();
        let target = ReferenceTarget::for_shortcut(&code).unwrap();
        assert!(Kind::Task.matches(&target, r"C:\Programs\Microsoft VS Code\Code.exe", true));
        assert!(!Kind::Task.matches(&target, r"C:\Programs\Microsoft VS Code\other.exe", true));
        assert!(!Kind::Driver.matches(&target, r"C:\Programs\Microsoft VS Code\Code.sys", false));
        code.shared = "Other product".into();
        assert!(ReferenceTarget::for_shortcut(&code).is_none());
    }

    fn task(actions: &str) -> String {
        format!(r#"<Task xmlns="{TASK_NS}"><Actions Context="Author">{actions}</Actions></Task>"#)
    }

    #[test]
    fn task_checks_command_only_and_accepts_utf16_and_xml_escapes() {
        let target = product();
        let xml = task(
            r#"<Exec><Command>C:\Other\Host.exe</Command></Exec>
               <Exec><Command>&quot;C:\Programs\Atlas Suite\A&amp;B.exe&quot;</Command>
               <Arguments>private</Arguments></Exec>"#,
        );
        assert_eq!(task_match(xml.as_bytes(), &target), Some(true));
        let utf16 = "\u{feff}"
            .encode_utf16()
            .chain(xml.encode_utf16())
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>();
        assert_eq!(task_match(&utf16, &target), Some(true));
        assert_eq!(task_match(&utf16[..utf16.len() - 1], &target), None);
        for bad in [
            r"<Exec><Command>C:\Other\Host.exe</Command><Arguments>C:\Programs\Atlas Suite\atlas.exe</Arguments></Exec>",
            r"<Data><Exec><Command>C:\Programs\Atlas Suite\atlas.exe</Command></Exec></Data>",
            r#"<Exec xmlns="other"><Command>C:\Programs\Atlas Suite\atlas.exe</Command></Exec>"#,
            r"<Exec><Command>C:\Programs\Atlas Suite\atlas.exe --run tool.exe</Command></Exec>",
        ] {
            assert_eq!(task_match(task(bad).as_bytes(), &target), Some(false));
        }
    }

    #[test]
    fn task_rejects_malformed_or_unbounded_xml() {
        let target = product();
        let good = task(r"<Exec><Command>C:\Programs\Atlas Suite\atlas.exe</Command></Exec>");
        for bad in [
            good.replace(TASK_NS, "wrong"),
            good.replace("</Task>", ""),
            format!("<!DOCTYPE Task>{good}"),
            format!("{good}{good}"),
            task(&"<Exec>".repeat(35)),
        ] {
            assert_eq!(task_match(bad.as_bytes(), &target), None);
        }
    }

    #[test]
    fn only_generic_partial_totals_are_reported() {
        let mut rows = vec![];
        let mut counts = Counts {
            tasks_partial: true,
            ..Counts::default()
        };
        counts.append(&mut rows);
        assert!(rows.is_empty());
        counts.services = 1;
        counts.drivers = 2;
        counts.tasks = 3;
        counts.append(&mut rows);
        counts.append(&mut rows);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].note, "1 référence · lecture seule");
        assert_eq!(rows[1].note, "2 références · lecture seule");
        assert_eq!(rows[2].note, "3 références · lecture seule");
        assert!(rows
            .iter()
            .all(|i| i.category == "Référence système" && !i.movable));
        assert!(!rows[0].partial && !rows[1].partial && rows[2].partial);
        assert!(!serde_json::to_string(&rows).unwrap().contains('\\'));
    }

    #[test]
    fn scheduler_timeout_preserves_progress_without_waiting_for_rpc() {
        let stop = AtomicBool::new(false);
        let (tx, rx) = mpsc::channel();
        tx.send(Coverage {
            seen: 12,
            hits: 2,
            partial: true,
            ..Coverage::default()
        })
        .unwrap();
        let mut budget = TaskBudget::new(Instant::now(), RPC_IDLE);
        budget.until = Instant::now();
        let stats = collect_updates(rx, budget, &stop).unwrap();
        assert!(stop.load(Ordering::Acquire) && stats.partial);
        assert_eq!((stats.seen, stats.hits), (12, 2));
        assert!(tx.send(Coverage::default()).is_err());
    }

    #[test]
    fn scheduler_final_counts_replace_intermediate_snapshots() {
        let stop = AtomicBool::new(false);
        let (tx, rx) = mpsc::channel();
        tx.send(Coverage {
            hits: 1,
            partial: true,
            ..Coverage::default()
        })
        .unwrap();
        tx.send(Coverage {
            hits: 2,
            ..Coverage::default()
        })
        .unwrap();
        drop(tx);
        let stats = collect_updates(rx, TaskBudget::new(Instant::now(), RPC_IDLE), &stop).unwrap();
        assert!(!stats.partial);
        assert_eq!(stats.hits, 2);
    }

    #[test]
    fn task_files_need_continuous_progress_and_still_have_a_hard_limit() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut budget = TaskBudget::new(start, FILE_IDLE);
        budget.record(1, at(600));
        budget.record(1, at(1200));
        assert_eq!(budget.until, at(1300));
        budget.record(2, at(1300));
        assert_eq!(budget.until, at(1300));

        let mut busy = TaskBudget::new(start, FILE_IDLE);
        for n in 1..=6 {
            busy.record(n, at(n as u64 * 600));
        }
        assert_eq!(busy.until, at(4000));
    }

    #[test]
    fn slow_task_enumeration_renews_only_while_progressing_and_never_past_the_cap() {
        let start = Instant::now();
        let mut budget = TaskBudget::new(start, RPC_IDLE);
        let at = |ms| start + Duration::from_millis(ms);
        let mut report = Coverage {
            seen: 102,
            partial: true,
            ..Coverage::default()
        };
        assert_eq!(budget.until, at(1500));
        budget.observe(&report, at(1400));
        assert!(budget.until > at(1501));
        budget.observe(&report, at(2200));
        assert_eq!(budget.until, at(2900));
        report.seen += 1;
        budget.observe(&report, at(2800));
        assert_eq!(budget.until, at(4000));
        report.folders += 1;
        budget.observe(&report, at(3900));
        assert_eq!(budget.until, at(4000));
    }

    #[test]
    fn a_stalled_scheduler_cannot_reopen_an_expired_scan() {
        let start = Instant::now();
        let mut budget = TaskBudget::new(start, RPC_IDLE);
        let expired = budget.until;
        budget.observe(
            &Coverage {
                folders: 1,
                ..Coverage::default()
            },
            expired,
        );
        assert_eq!(budget.until, expired);
    }

    #[test]
    fn an_unreadable_task_still_produces_a_partial_result() {
        let (tx, rx) = mpsc::channel();
        tx.send(Coverage {
            seen: 119,
            partial: true,
            ..Coverage::default()
        })
        .unwrap();
        drop(tx);
        let stats = collect_updates(
            rx,
            TaskBudget::new(Instant::now(), RPC_IDLE),
            &AtomicBool::new(false),
        )
        .unwrap();
        assert!(stats.partial);
        assert_eq!(stats.seen, 119);
    }

    #[test]
    #[ignore = "Optional read-only Windows inventory, no service or task is started"]
    fn live_readonly_system_links() {
        let synthetic = ReferenceTarget::Directory(
            reference_path(r"C:\Programs\Plume Synthetic Readonly Target").unwrap(),
        );
        let mut counts = Counts::default();
        let start = Instant::now();
        services(&synthetic, &mut counts);
        let registry_ms = start.elapsed().as_millis();
        let start = Instant::now();
        let scheduler = scheduled_tasks(&synthetic, &mut counts);
        let route = if scheduler.is_some() {
            "com"
        } else if counts.tasks_partial && counts.entries_seen == 0 {
            "unavailable"
        } else {
            "xml"
        };
        eprintln!(
            "registry_ms={registry_ms} tasks_ms={} keys={} entries={} registry_partial={} tasks_partial={} route={route} folders={} exec_paths={}",
            start.elapsed().as_millis(),
            counts.keys_seen,
            counts.entries_seen,
            counts.services_partial,
            counts.tasks_partial,
            scheduler.as_ref().map_or(0, |s| s.folders),
            scheduler.as_ref().map_or(0, |s| s.paths),
        );
        assert!(counts.keys_seen <= MAX_SERVICES && counts.entries_seen <= MAX_ENTRIES);
        assert_eq!(counts.services + counts.drivers + counts.tasks, 0);
    }
}
