//! Accept explicit product settings or a redundant, byte-identical copy
//! of verified preferences created alongside them in the same profile.
use super::{digest, App, Kind, Record};
use crate::{cleanup, empty_install, fingerprint, inventory, registry};
use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
};
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
    System::Registry::{RegQueryValueExW, REG_SZ},
};
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

const CATALOG: &str = r"HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall";
const MAX_SIBLINGS: u32 = 128;
const MAX_APPS: usize = 512;
const MAX_CACHE_UNITS: usize = 512;

pub(super) fn cache_file(path: &Path, directory: bool) -> bool {
    !directory && path.as_os_str() == "cache.bin"
}

fn machine_registration(app: &App) -> bool {
    app.scope == "PC"
        && !app.version.trim().is_empty()
        && app.family.is_empty()
        && app.id.strip_prefix("HKLM:").is_some_and(|id| {
            !id.trim().is_empty()
                && !id.contains(['\\', '/', '\0'])
                && app.key == format!(r"{CATALOG}\{id}")
        })
}

pub(super) fn machine_dir(app: &App) -> Option<PathBuf> {
    // Avoid a full inventory and a Program Files lookup for applications
    // without an existing candidate. No other profile is inspected.
    if !machine_registration(app) || !cleanup::plain(&Kind::Low.path(&app.name)) {
        return None;
    }
    Some(empty_install::program_files(false)?.join(&app.name))
}

pub(super) fn known_parent(path: &Path) -> bool {
    use windows::Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{FOLDERID_LocalAppDataLow, SHGetKnownFolderPath, KF_FLAG_DONT_VERIFY},
    };
    // SAFETY: the returned, NUL-terminated string is used only on success
    // and released once. No creation flags and no path from the registry.
    let shell = unsafe {
        let Ok(raw) = SHGetKnownFolderPath(&FOLDERID_LocalAppDataLow, KF_FLAG_DONT_VERIFY, None)
        else {
            return false;
        };
        let result = raw.to_string();
        CoTaskMemFree(Some(raw.as_ptr().cast()));
        result
    };
    shell.is_ok_and(|root| path.parent() == Some(Path::new(&root)))
}

fn vendor_key(app: &App) -> Option<RegKey> {
    if !registry::allowed_part(&app.publisher) || !registry::allowed_part(&app.name) {
        return None;
    }
    let software = registry::open_plain(&RegKey::predef(HKEY_CURRENT_USER), "Software", 0)?;
    registry::open_plain(&software, &app.publisher, 0)
}

