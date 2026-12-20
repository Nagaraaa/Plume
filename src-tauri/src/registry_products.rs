//! Strict, observed layouts for desktop registrations. A key name or a
//! matching publisher never establishes ownership. The product key is the
//! only rename target, even when its parent has the same name.
use super::{matches_text, options, App};
use crate::{cleanup, empty_install, fingerprint, inventory, machine_key, shortcuts};
use std::{
    io::ErrorKind,
    mem::size_of_val,
    path::{Path, PathBuf},
    ptr,
};
use windows_sys::Win32::{
    Foundation::ERROR_FILE_NOT_FOUND,
    System::Registry::{RegQueryValueExW, KEY_READ, REG_EXPAND_SZ, REG_OPTION_OPEN_LINK, REG_SZ},
};
use winreg::RegKey;

#[path = "registry_product_schema.rs"]
mod schema;
pub(super) use schema::validate;

const CATALOG: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
const WDS: &str = "HKLM:{30CA2173-D51B-4B78-B89C-7F384EBDB728}";
const HEIDI: &str = "HKLM:HeidiSQL_is1";
const KDIFF: &str = "HKLM32:KDiff3";
const DB: &str = "HKLM:{541AE182-7C1D-426C-8155-4867303B75A4}";
// SQLite and SQLCipher share this profile. Both executables must belong
// exclusively to this MSI, and both component registrations must disappear.
const DB_COMPONENTS: [(&str, &str); 2] = [
    (
        "db browser for sqlite.exe",
        "{A24553AE-FF4F-5EDF-A81B-9743BA66333D}",
    ),
    (
        "db browser for sqlcipher.exe",
        "{0A851EA5-C81A-5CA3-9F5A-495E545B8757}",
    ),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Product {
    WinDirStat,
    HeidiSql,
    KDiff3,
    DbBrowser,
}

use Product::*;

impl Product {
    pub(super) fn registered(id: &str) -> Option<Self> {
        match id {
            WDS => Some(WinDirStat),
            HEIDI => Some(HeidiSql),
            KDIFF => Some(KDiff3),
            DB => Some(DbBrowser),
            _ => None,
        }
    }

    pub(super) fn at(path: &str) -> Option<Self> {
        [WinDirStat, HeidiSql, KDiff3, DbBrowser]
            .into_iter()
            .find(|p| p.path() == path)
    }

    pub(super) fn path(self) -> &'static str {
        match self {
            WinDirStat => r"HKCU\Software\WinDirStat\WinDirStat",
            HeidiSql => r"HKCU\Software\HeidiSQL",
            KDiff3 => r"HKCU\Software\KDE e.V.\KDiff3",
            DbBrowser => r"HKCU\Software\sqlitebrowser\sqlitebrowser",
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            WinDirStat => "WinDirStat",
            HeidiSql => "HeidiSQL",
            KDiff3 => "KDiff3",
            DbBrowser => "sqlitebrowser",
        }
    }

    fn vendor(self) -> Option<&'static str> {
        match self {
            WinDirStat => Some("WinDirStat"),
            HeidiSql => None,
            KDiff3 => Some("KDE e.V."),
            DbBrowser => Some(self.name()),
        }
    }

    pub(super) fn parent(self, root: &RegKey, rights: u32) -> Option<RegKey> {
        let software = options::open(
            root,
            "Software",
            if self.vendor().is_none() { rights } else { 0 },
        )?;
        machine_key::ordinary_name(&software)?;
        let Some(vendor) = self.vendor() else {
            return Some(software);
        };
        let parent = options::open(&software, vendor, rights)?;
        machine_key::ordinary_name(&parent)?;
        Some(parent)
    }

    // Case-insensitive lookup is not enough to restore the original spelling.
    pub(super) fn verify_path(self, key: &RegKey, leaf: &str) -> Option<()> {
        let full = machine_key::ordinary_name(key)?;
        let (_, tail) = full.rsplit_once('\\')?;
        let vendor = self
            .vendor()
            .is_none_or(|name| full.rsplit('\\').nth(1) == Some(name));
        (tail == leaf && vendor).then_some(())
    }

    fn id(self) -> &'static str {
        match self {
            WinDirStat => WDS,
            HeidiSql => HEIDI,
            KDiff3 => KDIFF,
            DbBrowser => DB,
        }
    }

    fn folder(self) -> &'static str {
        if self == DbBrowser {
            "DB Browser for SQLite"
        } else {
            self.name()
        }
    }

    fn directory(self, x86: bool) -> Option<PathBuf> {
        let dir = empty_install::program_files(x86)?.join(self.folder());
        inventory::reference_path(dir.to_str()?)
    }

    fn files(self) -> &'static [&'static str] {
        match self {
            WinDirStat => &["windirstat.exe"],
            HeidiSql => &["heidisql.exe", "unins000.exe"],
            KDiff3 => &[r"bin\kdiff3.exe", "uninstall.exe", "kdiff3.ico"],
            DbBrowser => &[DB_COMPONENTS[0].0, DB_COMPONENTS[1].0],
        }
    }

    fn identity(self, app: &App, dir: &Path) -> bool {
        let id = self.id().split_once(':').unwrap().1;
        if app.protected
            || app.missing
            || !app.shared.is_empty()
            || !app.family.is_empty()
            || app.id != self.id()
            || inventory::reference_path(app.location.trim_end_matches('\\')).as_deref()
                != Some(dir)
            || app.key
                != if self == KDiff3 {
                    format!(
                        r"HKLM\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\{id}"
                    )
                } else {
                    format!(r"HKLM\{CATALOG}\{id}")
                }
        {
            return false;
        }
        let Some((exe, args)) = app.plan().ok() else {
            return false;
        };
        match self {
            WinDirStat => {
                app.kind == "MSI"
                    && app.scope == "PC"
                    && app.publisher == "WinDirStat Team"
                    && app.version == "2.9.3"
                    && app.name == "WinDirStat 2.9.3"
                    && app.icon.is_empty()
                    && app.uninstall == format!("MsiExec.exe /X{id}")
                    && args.eq_ignore_ascii_case(&format!("/x {id} /norestart"))
            }
            DbBrowser => {
                app.name == self.folder()
                    && app.scope == "PC"
                    && app.publisher == "DB Browser for SQLite Team"
                    && app.version == "3.13.1"
                    && app.uninstall == format!("MsiExec.exe /I{id}")
                    && crate::registry::value::msi_code(app) == Some(id)
            }
            HeidiSql | KDiff3 => {
                let expected = match self {
                    HeidiSql => {
                        !app.inferred_metadata
                            && app.scope == "PC"
                            && app.publisher == "Ansgar Becker"
                            && app.version == "12.23.0.7453"
                            && app.name == "HeidiSQL 12.23.0.7453"
                    }
                    // This installer supplies an .ico and no InstallLocation.
                    // Require both declared paths and the separate executable.
                    _ => {
                        app.scope == "PC · 32 bits"
                            && app.publisher == "KDE e.V."
                            && app.version == "1.12.6"
                            && app.name == "KDiff3"
                    }
                };
                let icon = if self == HeidiSql {
                    "heidisql.exe"
                } else {
                    "kdiff3.ico"
                };
                expected
                    && app.kind == "EXE"
                    && args.is_empty()
                    && inventory::reference_path(&app.icon) == Some(dir.join(icon))
                    && inventory::reference_path(&exe) == Some(dir.join(self.files()[1]))
            }
        }
    }

    fn entry(self, key: &RegKey, app: &App) -> bool {
        let fields = [
            ("DisplayName", &app.name),
            ("DisplayVersion", &app.version),
            ("Publisher", &app.publisher),
        ];
        fields
            .iter()
            .all(|(field, text)| matches_text(key, field, text))
            && if matches!(self, WinDirStat | DbBrowser) {
                // Windows Installer can use REG_EXPAND_SZ for a literal
                // MsiExec command. Never expand or normalize a variable.
                let id = self.id().strip_prefix("HKLM:").unwrap();
                let verb = if self == DbBrowser { "I" } else { "X" };
                let expected = format!("MsiExec.exe /{verb}{id}");
                app.uninstall == expected
                    && field(key, "UninstallString").as_deref() == Some(expected.as_str())
                    && key.get_value::<u32, _>("WindowsInstaller").ok() == Some(1)
                    && field(key, "DisplayIcon").is_some_and(|s| s.is_empty())
            } else {
                matches_text(key, "UninstallString", &app.uninstall)
                    && matches_text(key, "DisplayIcon", &app.icon)
            }
            && if self == KDiff3 {
                field(key, "InstallLocation").is_some_and(|s| s.is_empty())
            } else {
                matches_text(key, "InstallLocation", &app.location)
            }
    }

    fn related(self, text: &str) -> bool {
        let text = inventory::compact(text);
        text.contains(&self.name().to_ascii_lowercase())
            || (self == DbBrowser && (text.contains("dbbrowser") || text.contains("sqlcipher")))
    }

    // Include hidden registrations and both machine views as vetoes. A
    // duplicate ID, other edition or unreadable catalogue stops this policy.
    fn exclusive(self, before: Option<&App>) -> Option<()> {
        let mut matched = false;
        for (root, view, tag, _) in inventory::roots() {
            let list = match RegKey::predef(root).open_subkey_with_flags(CATALOG, KEY_READ | view) {
                Ok(k) => k,
                Err(e) if tag != "HKLM" && e.kind() == ErrorKind::NotFound => continue,
                Err(_) => return None,
            };
            let start = list.query_info().ok()?;
            if start.sub_keys > 4096 {
                return None;
            }
            let mut keys = list.enum_keys();
            for _ in 0..start.sub_keys {
                if crate::cancelled() {
                    return None;
                }
                let id = keys.next()?.ok()?;
                let entry = list
                    .open_subkey_with_options_flags(&id, REG_OPTION_OPEN_LINK, KEY_READ | view)
                    .ok()?;
                machine_key::ordinary_name(&entry)?;
                let stamp = options::modified(&entry.query_info().ok()?);
                if let Some(app) = before.filter(|_| format!("{tag}:{id}") == self.id()) {
                    if matched || !self.entry(&entry, app) {
                        return None;
                    }
                    matched = true;
                } else {
                    if id.eq_ignore_ascii_case(self.id().split_once(':')?.1) || self.related(&id) {
                        return None;
                    }
                    for attr in [
                        "DisplayName",
                        "Publisher",
                        "InstallLocation",
                        "DisplayIcon",
                        "UninstallString",
                        "QuietUninstallString",
                    ] {
                        let raw = field(&entry, attr)?;
                        if self.related(&raw)
                            || (raw.contains('%') && self.related(&crate::native::expand(&raw)))
                        {
                            return None;
                        }
                    }
                }
                if options::modified(&entry.query_info().ok()?) != stamp {
                    return None;
                }
            }
            let end = list.query_info().ok()?;
            if keys.next().is_some()
                || start.sub_keys != end.sub_keys
                || options::modified(&start) != options::modified(&end)
            {
                return None;
            }
        }
        (matched == before.is_some()).then_some(())
    }

    pub(super) fn capture(self, app: &App) -> Option<PathBuf> {
        let dir = self.directory(false)?;
        if !self.identity(app, &dir)
            || (self == DbBrowser
                && !DB_COMPONENTS.iter().all(|(file, component)| {
                    crate::registry::value::component_owned(app, component, &dir.join(file), false)
                }))
            || !shortcuts::executable_absent(&self.directory(true)?)
            || !shortcuts::exclusive_directory(app, &dir, &inventory::desktop())
            || self.files().iter().any(|name| {
                let path = dir.join(name);
                !fingerprint::valid_path(&path) || !cleanup::plain(&path) || !path.is_file()
            })
        {
            return None;
        }
        self.exclusive(Some(app))?;
        Some(dir.join(self.files()[0]))
    }

    pub(super) fn absent(self) -> bool {
        (self != DbBrowser
            || DB_COMPONENTS
                .iter()
                .all(|(_, id)| crate::registry::value::unclaimed(id)))
            && self.directory(false).is_some_and(|dir| {
                self.files()
                    .iter()
                    .all(|name| shortcuts::executable_absent(&dir.join(name)))
            })
            && self
                .directory(true)
                .is_some_and(|dir| shortcuts::executable_absent(&dir))
            && self.exclusive(None).is_some()
    }

    pub(super) fn removed(self, app: &App, exe: &Path, current: &[App]) -> bool {
        self.directory(false).is_some_and(|dir| {
            self.identity(app, &dir)
                && exe == dir.join(self.files()[0])
                && shortcuts::exclusive_directory(app, &dir, current)
        }) && self.absent()
    }
}

