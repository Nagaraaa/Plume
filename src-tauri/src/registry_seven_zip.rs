//! The official x64 EXE records its installation path in both hives. On
//! uninstall it removes only those path values, leaving the user's FM settings.
//! Other layouts, machine-wide keys, portable and parallel installs stay out.
use super::{matches_text, options, App};
use crate::{cleanup, empty_install, fingerprint, inventory, shortcuts};
use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
    ptr,
};
use windows_sys::Win32::System::Registry::{
    RegEnumValueW, KEY_READ, KEY_WOW64_32KEY, REG_BINARY, REG_DWORD, REG_OPTION_OPEN_LINK, REG_SZ,
};
use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};

pub(super) const NAME: &str = "7-Zip";
pub(super) const ID: &str = "HKLM:7-Zip";
pub(super) const PATH: &str = r"HKCU\Software\7-Zip";
const CATALOGUE: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
const PUBLISHER: &str = "Igor Pavlov";

fn folder(x86: bool) -> Option<PathBuf> {
    let dir = empty_install::program_files(x86)?.join(NAME);
    inventory::reference_path(dir.to_str()?)
}

fn identity(app: &App, dir: &Path) -> bool {
    let version = app.version.as_bytes();
    app.id == ID
        && app.key == format!(r"HKLM\{CATALOGUE}\{NAME}")
        && app.scope == "PC"
        && app.kind == "EXE"
        && !app.inferred_metadata
        && !app.protected
        && !app.missing
        && app.shared.is_empty()
        && app.family.is_empty()
        && app.publisher == PUBLISHER
        && version.len() == 5
        && version[2] == b'.'
        && version[..2]
            .iter()
            .chain(&version[3..])
            .all(u8::is_ascii_digit)
        && app.name == format!("{NAME} {} (x64)", app.version)
        && app
            .location
            .strip_suffix('\\')
            .and_then(inventory::reference_path)
            .as_deref()
            == Some(dir)
        && inventory::ReferenceTarget::icon_executable(&app.icon) == Some(dir.join("7zfm.exe"))
        && app.plan().is_ok_and(|(file, args)| {
            args.is_empty() && inventory::reference_path(&file) == Some(dir.join("uninstall.exe"))
        })
}

pub(super) fn matches(app: &App, exe: &Path) -> bool {
    folder(false).is_some_and(|dir| identity(app, &dir) && exe == dir.join("7zfm.exe"))
}

fn related(text: &str) -> bool {
    let text = inventory::compact(text);
    text.contains("7zip") || text.contains("7zfm.exe") || text == "igorpavlov"
}

// Include hidden entries, which the normal inventory skips. Similar names
// only veto a move. An incomplete catalogue is not evidence of exclusivity.
fn exclusive(before: Option<&App>) -> Option<()> {
    let mut matched = false;
    for (root, view, tag, _) in inventory::roots() {
        let list = match RegKey::predef(root).open_subkey_with_flags(CATALOGUE, KEY_READ | view) {
            Ok(key) => key,
            Err(e) if e.kind() == ErrorKind::NotFound && tag != "HKLM" => continue,
            Err(_) => return None,
        };
        let start = list.query_info().ok()?;
        let mut count = 0;
        for id in list.enum_keys() {
            let id = id.ok()?;
            count += 1;
            let entry = list
                .open_subkey_with_options_flags(&id, REG_OPTION_OPEN_LINK, KEY_READ | view)
                .ok()?;
            if let Some(app) = before.filter(|_| tag == "HKLM" && id == NAME) {
                if matched
                    || ![
                        ("Publisher", &app.publisher),
                        ("DisplayName", &app.name),
                        ("DisplayVersion", &app.version),
                        ("InstallLocation", &app.location),
                        ("DisplayIcon", &app.icon),
                        ("UninstallString", &app.uninstall),
                    ]
                    .iter()
                    .all(|(key, value)| matches_text(&entry, key, value))
                {
                    return None;
                }
                matched = true;
                continue;
            }
            if related(&id) {
                return None;
            }
            for name in [
                "DisplayName",
                "Publisher",
                "InstallLocation",
                "DisplayIcon",
                "UninstallString",
            ] {
                match entry.get_value::<String, _>(name) {
                    Ok(value) if !related(&value) => (),
                    Err(e) if e.kind() == ErrorKind::NotFound => (),
                    _ => return None,
                }
            }
        }
        let end = list.query_info().ok()?;
        if count != start.sub_keys
            || count != end.sub_keys
            || options::modified(&start) != options::modified(&end)
        {
            return None;
        }
    }
    (matched == before.is_some()).then_some(())
}

