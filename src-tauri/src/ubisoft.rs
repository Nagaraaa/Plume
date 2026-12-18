//! Reveal the standard save directory without enumerating accounts or opening
//! any Ubisoft executable. The registration only selects a Windows known root.
use crate::{
    inventory::{self, App},
    Res,
};
use std::{
    fs::File,
    io::ErrorKind,
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::Command,
};
use windows_sys::Win32::{
    Storage::FileSystem::*,
    UI::Shell::{IsUserAnAdmin, CSIDL_PROGRAM_FILES, CSIDL_PROGRAM_FILESX86},
};
use winreg::{
    enums::{KEY_QUERY_VALUE, REG_EXPAND_SZ, REG_SZ},
    RegKey,
};

const LAUNCHER: &str = r"Ubisoft\Ubisoft Game Launcher";
const UNAVAILABLE: &str = "Dossier de sauvegardes Ubisoft introuvable ou inaccessible.";

fn connect(app: &App) -> bool {
    matches!(app.kind.as_str(), "EXE" | "MSI")
        && ["Ubisoft Connect", "Ubisoft Connect PC"]
            .iter()
            .any(|name| app.name.eq_ignore_ascii_case(name))
        && ["Ubisoft", "Ubisoft Entertainment"]
            .iter()
            .any(|publisher| app.publisher.eq_ignore_ascii_case(publisher))
}

// The inventory may have discarded an invalid location or inferred one from
// the command. Only fall back to the command for a genuinely absent value.
fn declared_location(app: &App) -> Option<String> {
    let (tag, leaf) = app.id.split_once(':')?;
    if leaf.trim().is_empty() || leaf.contains(['\\', '/', '\0']) {
        return None;
    }
    let (root, view, _, _) = inventory::roots()
        .into_iter()
        .find(|(_, _, candidate, _)| tag == *candidate)?;
    let key = RegKey::predef(root)
        .open_subkey_with_flags(
            format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{leaf}"),
            KEY_QUERY_VALUE | view,
        )
        .ok()?;
    let raw = match key.get_raw_value("InstallLocation") {
        Ok(raw) => raw,
        Err(e) if e.kind() == ErrorKind::NotFound => return Some(String::new()),
        Err(_) => return None,
    };
    if !matches!(raw.vtype, REG_SZ | REG_EXPAND_SZ)
        || raw.bytes.len() > 4096
        || !raw.bytes.len().is_multiple_of(2)
    {
        return None;
    }
    let words: Vec<_> = raw
        .bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    String::from_utf16(words.strip_suffix(&[0])?).ok()
}

fn matches_location(location: &str, expected: &str) -> bool {
    let value = location
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .unwrap_or(location);
    value
        .strip_suffix('\\')
        .unwrap_or(value)
        .eq_ignore_ascii_case(expected)
}

fn matches_uninstaller(command: &str, expected: &str) -> bool {
    // A real Connect registration can mix separators at the very last slash.
    // This is a comparison only. Never pass this string to inventory::launch.
    let Some((file, suffix)) = command.strip_prefix('"').and_then(|s| s.split_once('"')) else {
        return false;
    };
    (suffix.is_empty() || suffix.eq_ignore_ascii_case(" /S"))
        && [r"\Uninstall.exe", "/Uninstall.exe"]
            .iter()
            .any(|end| file.eq_ignore_ascii_case(&format!("{expected}{end}")))
}

fn saves(app: &App, declared: &str, root: impl Fn(u32) -> Option<PathBuf>) -> Option<PathBuf> {
    if !connect(app) {
        return None;
    }
    for base in [CSIDL_PROGRAM_FILESX86, CSIDL_PROGRAM_FILES]
        .into_iter()
        .filter_map(root)
    {
        let folder = base.join(LAUNCHER);
        let expected = folder.to_str()?;
        if expected.contains([',', '%']) {
            continue;
        }
        let registered = if declared.is_empty() {
            matches_uninstaller(&app.uninstall, expected)
                && (app.location.is_empty() || matches_location(&app.location, expected))
        } else {
            matches_location(declared, expected) && matches_location(&app.location, expected)
        };
        if registered {
            return Some(folder.join("savegames"));
        }
    }
    None
}

fn ordinary_directory(attrs: u32) -> bool {
    const REJECT: u32 = FILE_ATTRIBUTE_REPARSE_POINT
        | FILE_ATTRIBUTE_DEVICE
        | FILE_ATTRIBUTE_OFFLINE
        | FILE_ATTRIBUTE_RECALL_ON_OPEN
        | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;
    attrs & FILE_ATTRIBUTE_DIRECTORY != 0 && attrs & REJECT == 0
}

fn pin_directories(path: &Path) -> Option<Vec<File>> {
    if !crate::fingerprint::valid_path(path) {
        return None;
    }
    // Open parent first, without delete sharing. Keep these handles until the
    // Explorer request has been submitted. No content inside savegames is read.
    let mut pins = Vec::new();
    for dir in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
        let handle = File::options()
            .access_mode(FILE_READ_ATTRIBUTES)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(
                FILE_FLAG_BACKUP_SEMANTICS
                    | FILE_FLAG_OPEN_REPARSE_POINT
                    | FILE_FLAG_OPEN_NO_RECALL,
            )
            .open(dir)
            .ok()?;
        if !ordinary_directory(handle.metadata().ok()?.file_attributes()) {
            return None;
        }
        pins.push(handle);
    }
    Some(pins)
}

