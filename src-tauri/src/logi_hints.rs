//! Read-only aliases for Logi Options+. Never list a vendor root or a log file.
use super::{envpath, local_directory, profile_hint_if, record_key, App, Item};
use std::path::{Path, PathBuf};
use winreg::{
    enums::{HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_WOW64_64KEY},
    RegKey,
};

const KEY: &str = r"Software\Logitech\LogiOptionsPlus";
const FOLDERS: [(&str, &str); 4] = [
    ("PROGRAMDATA", r"Logi\LogiOptionsPlus"),
    ("PROGRAMDATA", r"Logishrd\LogiOptionsPlus"),
    ("TEMP", "com.logi.optionsplus.agent.logs"),
    ("ProgramFiles", "LogiOptionsPlus"),
];

fn matches(app: &App) -> bool {
    let display = app.name.trim().eq_ignore_ascii_case("Logi Options+");
    if app.id.is_empty() {
        return app.kind.is_empty()
            && app.location.is_empty()
            && app.publisher.is_empty()
            && (display || app.name.trim().eq_ignore_ascii_case("LogiOptionsPlus"));
    }
    display
        && matches!(app.kind.as_str(), "EXE" | "MSI")
        && app.publisher.trim().eq_ignore_ascii_case("Logitech")
}

fn collect(
    out: &mut Vec<Item>,
    base: impl Fn(&str) -> PathBuf,
    directory: impl Fn(&Path) -> bool,
    values: impl FnOnce(&str) -> Option<u32>,
) {
    for (root, leaf) in FOLDERS {
        let parent = base(root);
        if parent.parent().is_some() {
            profile_hint_if(out, parent.join(leaf), &directory);
        }
    }
    if !crate::cancelled() {
        if let Some(count) = values(KEY) {
            record_key(out, "HKCU", KEY, count);
        }
    }
}