fn paths(key: &RegKey, before: Option<&App>) -> bool {
    key.query_info().is_ok_and(|info| match before {
        Some(app) => {
            info.values == 2
                && matches_text(key, "Path", &app.location)
                && matches_text(key, "Path64", &app.location)
        }
        None => info.values == 0,
    })
}

// HKLM is corroboration only. No write handle is requested in either view.
fn installation(before: Option<&App>) -> Option<()> {
    let machine = RegKey::predef(HKEY_LOCAL_MACHINE);
    let software = options::open(&machine, "Software", 0)?;
    let product = options::open(&software, NAME, 0)?;
    if !paths(&product, before)
        || product.query_info().ok()?.sub_keys != 0
        || !matches!(machine.open_subkey_with_options_flags(r"Software\7-Zip", REG_OPTION_OPEN_LINK, KEY_READ | KEY_WOW64_32KEY), Err(e) if e.kind() == ErrorKind::NotFound)
        || !shortcuts::executable_absent(&folder(true)?)
    {
        return None;
    }
    exclusive(before)
}

pub(super) fn capture(app: &App) -> Option<PathBuf> {
    let dir = folder(false)?;
    let exe = dir.join("7zfm.exe");
    if !identity(app, &dir)
        || [&exe, &dir.join("uninstall.exe"), &dir.join("7z.dll")]
            .iter()
            .any(|file| !fingerprint::valid_path(file) || !cleanup::plain(file) || !file.is_file())
    {
        return None;
    }
    installation(Some(app))?;
    Some(exe)
}

pub(super) fn absent() -> bool {
    folder(false).is_some_and(|dir| shortcuts::executable_absent(&dir))
        && installation(None).is_some()
}

fn known_value(columns: bool, name: &str, kind: u32) -> bool {
    if columns {
        return kind == REG_BINARY
            && name.strip_prefix("7-Zip.").is_some_and(|ext| {
                !ext.is_empty() && ext.bytes().all(|c| c.is_ascii_alphanumeric())
            });
    }
    matches!(
        (name, kind),
        (
            "FolderShortcuts" | "FolderHistory" | "Position" | "Panels",
            REG_BINARY
        ) | ("PanelPath0" | "PanelPath1", REG_SZ)
            | ("FlatViewArc0" | "FlatViewArc1" | "ListMode", REG_DWORD)
    )
}

fn check_values(key: &RegKey, columns: bool) -> Option<()> {
    let n = key.query_info().ok()?.values;
    if !(1..=64).contains(&n) {
        return None;
    }
    for index in 0..n {
        let mut name = [0u16; 64];
        let mut count = name.len() as u32;
        let mut kind = 0;
        // SAFETY: only names and types are requested. The bounded tree
        // reader checks and hashes the actual raw bytes independently.
        let status = unsafe {
            RegEnumValueW(
                key.raw_handle(),
                index,
                name.as_mut_ptr(),
                &mut count,
                ptr::null(),
                &mut kind,
                ptr::null_mut(),
                ptr::null_mut(),
            )
        };
        if status != 0
            || !known_value(
                columns,
                &String::from_utf16(name.get(..count as usize)?).ok()?,
                kind,
            )
        {
            return None;
        }
    }
    Some(())
}