// Missing fields are allowed on unrelated entries. A truncated, ambiguous
// or inaccessible field cannot establish the absence of another installation.
fn field(key: &RegKey, name: &str) -> Option<String> {
    let name: Vec<_> = name.encode_utf16().chain([0]).collect();
    let mut buffer = [0u16; 2048];
    let mut size = size_of_val(&buffer) as u32;
    let mut kind = 0;
    // SAFETY: name is terminated, size holds the byte capacity of buffer.
    let status = unsafe {
        RegQueryValueExW(
            key.raw_handle(),
            name.as_ptr(),
            ptr::null(),
            &mut kind,
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Some(String::new());
    }
    if status != 0 || !matches!(kind, REG_SZ | REG_EXPAND_SZ) || !size.is_multiple_of(2) {
        return None;
    }
    let units = buffer.get(..size as usize / 2)?.strip_suffix(&[0])?;
    if units.contains(&0) {
        return None;
    }
    String::from_utf16(units).ok()
}

pub(super) fn reserved(path: &str) -> bool {
    let mut parts = path.split('\\');
    let (Some("HKCU"), Some("Software"), Some(first)) = (parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    let may_match =
        |left: &str, right: &str| cleanup::same_windows_name(left, right) != Some(false);
    [WinDirStat, HeidiSql, KDiff3, DbBrowser]
        .iter()
        .any(|p| may_match(first, p.name()))
        || (may_match(first, "KDE e.V.")
            && parts.next().is_none_or(|s| may_match(s, KDiff3.name())))
}