fn stamp(key: &RegKey) -> Option<u64> {
    let info = key.query_info().ok()?;
    let time = info.last_write_time;
    let value = (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    (value != 0 && info.sub_keys == 0 && info.values == 4).then_some(value)
}

fn declaration(app: &App, path: &Path) -> Option<u64> {
    let key = registry::open_plain(&vendor_key(app)?, &app.name, 0)?;
    let before = stamp(&key)?;
    if !declared(app, path.to_str()?, |name, expected| {
        registry::tree::matches_text(&key, name, expected)
    }) {
        return None;
    }
    (stamp(&key)? == before).then_some(before)
}

fn declared(app: &App, path: &str, exact: impl Fn(&str, &str) -> bool) -> bool {
    let fields = [
        ("Publisher", app.publisher.as_str()),
        ("ProductName", app.name.as_str()),
        ("InstallLocation", app.location.as_str()),
        ("CacheDir", path),
    ];
    fields.into_iter().all(|(name, value)| exact(name, value))
}

// Missing declarations are fine for a peer. An unreadable or ambiguous
// declaration cannot be used to establish exclusive ownership.
fn disjoint(cache: &Path, other: &str) -> bool {
    !other.contains('~')
        && inventory::reference_path(other.trim_end_matches('\\'))
            .is_some_and(|p| !p.starts_with(cache) && !cache.starts_with(p))
}

#[derive(Clone, Copy)]
enum Level {
    Publisher,
    Product,
}

impl Level {
    fn accepts(self, children: u32) -> bool {
        match self {
            Self::Publisher => children <= MAX_SIBLINGS,
            // A nested preference might refer to this cache. Do not descend.
            Self::Product => children == 0,
        }
    }
}

fn distinct_value(cache: &Path, kind: u32, bytes: u32, buffer: &[u16]) -> bool {
    if kind != REG_SZ || !bytes.is_multiple_of(2) {
        return false;
    }
    buffer
        .get(..bytes as usize / 2)
        .and_then(|units| units.strip_suffix(&[0]))
        .and_then(|units| String::from_utf16(units).ok())
        .is_some_and(|text| disjoint(cache, &text))
}

fn independent(key: &RegKey, level: Level, cache: &Path) -> bool {
    let Ok(before) = key.query_info() else {
        return false;
    };
    if !level.accepts(before.sub_keys) {
        return false;
    }
    // Read one bounded value. Even if it grows concurrently, no other values
    // are read and an oversized, malformed or inaccessible declaration vetoes.
    let mut buffer = [0u16; MAX_CACHE_UNITS];
    let mut bytes = size_of_val(&buffer) as u32;
    let mut kind = 0;
    // SAFETY: key and the aligned buffer live for the call, size is in bytes.
    let status = unsafe {
        RegQueryValueExW(
            key.raw_handle(),
            windows_sys::w!("CacheDir"),
            std::ptr::null(),
            &mut kind,
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if status != ERROR_FILE_NOT_FOUND
        && (status != ERROR_SUCCESS || !distinct_value(cache, kind, bytes, &buffer))
    {
        return false;
    }
    key.query_info().is_ok_and(|after| {
        before.sub_keys == after.sub_keys
            && before.last_write_time.dwHighDateTime == after.last_write_time.dwHighDateTime
            && before.last_write_time.dwLowDateTime == after.last_write_time.dwLowDateTime
    })
}

fn other_product(base: &RegKey, name: &str) -> Option<Option<RegKey>> {
    use windows_sys::Win32::System::Registry::{KEY_READ, KEY_WOW64_64KEY, REG_OPTION_OPEN_LINK};
    if let Some(key) = registry::open_plain(base, name, 0) {
        return Some(Some(key));
    }
    // Distinguish an absent key from a link or an access failure.
    base.open_subkey_with_options_flags(name, REG_OPTION_OPEN_LINK, KEY_READ | KEY_WOW64_64KEY)
        .is_err_and(|e| e.kind() == ErrorKind::NotFound)
        .then_some(None)
}

fn no_peer(app: &App, cache: &Path, current: &[App]) -> Option<()> {
    let vendor = vendor_key(app)?;
    let before = vendor.query_info().ok()?;
    if current.len() > MAX_APPS || !independent(&vendor, Level::Publisher, cache) {
        return None;
    }
    // Include unregistered editions and shared settings under this publisher.
    let mut matched = false;
    let mut count = 0;
    for entry in vendor.enum_keys() {
        let name = entry.ok()?;
        count += 1;
        if count > MAX_SIBLINGS || crate::cancelled() {
            return None;
        }
        if name == app.name {
            matched = true;
        } else if !independent(
            &registry::open_plain(&vendor, &name, 0)?,
            Level::Product,
            cache,
        ) {
            return None;
        }
    }
    let after = vendor.query_info().ok()?;
    if !matched
        || count != before.sub_keys
        || count != after.sub_keys
        || before.last_write_time.dwHighDateTime != after.last_write_time.dwHighDateTime
        || before.last_write_time.dwLowDateTime != after.last_write_time.dwLowDateTime
    {
        return None;
    }
    // Only named keys of registered products. Never walk the rest of HKCU.
    let software = registry::open_plain(&RegKey::predef(HKEY_CURRENT_USER), "Software", 0)?;
    for peer in current.iter().filter(|other| other.id != app.id) {
        if crate::cancelled() {
            return None;
        }
        if cleanup::same_windows_name(&peer.publisher, &app.publisher)? {
            continue; // already checked all children above
        }
        if !registry::allowed_part(&peer.publisher) || !registry::allowed_part(&peer.name) {
            continue;
        }
        if let Some(parent) = other_product(&software, &peer.publisher)? {
            if !independent(&parent, Level::Publisher, cache) {
                return None;
            }
            if let Some(key) = other_product(&parent, &peer.name)? {
                if !independent(&key, Level::Product, cache) {
                    return None;
                }
            }
        }
    }
    Some(())
}

pub(super) fn exclusive(app: &App, path: &Path, current: &[App]) -> bool {
    path.to_str()
        .and_then(inventory::reference_path)
        .is_some_and(|cache| no_peer(app, &cache, current).is_some())
}

pub(super) const COPY: &str = "Copie des préférences";

pub(super) enum Declaration {
    Explicit {
        stamp: u64,
        uninstaller: PathBuf,
    },
    Duplicate {
        stamp: u64,
        local: String,
        roaming: String,
        created: u64,
    },
}

fn absent_setting(key: &RegKey, name: &str) -> bool {
    let wide: Vec<_> = name.encode_utf16().chain([0]).collect();
    // SAFETY: NUL-terminated constant field name, no data is requested.
    unsafe {
        RegQueryValueExW(
            key.raw_handle(),
            wide.as_ptr(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        ) == ERROR_FILE_NOT_FOUND
    }
}

fn identity_time(app: &App) -> Option<u64> {
    if app.scope != "Session" || !empty_install::distinctive(&app.name, &app.publisher) {
        return None;
    }
    let key = registry::open_plain(&vendor_key(app)?, &app.name, 0)?;
    // An incomplete/conflicting explicit declaration never falls back to
    // the duplicate rule. Only ordinary product settings may corroborate it.
    if ![
        "CacheDir",
        "DataDir",
        "InstallLocation",
        "ProductName",
        "Publisher",
    ]
    .iter()
    .all(|name| absent_setting(&key, name))
    {
        return None;
    }
    let info = key.query_info().ok()?;
    if info.values == 0 || info.sub_keys != 0 {
        return None;
    }
    let (time, _) = crate::machine_key::leaf_fingerprint(&key)?;
    Some(time)
}

// Require the two ordinary files AND both dedicated directories to have
// been created together, shortly after this app's user settings. Matching
// timestamps alone (or equal small payloads by themselves) never suffice.
fn paired(stamp: u64, times: [u64; 4], bytes: u64) -> bool {
    let t = times[0];
    stamp != 0
        && t >= stamp
        && t - stamp <= 2 * 10_000_000
        && !t.is_multiple_of(10_000_000)
        && times.iter().all(|n| *n == t)
        && (1..=1024 * 1024).contains(&bytes)
}

fn duplicate_time(app: &App, low: &Path, stamp: u64) -> Option<u64> {
    use std::{io::Read, os::windows::fs::MetadataExt};
    use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM};
    let prefs = Kind::Roaming.path(&app.name);
    if !cleanup::plain(&prefs) || !empty_install::no_streams(&prefs) {
        return None;
    }
    let mut list = std::fs::read_dir(&prefs).ok()?;
    let first = list.next()?.ok()?;
    if list.next().is_some()
        || !matches!(
            first.file_name().to_str()?,
            "prefs.ini" | "preferences.ini" | "settings.ini"
        )
    {
        return None;
    }
    let source = first.path();
    let copy = low.join("cache.bin");
    const ERR: &str = "Copie non vérifiée.";
    fingerprint::with_pinned_file(&source, |mut a| {
        fingerprint::with_pinned_file(&copy, |mut b| {
            let left = a.metadata().map_err(|_| ERR)?;
            let right = b.metadata().map_err(|_| ERR)?;
            let dirs = [
                std::fs::symlink_metadata(&prefs).map_err(|_| ERR)?,
                std::fs::symlink_metadata(low).map_err(|_| ERR)?,
            ];
            let t = left.creation_time();
            if left.len() != right.len()
                || !paired(
                    stamp,
                    [
                        t,
                        right.creation_time(),
                        dirs[0].creation_time(),
                        dirs[1].creation_time(),
                    ],
                    left.len(),
                )
                || !fingerprint::unnamed_only(&source)
                || !fingerprint::unnamed_only(&copy)
                || [&left, &right, &dirs[0], &dirs[1]].iter().any(|m| {
                    m.file_attributes() & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) != 0
                })
                || left.last_write_time() != t
                || right.last_write_time() != t
            {
                return Err(ERR.into());
            }
            let mut x = [0u8; 8192];
            let mut y = [0u8; 8192];
            let mut remaining = left.len() as usize;
            while remaining > 0 {
                let n = x.len().min(remaining);
                a.read_exact(&mut x[..n]).map_err(|_| ERR)?;
                b.read_exact(&mut y[..n]).map_err(|_| ERR)?;
                if x[..n] != y[..n] {
                    return Err(ERR.into());
                }
                remaining -= n;
            }
            Ok(t)
        })
    })
    .ok()
}

fn duplicate(app: &App, path: &Path) -> Option<Declaration> {
    let stamp = identity_time(app)?;
    let prefs = Kind::Roaming.path(&app.name);
    let roaming = digest(Kind::Roaming, &prefs, &prefs, None)?;
    let created = duplicate_time(app, path, stamp)?;
    // The Local profile contains an independent, complete product label.
    let local = super::temporary::local_cache(app)?;
    Some(Declaration::Duplicate {
        stamp,
        local,
        roaming,
        created,
    })
}

impl Declaration {
    pub(super) fn is_copy(&self) -> bool {
        matches!(self, Self::Duplicate { .. })
    }
    pub(super) fn valid(&self, app: &App, path: &Path) -> bool {
        match self {
            Self::Explicit { stamp, uninstaller } => {
                (app.scope == "Session" || crate::shortcuts::executable_absent(uninstaller))
                    && declaration(app, path) == Some(*stamp)
            }
            Self::Duplicate {
                stamp,
                local,
                roaming,
                created,
            } => matches!(duplicate(app,path),
                Some(Self::Duplicate{stamp:s,local:l,roaming:r,created:t})
                if *stamp==s && *local==l && *roaming==r && *created==t),
        }
    }
}

pub(super) fn capture(app: &App, uninstaller: &Path) -> Option<Record> {
    let kind = Kind::Low;
    let path = kind.path(&app.name);
    if !matches!(
        uninstaller.file_name()?.to_str()?,
        "uninstall.exe" | "unins000.exe"
    ) || !cleanup::plain(uninstaller)
        || !uninstaller.is_file()
        || !fingerprint::valid_path(&path)
        || !cleanup::plain(&path)
        || !known_parent(&path)
    {
        return None;
    }
    let hash = digest(kind, &path, &path, None)?;
    let evidence = if let Some(stamp) = declaration(app, &path) {
        Declaration::Explicit {
            stamp,
            uninstaller: uninstaller.into(),
        }
    } else {
        duplicate(app, &path)?
    };
    Some(Record {
        object: crate::fingerprint::object_id(&path)?,
        kind,
        path,
        hash,
        declaration: Some(evidence),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coincident_creation_requires_both_files_and_both_directories() {
        let t = 55_678_901;
        assert!(paired(t - 500, [t; 4], 100));
        for i in 0..4 {
            let mut times = [t; 4];
            times[i] += 1;
            assert!(!paired(t - 500, times, 100));
        }
        for (start, times, size) in [
            (t + 1, [t; 4], 100),
            (t - 25_000_000, [t; 4], 100),
            (t, [t; 4], 0),
            (t, [t; 4], 1_048_577),
            (t, [60_000_000; 4], 100),
        ] {
            assert!(!paired(start, times, size));
        }
    }

    const CACHE: &str = r"C:\Users\Lab\AppData\LocalLow\Sample App";
    fn app() -> App {
        App {
            id: "HKLM:Sample".into(),
            key: format!(r"{CATALOG}\Sample"),
            scope: "PC".into(),
            name: "Sample App".into(),
            publisher: "Sample Tools".into(),
            location: r"C:\Program Files\Sample App".into(),
            version: "2.0".into(),
            ..App::default()
        }
    }

    #[test]
    fn machine_case_requires_a_native_registration() {
        let mut a = app();
        assert!(machine_registration(&a));
        for id in [
            "HKLM32:Sample",
            "HKCU:Sample",
            "HKLM:",
            "HKLM:Sample Beta",
            r"HKLM:Sample\child",
        ] {
            a.id = id.into();
            assert!(!machine_registration(&a));
        }
        let mut a = app();
        a.version.clear();
        assert!(!machine_registration(&a));
    }

    #[test]
    fn all_four_declarations_must_corroborate_the_same_installation() {
        let fields = [
            ("ProductName", "Sample App"),
            ("InstallLocation", r"C:\Program Files\Sample App"),
            ("Publisher", "Sample Tools"),
            ("CacheDir", CACHE),
        ];
        let exact = |name: &str, text: &str| fields.contains(&(name, text));
        assert!(declared(&app(), CACHE, exact));
        for (missing, _) in fields {
            assert!(!declared(&app(), CACHE, |name, text| name != missing
                && exact(name, text)));
        }
        assert!(!declared(&app(), &format!("{CACHE} Beta"), exact));
        let mut peer = app();
        peer.location.push_str(" Beta");
        assert!(!declared(&peer, CACHE, exact));
    }

    #[test]
    fn parent_child_or_identical_peer_reference_blocks_a_move() {
        let cache = inventory::reference_path(CACHE).unwrap();
        for other in [
            CACHE,
            &CACHE.to_uppercase(),
            &format!(r"{CACHE}\nested"),
            r"C:\Users\Lab\AppData\LocalLow",
            r"C:\Users\Lab\AppData\LocalLow\SAMPLE~1",
            r"%USERPROFILE%\AppData\LocalLow\Sample App",
            r"\\server\users\cache",
        ] {
            assert!(!disjoint(&cache, other));
        }
        assert!(disjoint(&cache, &format!("{CACHE} Beta")));
    }

    #[test]
    fn a_publisher_may_have_children_but_a_peer_with_nested_preferences_blocks() {
        assert!(Level::Publisher.accepts(3));
        assert!(Level::Publisher.accepts(MAX_SIBLINGS));
        assert!(!Level::Publisher.accepts(MAX_SIBLINGS + 1));
        assert!(Level::Product.accepts(0));
        assert!(!Level::Product.accepts(1));
        assert!(!Level::Product.accepts(u32::MAX));
    }

    #[test]
    fn peer_and_publisher_need_a_complete_distinct_reg_sz_if_cache_dir_exists() {
        let cache = inventory::reference_path(CACHE).unwrap();
        let text = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
        let shared = text(CACHE);
        let separate = text(&format!("{CACHE} Beta"));
        let bytes = (separate.len() * 2) as u32;
        assert!(distinct_value(&cache, REG_SZ, bytes, &separate));
        assert!(!distinct_value(
            &cache,
            REG_SZ,
            (shared.len() * 2) as u32,
            &shared
        ));
        assert!(!distinct_value(&cache, 2, bytes, &separate)); // REG_EXPAND_SZ
        for size in [0, bytes - 2, bytes - 1, bytes + 2, u32::MAX] {
            assert!(!distinct_value(&cache, REG_SZ, size, &separate));
        }
        let mut malformed = separate.clone();
        malformed[4] = 0;
        assert!(!distinct_value(&cache, REG_SZ, bytes, &malformed));
        malformed[4] = 0xD800;
        assert!(!distinct_value(&cache, REG_SZ, bytes, &malformed));
    }

    #[test]
    fn a_document_or_shared_subfolder_vetoes_even_a_declared_cache() {
        assert!(cache_file(Path::new("cache.bin"), false));
        assert!(!cache_file(Path::new("cache.bin"), true));
        for entry in [
            "Personal.docx",
            "Shared",
            "cache.bin:extra",
            r"Shared\cache.bin",
            "cache.bin.lnk",
        ] {
            assert!(!cache_file(Path::new(entry), false));
        }
    }
}