#[tauri::command]
pub(crate) async fn show_ubisoft_saves(id: String) -> Res<()> {
    let _guard = crate::operation()?;
    let selected = crate::app(&id)?;
    // SAFETY: this read-only check takes no pointers. Never request elevation.
    if !connect(&selected) || unsafe { IsUserAnAdmin() } != 0 {
        return Err(UNAVAILABLE.into());
    }
    let fresh = crate::confirmed_candidate(&selected)?;
    let declared = declared_location(&fresh).ok_or(UNAVAILABLE)?;
    let path = saves(&fresh, &declared, crate::reviewed::known_folder).ok_or(UNAVAILABLE)?;
    let _pins = pin_directories(&path).ok_or(UNAVAILABLE)?;
    let system = crate::native::system();
    let explorer = system.parent().ok_or(UNAVAILABLE)?.join("explorer.exe");
    Command::new(explorer)
        .current_dir(system)
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|_| UNAVAILABLE.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(id: u32) -> Option<PathBuf> {
        match id {
            CSIDL_PROGRAM_FILESX86 => Some(r"D:\Apps (x86)".into()),
            CSIDL_PROGRAM_FILES => Some(r"D:\Apps".into()),
            _ => None,
        }
    }

    fn app() -> App {
        App {
            kind: "EXE".into(),
            name: "Ubisoft Connect".into(),
            publisher: "Ubisoft".into(),
            protected: true,
            uninstall: r#""D:\Apps (x86)\Ubisoft\Ubisoft Game Launcher/Uninstall.exe" /S"#.into(),
            ..App::default()
        }
    }

    #[test]
    fn protected_launcher_can_only_reveal_the_fixed_folder() {
        let mut a = app();
        let expected = PathBuf::from(r"D:\Apps (x86)\Ubisoft\Ubisoft Game Launcher\savegames");
        assert_eq!(saves(&a, "", root), Some(expected.clone()));
        a.uninstall = a.uninstall.replace("/Uninstall.exe", r"\Uninstall.exe");
        assert_eq!(saves(&a, "", root), Some(expected));
        a.name = "Ubisoft Connect PC".into();
        a.publisher = "Ubisoft Entertainment".into();
        a.location = r"d:\apps\ubisoft\Ubisoft Game Launcher\".into();
        a.uninstall.clear();
        assert_eq!(
            saves(&a, &a.location, root),
            Some(PathBuf::from(
                r"D:\Apps\Ubisoft\Ubisoft Game Launcher\savegames"
            ))
        );
        assert!(saves(&a, &a.location, |_| None).is_none());
    }

    #[test]
    fn pins_only_an_existing_save_folder_without_reading_or_launching_the_game() {
        let parent = crate::isolated::fixture_dir().join("target").join("qa");
        std::fs::create_dir_all(&parent).unwrap();
        let base = parent.join(format!("ubi-{}", crate::stamp()));
        std::fs::create_dir(&base).unwrap();
        let location = base.join(LAUNCHER);
        let a = App {
            location: location.display().to_string(),
            ..app()
        };
        let path = saves(&a, &a.location, |_| Some(base.clone())).unwrap();
        assert!(pin_directories(&path).is_none());
        std::fs::create_dir_all(&path).unwrap();
        let witness = path.join("save.dat");
        std::fs::write(&witness, b"fixture").unwrap();
        let guards = pin_directories(&path).unwrap();
        assert_eq!(guards.len(), path.ancestors().count());
        assert!(pin_directories(&witness).is_none());
        assert_eq!(std::fs::read(witness).unwrap(), b"fixture");
    }

    #[test]
    fn ambiguous_sources_do_not_fall_back_to_a_valid_command() {
        for a in [
            App {
                name: "Ubisoft Connect Game".into(),
                ..app()
            },
            App {
                publisher: "Ubisoft Tools".into(),
                ..app()
            },
            App {
                kind: "Store".into(),
                ..app()
            },
            App {
                location: r"D:\Games".into(),
                ..app()
            },
        ] {
            assert!(saves(&a, "", root).is_none());
        }
        for location in [
            r"D:\Games\Ubisoft\Ubisoft Game Launcher",
            r"D:\Apps\Ubisoft\.\Ubisoft Game Launcher",
            r"D:\Apps\Other\..\Ubisoft\Ubisoft Game Launcher",
            r"D:\Apps\Ubisoft\Ubisoft Game Launcher\savegames",
            r"\\server\Apps\Ubisoft\Ubisoft Game Launcher",
            r"D:\Apps\Ubisoft\Ubisoft Game Launcher:stream",
        ] {
            assert!(saves(&app(), location, root).is_none());
            assert!(saves(
                &App {
                    location: location.into(),
                    ..app()
                },
                location,
                root
            )
            .is_none());
        }
        for uninstall in [
            app().uninstall.replace("/Uninstall", "/Other"),
            app().uninstall.replace("/Uninstall", "//Uninstall"),
            app().uninstall.replace("/Uninstall", r"\..\Uninstall"),
            app().uninstall.replace("/S", "/S other"),
            app().uninstall.replace('"', ""),
        ] {
            assert!(saves(&App { uninstall, ..app() }, "", root).is_none());
        }
        assert!(ordinary_directory(FILE_ATTRIBUTE_DIRECTORY));
        assert!(!ordinary_directory(FILE_ATTRIBUTE_NORMAL));
        for flag in [
            FILE_ATTRIBUTE_REPARSE_POINT,
            FILE_ATTRIBUTE_DEVICE,
            FILE_ATTRIBUTE_OFFLINE,
            FILE_ATTRIBUTE_RECALL_ON_OPEN,
            FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
        ] {
            assert!(!ordinary_directory(FILE_ATTRIBUTE_DIRECTORY | flag));
        }
    }
}
