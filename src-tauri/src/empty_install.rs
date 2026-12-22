//! A narrow candidate for explicit review. The caller must validate the removal
//! receipt, other registrations and the tree again before any shell action.
use crate::{fingerprint, inventory::App, scope};
use std::{
    fs::{self, File},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};
use windows_sys::Win32::{
    Foundation::{GetLastError, ERROR_HANDLE_EOF, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{
        FindClose, FindFirstStreamW, FindStreamInfoStandard, FILE_ATTRIBUTE_DEVICE,
        FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
        FILE_ATTRIBUTE_RECALL_ON_OPEN, FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_SYSTEM,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_NO_RECALL, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_SHARE_READ, FILE_SHARE_WRITE, WIN32_FIND_STREAM_DATA,
    },
    UI::Shell::{
        SHGetFolderPathW, CSIDL_PROGRAM_FILES, CSIDL_PROGRAM_FILESX86, SHGFP_TYPE_CURRENT,
    },
};
use winreg::{
    enums::{HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_WOW64_64KEY},
    RegKey,
};

const MAX_DIRS: usize = 512;
const MAX_DEPTH: usize = 16;
const UNSAFE: u32 = FILE_ATTRIBUTE_REPARSE_POINT
    | FILE_ATTRIBUTE_DEVICE
    | FILE_ATTRIBUTE_OFFLINE
    | FILE_ATTRIBUTE_RECALL_ON_OPEN
    | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;

pub(crate) fn program_files(x86: bool) -> Option<PathBuf> {
    let id = if x86 {
        CSIDL_PROGRAM_FILESX86
    } else {
        CSIDL_PROGRAM_FILES
    };
    let mut buffer = [0u16; 260];
    // SAFETY: a writable MAX_PATH buffer, no creation flags, current user.
    let status = unsafe {
        SHGetFolderPathW(
            std::ptr::null_mut(),
            id as i32,
            std::ptr::null_mut(),
            SHGFP_TYPE_CURRENT as u32,
            buffer.as_mut_ptr(),
        )
    };
    if status != 0 {
        return None;
    }
    let end = buffer.iter().position(|&c| c == 0)?;
    let shell = String::from_utf16(&buffer[..end]).ok()?;
    let value = if x86 {
        "ProgramFilesDir (x86)"
    } else {
        "ProgramFilesDir"
    };
    let machine: String = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion",
            KEY_QUERY_VALUE | KEY_WOW64_64KEY,
        )
        .ok()?
        .get_value(value)
        .ok()?;
    shell
        .eq_ignore_ascii_case(&machine)
        .then(|| PathBuf::from(shell))
}

pub(crate) fn distinctive(name: &str, publisher: &str) -> bool {
    if !scope::profile_product(name) || name.contains("  ") {
        return false;
    }
    let compact = crate::inventory::compact(name);
    crate::inventory::compact(vendor_name(&publisher.trim().to_ascii_lowercase())) != compact
        && !generic(&compact)
}

fn vendor_name(publisher: &str) -> &str {
    publisher
        .trim_end_matches('.')
        .rsplit_once(' ')
        .filter(|(_, suffix)| {
            matches!(
                *suffix,
                "inc" | "corporation" | "corp" | "llc" | "gmbh" | "ltd"
            )
        })
        .map_or(publisher.trim_end_matches('.'), |(name, _)| {
            name.trim_end_matches(',')
        })
}

fn generic(compact: &str) -> bool {
    ["windows", "microsoft", "common", "shared", "system"]
        .iter()
        .any(|prefix| compact.starts_with(prefix))
        || matches!(
            compact,
            "programfiles"
                | "modifiablewindowsapps"
                | "internetexplorer"
                | "powershell"
                | "referenceassemblies"
                | "msbuild"
                | "dotnet"
                | "defender"
                | "drivers"
                | "tools"
                | "plugins"
                | "components"
                | "application"
                | "applications"
                | "runtime"
                | "runtimes"
                | "resources"
                | "libraries"
                | "packages"
                | "updates"
                | "backup"
                | "backups"
                | "support"
                | "logitech"
                | "logishrd"
                | "autodesk"
        )
}