fn setup_name(name: &str) -> bool {
    let Some(id) = name
        .strip_prefix('{')
        .and_then(|n| n.strip_suffix("}_logioptionsplus_setup"))
    else {
        return false;
    };
    id.len() == 36
        && id.bytes().enumerate().all(|(i, c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}

// Directory entry attributes remain available when the installer denies
// FILE_LIST_DIRECTORY on the individual staging folder. Do not follow links.
pub(crate) fn setup_folders(parent: &Path) -> Vec<PathBuf> {
    use std::os::windows::fs::MetadataExt;
    if !local_directory(parent) {
        return vec![];
    }
    let Ok(items) = std::fs::read_dir(parent) else {
        return vec![];
    };
    items
        .flatten()
        .filter(|entry| {
            !crate::cancelled()
                && entry.file_name().to_str().is_some_and(setup_name)
                && entry
                    .metadata()
                    .is_ok_and(|m| m.is_dir() && m.file_attributes() & 0x400 == 0)
        })
        .take(24)
        .map(|entry| entry.path())
        .collect()
}

fn setup_hints(out: &mut Vec<Item>, parent: &Path) {
    for path in setup_folders(parent) {
        let start = out.len();
        profile_hint_if(out, path, |_| true);
        if let Some(row) = out.get_mut(start) {
            row.note = "Cache de l’installeur non vérifié · lecture seule".into();
        }
    }
}

pub(crate) fn extend(out: &mut Vec<Item>, app: &App) {
    if !matches(app) {
        return;
    }
    setup_hints(out, &envpath("PROGRAMDATA").join("Logishrd"));
    collect(out, envpath, local_directory, |key| {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(key, KEY_QUERY_VALUE | KEY_WOW64_64KEY)
            .ok()?
            .query_info()
            .ok()
            .map(|info| info.values)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_setup_cache_is_discovered_without_descending() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("qa")
            .join(crate::stamp());
        let exact = "{01234567-89ab-cdef-0123-456789abcdef}_logioptionsplus_setup";
        std::fs::create_dir_all(dir.join(exact)).unwrap();
        for other in [
            "LGHUB",
            "_logioptionsplus_setup",
            "{a}_logioptionsplus_setup",
            "{01234567-89ab-cdef-0123-456789abcdef}_logioptionsplus_setup.bak",
        ] {
            std::fs::create_dir(dir.join(other)).unwrap();
        }
        let mut rows = vec![];
        setup_hints(&mut rows, &dir);
        setup_hints(&mut rows, &dir);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, exact);
        assert!(!rows[0].movable && !rows[0].reviewed && !rows[0].system_bin);
    }

    fn root(name: &str) -> PathBuf {
        match name {
            "PROGRAMDATA" => r"C:\ProgramData",
            "TEMP" => r"C:\Fixture\Temp",
            "ProgramFiles" => r"C:\Program Files",
            _ => panic!("unexpected root {name}"),
        }
        .into()
    }

    #[test]
    fn accepts_the_exact_product_and_manual_name_only() {
        let mut app = App::default();
        for name in [
            "Logi Options+",
            "LogiOptionsPlus",
            " logi OPTIONS+ ",
            " logioptionsplus ",
        ] {
            app.name = name.into();
            assert!(matches(&app), "{name}");
        }
        for name in [
            "Logi",
            "Logitech",
            "Logi Options",
            "Logi Options Plus",
            "Logi Options+ Beta",
            r"Logi\Options+",
        ] {
            app.name = name.into();
            assert!(!matches(&app), "{name}");
        }
        app.name = "LOGI OPTIONS+".into();
        app.location = r"C:\Fixture\Selected".into();
        assert!(!matches(&app));
        app.id = "HKLM:fixture".into();
        app.publisher = "Logitech".into();
        app.kind = "EXE".into();
        assert!(matches(&app));
        app.kind = "Store".into();
        assert!(!matches(&app));
        app.kind = "MSI".into();
        app.publisher = "Logitech Tools".into();
        assert!(!matches(&app));
    }

    #[test]
    fn reports_only_five_fixed_paths_once_without_measuring_or_selecting() {
        let expected = [
            r"C:\ProgramData\Logi\LogiOptionsPlus",
            r"C:\ProgramData\Logishrd\LogiOptionsPlus",
            r"C:\Fixture\Temp\com.logi.optionsplus.agent.logs",
            r"C:\Program Files\LogiOptionsPlus",
            r"HKCU\Software\Logitech\LogiOptionsPlus",
        ];
        let mut rows = vec![];
        for _ in 0..2 {
            collect(
                &mut rows,
                root,
                |path| expected[..4].iter().any(|s| path == Path::new(s)),
                |key| {
                    assert_eq!(key, r"Software\Logitech\LogiOptionsPlus");
                    Some(3)
                },
            );
        }
        assert_eq!(
            rows.iter().map(|r| r.path.as_str()).collect::<Vec<_>>(),
            expected
        );
        assert!(rows
            .iter()
            .all(|r| !r.movable && r.bytes == 0 && r.note.contains("lecture seule")));
        assert_eq!(rows[4].category, "Registre");
        assert!(rows[..4].iter().all(|r| r.category == "Emplacement"));
    }

    #[test]
    fn skips_absences_invalid_roots_and_preexisting_aliases() {
        let mut rows = vec![];
        for bad in ["", r"C:\", r"\\server\share", r"C:\Temp\..\Other"] {
            collect(
                &mut rows,
                |_| bad.into(),
                |_| panic!("invalid path probed"),
                |_| None,
            );
        }
        assert!(rows.is_empty());
        collect(
            &mut rows,
            root,
            |p| p.starts_with(root("ProgramFiles")),
            |_| None,
        );
        assert_eq!(rows.len(), 1);
        rows[0].path = r"c:\program files\logioptionsplus\".into();
        rows[0].category = "Installation".into();
        let original = rows.clone();
        collect(
            &mut rows,
            root,
            |p| p.starts_with(root("ProgramFiles")),
            |_| None,
        );
        assert_eq!(rows, original);
    }
}