pub(super) fn settings(root: &RegKey, before: Option<&App>) -> Option<RegKey> {
    if !paths(root, before)
        || root.query_info().ok()?.sub_keys != 1
        || root.enum_keys().next()?.ok()? != "FM"
    {
        return None;
    }
    let fm = options::open(root, "FM", 0)?;
    check_values(&fm, false)?;
    match fm.query_info().ok()?.sub_keys {
        0 => (),
        1 if fm.enum_keys().next()?.ok()? == "Columns" => {
            let columns = options::open(&fm, "Columns", 0)?;
            if columns.query_info().ok()?.sub_keys != 0 {
                return None;
            }
            check_values(&columns, true)?;
        }
        _ => return None,
    }
    Some(fm)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn desktop_app() -> App {
        App {
            id: ID.into(),
            key: format!(r"HKLM\{CATALOGUE}\{NAME}"),
            scope: "PC".into(),
            kind: "EXE".into(),
            name: "7-Zip 26.06 (x64)".into(),
            version: "26.06".into(),
            publisher: PUBLISHER.into(),
            location: r"C:\Program Files\7-Zip\".into(),
            icon: r"C:\Program Files\7-Zip\7zFM.exe".into(),
            uninstall: r#""C:\Program Files\7-Zip\Uninstall.exe""#.into(),
            ..Default::default()
        }
    }

    #[test]
    fn exact_x64_installation_required() {
        let dir = Path::new(r"c:\program files\7-zip");
        assert!(identity(&desktop_app(), dir));
        for bad in [
            App {
                id: "HKCU:7-Zip".into(),
                ..desktop_app()
            },
            App {
                key: r"HKLM\Software\7-Zip".into(),
                ..desktop_app()
            },
            App {
                kind: "MSI".into(),
                ..desktop_app()
            },
            App {
                name: "7-Zip 26.06 Beta (x64)".into(),
                ..desktop_app()
            },
            App {
                publisher: "Someone Else".into(),
                ..desktop_app()
            },
            App {
                version: "27.01".into(),
                ..desktop_app()
            },
            App {
                location: r"C:\Program Files\7-Zip Beta\".into(),
                ..desktop_app()
            },
            App {
                icon: r"C:\Program Files\7-Zip Beta\7zFM.exe".into(),
                ..desktop_app()
            },
            App {
                uninstall: r"C:\Program Files\7-Zip\Other.exe".into(),
                ..desktop_app()
            },
            App {
                inferred_metadata: true,
                ..desktop_app()
            },
            App {
                shared: "7-Zip Beta".into(),
                ..desktop_app()
            },
        ] {
            assert!(!identity(&bad, dir), "{bad:?}");
        }
    }

    #[test]
    fn a_possible_second_owner_is_a_veto_only() {
        for hint in [
            "7-Zip (x86)",
            "7 ZIP Portable",
            "7zip_beta",
            "Igor Pavlov",
            r"D:\Tools\7zFM.exe",
        ] {
            assert!(related(hint));
        }
        assert!(!related("Opale Atlas"));
    }

    #[test]
    fn unknown_names_types_and_shared_settings_stay_locked() {
        assert!(known_value(false, "FolderHistory", REG_BINARY));
        assert!(known_value(false, "PanelPath0", REG_SZ));
        assert!(known_value(false, "ListMode", REG_DWORD));
        assert!(known_value(true, "7-Zip.zip", REG_BINARY));
        assert!(known_value(true, "7-Zip.7z", REG_BINARY));
        for name in ["", "Shared", "Common", "Settings", "7-Zip.", r"7-Zip.a\b"] {
            assert!(!known_value(false, name, REG_BINARY));
            assert!(!known_value(true, name, REG_BINARY));
        }
        assert!(!known_value(false, "FolderHistory", REG_SZ));
        assert!(!known_value(true, "PanelPath0", REG_SZ));
        assert!(!known_value(true, "7-Zip.zip", REG_DWORD));
    }
}