fn machine_product(app: &App) -> Option<()> {
    let (tag, id) = app.id.split_once(':')?;
    let base = match (tag, app.scope.as_str()) {
        ("HKLM", "PC") => r"HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall",
        ("HKLM32", "PC · 32 bits") => {
            r"HKLM\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"
        }
        _ => return None,
    };
    (!matches!(id.trim(), "" | "." | "..")
        && !id.contains(['\\', '/', ':'])
        && !id.chars().any(char::is_control)
        && app.key.eq_ignore_ascii_case(&format!(r"{base}\{id}"))
        && matches!(app.kind.as_str(), "EXE" | "MSI")
        && !app.protected
        && !app.missing
        && !app.inferred_metadata
        && app.family.is_empty()
        && app.shared.is_empty())
    .then_some(())
}

fn location(app: &App) -> Option<&Path> {
    let raw = app.location.strip_suffix('\\').unwrap_or(&app.location);
    crate::inventory::reference_path(raw)?;
    Some(Path::new(raw))
}

// Direct child of the real Program Files folder, never a lookalike.
fn direct(path: &Path, root: impl FnOnce(bool) -> Option<PathBuf>) -> Option<()> {
    let parent = path.parent()?;
    let x86 = match parent.file_name()?.to_str()?.to_ascii_lowercase().as_str() {
        "program files" => false,
        "program files (x86)" => true,
        _ => return None,
    };
    (parent.components().count() == 3
        && scope::retained_folder(path).is_none()
        && parent
            .as_os_str()
            .eq_ignore_ascii_case(root(x86)?.as_os_str()))
    .then_some(())
}

fn declared(app: &App, root: impl FnOnce(bool) -> Option<PathBuf>) -> Option<PathBuf> {
    machine_product(app)?;
    let path = location(app)?;
    if !distinctive(&app.name, &app.publisher)
        || !path.file_name()?.to_str()?.eq_ignore_ascii_case(&app.name)
    {
        return None;
    }
    direct(path, root)?;
    Some(path.to_owned())
}

// "Program Files\Vendor\Product" can leave its vendor folder behind. The name
// must be the declared publisher. The caller also requires it to be empty.
fn vendor(app: &App, root: impl FnOnce(bool) -> Option<PathBuf>) -> Option<PathBuf> {
    machine_product(app)?;
    let path = location(app)?.parent()?;
    let name = path.file_name()?.to_str()?;
    let compact = crate::inventory::compact(name);
    if !scope::profile_product(name)
        || name.contains("  ")
        || generic(&compact)
        || crate::inventory::compact(vendor_name(&app.publisher.trim().to_ascii_lowercase()))
            != compact
    {
        return None;
    }
    direct(path, root)?;
    Some(path.to_owned())
}

// Keep parents open without delete sharing before looking up any descendants.
fn pin(path: &Path, ancestor: bool) -> Option<(File, u64)> {
    let file = File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL,
        )
        .open(path)
        .ok()?;
    let meta = file.metadata().ok()?;
    let blocked = if ancestor {
        UNSAFE
    } else {
        UNSAFE | FILE_ATTRIBUTE_SYSTEM
    };
    (meta.is_dir() && meta.file_attributes() & blocked == 0)
        .then_some((file, meta.last_write_time()))
}

// Directory streams are not listed by read_dir. Refuse even a zero-length stream
// or an unsupported query, and never read stream contents.
pub(crate) fn no_streams(path: &Path) -> bool {
    let wide = fingerprint::stream_path(path);
    let mut entry = WIN32_FIND_STREAM_DATA::default();
    // SAFETY: the terminated name and output buffer live through the call.
    // Each successful search is closed even when its first entry disqualifies it.
    unsafe {
        let handle = FindFirstStreamW(
            wide.as_ptr(),
            FindStreamInfoStandard,
            std::ptr::from_mut(&mut entry).cast(),
            0,
        );
        if handle == INVALID_HANDLE_VALUE {
            return GetLastError() == ERROR_HANDLE_EOF;
        }
        FindClose(handle);
        false
    }
}

fn dirs_only(
    root: &Path,
    mut list: impl FnMut(&Path) -> Option<Vec<(PathBuf, u32)>>,
) -> Option<()> {
    let mut pending = vec![(root.to_owned(), 0)];
    let mut remaining = MAX_DIRS - 1;
    while let Some((folder, depth)) = pending.pop() {
        if crate::cancelled() || !fingerprint::valid_path(&folder) {
            return None;
        }
        for (path, attrs) in list(&folder)? {
            if depth >= MAX_DEPTH
                || attrs & (UNSAFE | FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_SYSTEM)
                    != FILE_ATTRIBUTE_DIRECTORY
                || path.parent()? != folder
            {
                return None;
            }
            remaining = remaining.checked_sub(1)?;
            pending.push((path, depth + 1));
        }
    }
    Some(())
}

pub(crate) fn candidate(app: &App) -> Option<PathBuf> {
    unused(declared(app, program_files)?, MAX_DIRS)
}

pub(crate) fn vendor_candidate(app: &App) -> Option<PathBuf> {
    unused(vendor(app, program_files)?, 0)
}

fn unused(path: PathBuf, children: usize) -> Option<PathBuf> {
    if !fingerprint::valid_path(&path) {
        return None;
    }
    let mut guards = Vec::new();
    for ancestor in path
        .ancestors()
        .skip(1)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        guards.push(pin(ancestor, true)?);
    }
    dirs_only(&path, |folder| {
        guards.push(pin(folder, false)?);
        if !no_streams(folder) {
            return None;
        }
        let list = fs::read_dir(folder)
            .ok()?
            .take(MAX_DIRS)
            .map(|child| {
                let child = child.ok()?;
                Some((child.path(), child.metadata().ok()?.file_attributes()))
            })
            .collect::<Option<Vec<_>>>()?;
        (list.len() <= children).then_some(list)
    })?;
    for (guard, stamp) in guards.into_iter().rev() {
        let meta = guard.metadata().ok()?;
        if meta.file_attributes() & UNSAFE != 0 || meta.last_write_time() != stamp {
            return None;
        }
    }
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> App {
        App {
            id: "HKLM:fixture".into(),
            key: r"HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\fixture".into(),
            name: "Boreal Notes".into(),
            publisher: "Boreal Labs".into(),
            scope: "PC".into(),
            kind: "EXE".into(),
            location: r"C:\Program Files\Boreal Notes".into(),
            ..App::default()
        }
    }

    fn root(x86: bool) -> Option<PathBuf> {
        Some(
            if x86 {
                r"C:\Program Files (x86)"
            } else {
                r"C:\Program Files"
            }
            .into(),
        )
    }

    #[test]
    fn only_a_declared_machine_product_in_a_known_root() {
        let mut app = example();
        app.location.push('\\');
        assert_eq!(
            declared(&app, root),
            Some(PathBuf::from(example().location))
        );
        app.id = "HKLM32:fixture".into();
        app.key =
            r"HKLM\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\fixture".into();
        app.kind = "MSI".into();
        app.scope = "PC · 32 bits".into();
        app.location = r"C:\Program Files (x86)\BOREAL NOTES".into();
        assert!(declared(&app, root).is_some());
        for invalid in [
            App {
                id: "HKCU:fixture".into(),
                ..example()
            },
            App {
                key: "HKLM\\Other".into(),
                ..example()
            },
            App {
                kind: "Store".into(),
                ..example()
            },
            App {
                scope: "Session".into(),
                ..example()
            },
            App {
                inferred_metadata: true,
                ..example()
            },
            App {
                shared: "Boreal Editor".into(),
                ..example()
            },
            App {
                protected: true,
                ..example()
            },
            App {
                missing: true,
                ..example()
            },
            App {
                name: "Boreal".into(),
                ..example()
            },
            App {
                publisher: "Boreal Notes".into(),
                ..example()
            },
            App {
                publisher: "Boreal Notes, Inc.".into(),
                ..example()
            },
        ] {
            assert!(declared(&invalid, root).is_none());
        }
    }

    #[test]
    fn only_an_empty_folder_named_after_the_publisher() {
        let vlc = || App {
            name: "VLC media player".into(),
            publisher: "VideoLAN".into(),
            location: r"C:\Program Files\VideoLAN\VLC".into(),
            ..example()
        };
        let folder = Some(PathBuf::from(r"C:\Program Files\VideoLAN"));
        assert_eq!(vendor(&vlc(), root), folder);
        let mut app = vlc();
        app.publisher = "VideoLAN, Inc.".into();
        assert_eq!(vendor(&app, root), folder);
        for (publisher, location) in [
            ("Other", r"C:\Program Files\VideoLAN\VLC"),
            ("", r"C:\Program Files\VideoLAN\VLC"),
            ("VideoLAN", r"C:\Program Files\VideoLAN"),
            ("VideoLAN", r"C:\Program Files\VideoLAN\VLC\bin"),
            ("VideoLAN", r"D:\Program Files\VideoLAN\VLC"),
            ("VideoLAN", r"C:\Program Files\VideoLAN Beta\VLC"),
            ("Common Files", r"C:\Program Files\Common Files\VLC"),
            ("Microsoft", r"C:\Program Files\Microsoft\VLC"),
            ("Autodesk", r"C:\Program Files\Autodesk\VLC"),
            ("McAfee", r"C:\Program Files\McAfee\VLC"),
        ] {
            app.publisher = publisher.into();
            app.location = location.into();
            assert!(vendor(&app, root).is_none(), "{publisher} {location}");
        }
        for invalid in [
            App {
                id: "HKCU:fixture".into(),
                ..vlc()
            },
            App {
                shared: "Another".into(),
                ..vlc()
            },
            App {
                inferred_metadata: true,
                ..vlc()
            },
        ] {
            assert!(vendor(&invalid, root).is_none());
        }
    }

    #[test]
    fn a_vendor_folder_with_any_child_is_kept() {
        let dir = std::env::current_dir()
            .unwrap()
            .join("target")
            .join("qa")
            .join(format!("vendor-{}", crate::stamp()));
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(unused(dir.clone(), 0), Some(dir.clone()));
        let child = dir.join("Another product");
        fs::create_dir(&child).unwrap();
        assert!(unused(dir.clone(), 0).is_none());
        assert!(unused(dir.clone(), MAX_DIRS).is_some());
        fs::remove_dir(&child).unwrap();
        fs::write(dir.join("user.txt"), b"user").unwrap();
        assert!(unused(dir.clone(), 0).is_none());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rejects_shared_roots_and_ambiguous_names() {
        let mut app = example();
        for path in [
            r"C:\Program Files",
            r"C:\Program Files\Common Files\Boreal Notes",
            r"C:\Windows\Boreal Notes",
            r"D:\Program Files\Boreal Notes",
            r"\\server\Program Files\Boreal Notes",
            r"C:\Program Files\.\Boreal Notes",
            r"C:\Program Files\Boreal Notes.",
            r"C:\Program Files\Boreal Notes:stream",
            r"C:\Program Files\BorealNotes",
            r"C:\Program Files\Boreal Notes Beta",
        ] {
            app.location = path.into();
            assert!(declared(&app, root).is_none(), "{path}");
        }
        for name in [
            "Common Files",
            "WindowsApps",
            "Windows Defender",
            "Microsoft Update",
            "ModifiableWindowsApps",
            "Internet Explorer",
            "Tools",
            "Shared",
            "McAfee",
            "Autodesk Shared",
            "Logitech",
            "System32",
        ] {
            app.name = name.into();
            app.location = format!(r"C:\Program Files\{name}");
            assert!(declared(&app, root).is_none(), "{name}");
        }
    }

    #[test]
    fn every_descendant_must_be_an_ordinary_directory() {
        let folder = PathBuf::from(example().location);
        let dir = FILE_ATTRIBUTE_DIRECTORY;
        assert!(dirs_only(&folder, |_| Some(vec![])).is_some());
        assert!(dirs_only(&folder, |p| Some(if p == folder {
            vec![(p.join("Cache"), dir), (p.join("Data"), dir)]
        } else {
            vec![]
        }))
        .is_some());
        for attrs in [
            0,
            dir | FILE_ATTRIBUTE_REPARSE_POINT,
            dir | FILE_ATTRIBUTE_OFFLINE,
            dir | FILE_ATTRIBUTE_SYSTEM,
            dir | FILE_ATTRIBUTE_RECALL_ON_OPEN,
        ] {
            assert!(dirs_only(&folder, |p| {
                if p == folder {
                    Some(vec![(p.join("Cache"), dir)])
                } else {
                    assert_eq!(p, folder.join("Cache"));
                    Some(vec![(p.join("child"), attrs)])
                }
            })
            .is_none());
        }
        assert!(dirs_only(&folder, |_| None).is_none());
        assert!(dirs_only(&folder, |p| Some(vec![(p.join("Cache"), dir)])).is_none());
        assert!(dirs_only(&folder, |p| Some(
            (0..MAX_DIRS)
                .map(|i| (p.join(i.to_string()), dir))
                .collect()
        ))
        .is_none());
    }
}
