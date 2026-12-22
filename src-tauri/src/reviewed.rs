//! Separate opt-in scope. Only called for a completed removal in this session.
//! The webview supplies opaque row identifiers, never paths or elevation arguments.
use crate::{
    cleanup::{self, Item},
    empty_install, fingerprint,
    inventory::App,
    native, registry, trace, Res,
};
use std::{
    fs,
    path::{Path, PathBuf},
};

const COPIES: [&str; 3] = [
    "logioptionsplus_updater.exe",
    "logi_crashpad_handler.exe",
    "Qt5Core.dll",
];
const CHANGED: &str = "Le contenu a changé. Relancez l’analyse.";

pub(crate) fn companion_hashes(dir: &Path) -> Option<[String; 3]> {
    let mut hashes = [String::new(), String::new(), String::new()];
    for (name, hash) in COPIES.iter().zip(&mut hashes) {
        let path = dir.join(name);
        let meta = fs::symlink_metadata(&path).ok()?;
        if !meta.is_file() {
            return None;
        }
        *hash = trace::hash_file(&path, meta.len())?;
    }
    Some(hashes)
}

fn shadow_name(name: &str) -> bool {
    name.len() == 24
        && name
            .split('-')
            .all(|part| part.len() == 4 && part.bytes().all(|c| c.is_ascii_hexdigit()))
}
fn shadow(path: &Path, hashes: &[String; 3]) -> bool {
    if !cleanup::plain(path)
        || !path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(shadow_name)
    {
        return false;
    }
    let Ok(entries) = fs::read_dir(path) else {
        return false;
    };
    let names = entries
        .take(4)
        .map(|e| e.ok()?.file_name().into_string().ok())
        .collect::<Option<Vec<_>>>();
    names.is_some_and(|names| {
        names.len() == 3 && COPIES.iter().all(|n| names.iter().any(|a| a == n))
    }) && companion_hashes(path).as_ref() == Some(hashes)
}

pub(crate) fn known_folder(id: u32) -> Option<PathBuf> {
    use windows_sys::Win32::UI::Shell::{SHGetFolderPathW, SHGFP_TYPE_CURRENT};
    let mut buf = [0u16; 260];
    // SAFETY: this retrieves an existing local folder without CSIDL_FLAG_CREATE.
    let status = unsafe {
        SHGetFolderPathW(
            std::ptr::null_mut(),
            id as i32,
            std::ptr::null_mut(),
            SHGFP_TYPE_CURRENT as u32,
            buf.as_mut_ptr(),
        )
    };
    if status != 0 {
        return None;
    }
    Some(
        String::from_utf16(&buf[..buf.iter().position(|c| *c == 0)?])
            .ok()?
            .into(),
    )
}

fn log_name(name: &str, section: &str) -> bool {
    let Some(stem) = name.strip_suffix(".log") else {
        return false;
    };
    let mut bits = stem.split('-');
    let (Some(date), Some(app), Some(pid), None) =
        (bits.next(), bits.next(), bits.next(), bits.next())
    else {
        return false;
    };
    date.len() == 15
        && date.bytes().enumerate().all(|(i, c)| {
            if i == 8 {
                c == b'T'
            } else {
                c.is_ascii_digit()
            }
        })
        && (1..=10).contains(&pid.len())
        && pid.bytes().all(|c| c.is_ascii_digit())
        && matches!(
            (section, app),
            (
                "com.logi.optionsplus.installer.logs",
                "logioptionsplus_installer" | "logioptionsplus_setup"
            ) | (
                "com.logi.optionsplus.updater.logs",
                "logioptionsplus_updater"
            ) | ("com.logi.optionsplus.agent.logs", "logioptionsplus_agent")
        )
}

// Never act on the publisher folder. Only empty integration directories and
// recognized log files are allowed under the product's fixed locations.
fn layout(path: &Path, kind: &str) -> bool {
    if !cleanup::plain(path) || !path.is_dir() {
        return false;
    }
    let mut stack = vec![path.to_owned()];
    let mut count = 0;
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            return false;
        };
        for entry in entries {
            count += 1;
            if count > 1024 || crate::cancelled() {
                return false;
            }
            let Ok(entry) = entry else { return false };
            let p = entry.path();
            let Ok(meta) = fs::symlink_metadata(&p) else {
                return false;
            };
            if !cleanup::plain(&p) || !fingerprint::valid_path(&p) {
                return false;
            }
            let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
                return false;
            };
            let Ok(rel) = dir.strip_prefix(path) else {
                return false;
            };
            let Some(section) = rel.to_str() else {
                return false;
            };
            if meta.is_dir() {
                let allowed = match (kind, section) {
                    ("install", "") => name == "integrations",
                    ("install", "integrations") => {
                        name.starts_with("plugin_")
                            && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                    }
                    ("logs", "") => name == "Logs",
                    ("logs", "Logs") => matches!(
                        name,
                        "com.logi.optionsplus.installer.logs"
                            | "com.logi.optionsplus.updater.logs"
                            | "com.logi.optionsplus.agent.logs"
                    ),
                    _ => false,
                };
                if !allowed {
                    return false;
                }
                stack.push(p);
            } else if !meta.is_file()
                || !match kind {
                    "logs" => section
                        .strip_prefix("Logs\\")
                        .is_some_and(|s| log_name(name, s)),
                    "agent" => log_name(name, "com.logi.optionsplus.agent.logs"),
                    _ => false,
                }
            {
                return false;
            }
        }
    }
    true
}

// Raw resources from the Authenticode-verified Logitech 3.0.1033036
// installer (SHA-256 76ceef2c2e1d6f5a7fac12f9b578065b59c766c12f6340acc32c1129f2685fc9).
// One image occurs twice. Compare the multiset, never just presence of an EXE.
fn setup_payload(path: &Path) -> bool {
    let mut names = vec![
        "PageInstalled.gif",
        "PageInstalled_Dark.gif",
        "PageUnsupportedOs.gif",
        "PageUnsupportedOs_Dark.gif",
        "PageLegacyOptions.gif",
        "PageLegacyOptions_Dark.gif",
        "logi_crashpad_handler.exe",
        "vc_redist.x64.exe",
        "logi_installer_shared_optionsplus.dll",
    ];
    let mut hashes = vec![
        "8f9fb1b3cfe6e5092cf1225ecd6659dab7ce50b8bf935cb79bfede1f3c895240",
        "fb0026f688312f03c9cb5e6a63836e38e1b555abb89357dca3ce6f4630969e13",
        "e824fe62de1b10b2a2ec5ffd8a8f2cf244f1d59319e7ea8aec989c71ead8eb8a",
        "90c7ad388f62468263abab6dcea31a72542fe88dbd7da1cf5f3e6a206cc76b84",
        "48ea9399f9a2edc71b4f137d7c13052d249f7a4c625e780a8ee2271bfc74aa1b",
        "4257ec685c837d7a2b9b1215a4bf42cdcb16fd8e46193e5ec7f268f3abfb60a2",
        "67f08d505222e99ec36c3d648f0733eb9e59b28823136b62f10599fa5d4b011a",
        "4257ec685c837d7a2b9b1215a4bf42cdcb16fd8e46193e5ec7f268f3abfb60a2",
        "82c5cbdb01380ca7f99881744985fced2bd214e83651d5d1abf241742f4d31fc",
    ];
    let Ok(entries) = fs::read_dir(path) else {
        return false;
    };
    for entry in entries {
        let Ok(entry) = entry else { return false };
        let Some(pos) = names.iter().position(|name| entry.file_name() == *name) else {
            return false;
        };
        names.swap_remove(pos);
        let Ok(meta) = entry.metadata() else {
            return false;
        };
        if !meta.is_file() || meta.len() > 30_000_000 {
            return false;
        }
        let Some(hash) = trace::hash_file(&entry.path(), meta.len()) else {
            return false;
        };
        let Some(pos) = hashes.iter().position(|h| *h == hash) else {
            return false;
        };
        hashes.swap_remove(pos);
    }
    names.is_empty() && hashes.is_empty()
}

fn options(app: &App) -> bool {
    native::logi::product(app)
        && app.kind == "EXE"
        && app.publisher == "Logitech"
        && app.name == "Logi Options+"
}

pub(crate) fn unique(app: &App, current: &[App]) -> bool {
    !app.id.is_empty()
        && !app.protected
        && !app.missing
        && app.shared.is_empty()
        && !current.iter().any(|other| {
            other.id == app.id
                || other.name.eq_ignore_ascii_case(&app.name)
                || (options(app)
                    && (native::logi::product(other)
                        || crate::inventory::compact(&other.name.replace('+', "plus"))
                            .starts_with("logioptionsplus")))
        })
}

fn offer(out: &mut Vec<Item>, path: PathBuf, check: impl FnOnce(&Path) -> bool) {
    if !fingerprint::valid_path(&path)
        || !cleanup::plain(&path)
        || !path.is_dir()
        || path.as_os_str().len() > 220
    {
        return;
    }
    let key = path.to_string_lossy();
    let index = out
        .iter()
        .position(|i| i.path.trim_end_matches('\\').eq_ignore_ascii_case(&key));
    if index.is_some_and(|i| {
        out[i].movable
            || out[i].partial
            || !matches!(
                out[i].category.as_str(),
                "Installation" | "Emplacement" | "Dossier"
            )
    }) {
        return;
    }
    if !check(&path) {
        return;
    }
    let Some(mut item) = cleanup::inspect(
        path.clone(),
        "Dossier",
        "Corbeille Windows · autorisation possible",
        true,
    )
    .filter(|i| i.movable) else {
        return;
    };
    let Ok(hash) = fingerprint::program(&path) else {
        return;
    };
    item.digest = hash;
    item.reviewed = true;
    item.system_bin = true;
    if let Some(i) = index {
        out[i] = item;
    } else {
        out.push(item);
    }
}

fn folders(out: &mut Vec<Item>, app: &App, proof: Option<&trace::Snapshot>, deep: bool) {
    use windows_sys::Win32::UI::Shell::{
        CSIDL_COMMON_APPDATA, CSIDL_LOCAL_APPDATA, CSIDL_PROGRAM_FILES,
    };
    if !options(app) {
        if let Some(path) = empty_install::candidate(app) {
            offer(out, path, |_| true);
        }
        if let Some(path) = empty_install::vendor_candidate(app) {
            offer(out, path, |_| true);
        }
        if let Some((menu, install)) = crate::shortcuts::common_menu(app) {
            offer(out, menu.clone(), |p| {
                crate::shortcuts::only_dead_links(p, &install)
            });
            // The folder row already covers its links.
            if out
                .iter()
                .any(|i| i.system_bin && Path::new(&i.path) == menu)
            {
                out.retain(|i| {
                    i.category != crate::shortcuts::CATEGORY
                        || i.movable
                        || !Path::new(&i.path).starts_with(&menu)
                });
            }
        }
        return;
    }
    if let Some(dir) = known_folder(CSIDL_PROGRAM_FILES) {
        offer(out, dir.join("LogiOptionsPlus"), |p| layout(p, "install"));
    }
    if let Some(dir) = known_folder(CSIDL_COMMON_APPDATA) {
        if deep {
            for path in cleanup::logi_hints::setup_folders(&dir.join("Logishrd")) {
                offer(out, path, setup_payload);
            }
        }
        offer(out, dir.join(r"Logi\LogiOptionsPlus"), |p| {
            layout(p, "logs")
        });
        offer(out, dir.join(r"Logishrd\LogiOptionsPlus"), |p| {
            layout(p, "empty")
        });
    }
    let Some(root) = known_folder(CSIDL_LOCAL_APPDATA).map(|p| p.join("Temp")) else {
        return;
    };
    if !root.to_string_lossy().eq_ignore_ascii_case(
        std::env::temp_dir()
            .to_string_lossy()
            .trim_end_matches('\\'),
    ) || !cleanup::plain(&root)
    {
        return;
    }
    offer(out, root.join("com.logi.optionsplus.agent.logs"), |p| {
        layout(p, "agent")
    });
    let Some(hashes) = proof.filter(|_| deep).and_then(|s| s.companions.as_ref()) else {
        return;
    };
    let Ok(entries) = fs::read_dir(&root) else {
        return;
    };
    for entry in entries
        .flatten()
        .filter(|e| e.file_name().to_str().is_some_and(shadow_name))
        .take(32)
    {
        if crate::cancelled() {
            return;
        }
        offer(out, entry.path(), |p| shadow(p, hashes));
    }
}

pub(crate) fn extend(out: &mut Vec<Item>, app: &App, proof: Option<&trace::Snapshot>, deep: bool) {
    folders(out, app, proof, deep);
    if options(app) {
        for row in out
            .iter_mut()
            .filter(|i| i.category == "Registre" && !i.movable)
        {
            if registry::enable_options_key(row) {
                row.note = "Réglages d’Options+ · quarantaine".into();
                row.reviewed = true;
            }
        }
    }
}

pub(crate) fn recheck(
    chosen: &[&Item],
    app: &App,
    current: &[App],
    proof: Option<&trace::Snapshot>,
) -> Res<()> {
    if !unique(app, current) {
        return Err("L’installation a changé. Relancez l’analyse.".into());
    }
    let mut allowed = vec![];
    if chosen.iter().any(|r| r.system_bin) {
        folders(&mut allowed, app, proof, true);
    }
    for row in chosen
        .iter()
        .copied()
        .filter(|i| i.reviewed || i.system_bin)
    {
        if row.system_bin {
            if !allowed.iter().any(|r| {
                r.path == row.path
                    && r.digest == row.digest
                    && r.modified == row.modified
                    && r.bytes == row.bytes
                    && r.category == row.category
                    && row.reviewed
            }) {
                return Err(CHANGED.into());
            }
        } else if !options(app)
            || row.category != "Registre"
            || !registry::enable_options_key(&mut row.clone())
        {
            return Err(CHANGED.into());
        }
    }
    Ok(())
}

#[derive(Debug, PartialEq)]
pub(crate) enum ShellResult {
    Complete,
    Interrupted,
    Failed(String),
}

// Only an interruption of the actual Shell operation can be reported as
// declined. Preflight, COM setup and integrity errors never take that path.
fn shell_result(result: windows::core::Result<bool>) -> ShellResult {
    use windows::{
        core::HRESULT,
        Win32::{Foundation::*, UI::Shell::*},
    };
    match result {
        Ok(false) => ShellResult::Complete,
        Ok(true) => ShellResult::Interrupted,
        Err(e)
            if [
                E_ACCESSDENIED,
                E_ABORT,
                HRESULT::from_win32(ERROR_CANCELLED.0),
                HRESULT::from_win32(ERROR_OPERATION_ABORTED.0),
                HRESULT::from_win32(ERROR_ELEVATION_REQUIRED.0),
                HRESULT::from_win32(ERROR_PRIVILEGE_NOT_HELD.0),
                COPYENGINE_E_CANCELLED,
                COPYENGINE_E_USER_CANCELLED,
                COPYENGINE_E_ACCESS_DENIED_SRC,
                COPYENGINE_E_ACCESS_DENIED_DEST,
                COPYENGINE_E_REQUIRES_ELEVATION,
            ]
            .contains(&e.code()) =>
        {
            ShellResult::Interrupted
        }
        Err(e) => ShellResult::Failed(e.to_string()),
    }
}

// A batch can be partially completed before Windows asks for permission.
// Check each original path separately. Only an unchanged survivor counts
// as declined; keep access, replacement and content errors visible.
impl ShellResult {
    pub(crate) fn moved(&self, row: &Item) -> Res<bool> {
        let path = Path::new(&row.path);
        match fs::symlink_metadata(path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(true),
            Err(error) => return Err(error.to_string()),
            Ok(meta) if !meta.is_dir() => return Err(CHANGED.into()),
            Ok(_) => {}
        }
        match self {
            Self::Interrupted => {
                let fresh =
                    cleanup::inspect(path.to_owned(), "Dossier", "", true).ok_or(CHANGED)?;
                if !fresh.movable
                    || fresh.modified != row.modified
                    || fresh.bytes != row.bytes
                    || fingerprint::program(path)? != row.digest
                {
                    return Err(CHANGED.into());
                }
                Ok(false)
            }
            Self::Failed(reason) => Err(reason.clone()),
            Self::Complete => Err(CHANGED.into()),
        }
    }
}

// Run the shell operation in a dedicated STA. Windows owns permission prompts.
// A cancellation, denied access or missing recycle facility has no fallback.
pub(crate) fn recycle(items: &[&Item]) -> Res<ShellResult> {
    use windows::{
        core::HSTRING,
        Win32::{System::Com::*, UI::Shell::*},
    };
    let mut paths = Vec::new();
    for row in items {
        if !row.system_bin
            || !row.reviewed
            || !row.movable
            || row.partial
            || row.category != "Dossier"
            || !cleanup::plain(Path::new(&row.path))
            || fingerprint::program(Path::new(&row.path))? != row.digest
        {
            return Err(CHANGED.into());
        }
        paths.push(row.path.clone());
    }
    let failure = "Déplacement annulé.";
    std::thread::spawn(move || {
        // SAFETY: all COM objects and strings stay on this thread. Release every
        // COM reference before the corresponding successful init is balanced.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED)
                .ok()
                .map_err(|e| e.to_string())?;
            let result = (|| -> windows::core::Result<ShellResult> {
                let op: IFileOperation =
                    CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
                op.SetOperationFlags(
                    FOFX_RECYCLEONDELETE
                        | FOFX_ADDUNDORECORD
                        | FOF_WANTNUKEWARNING
                        | FOFX_SHOWELEVATIONPROMPT
                        | FOF_NORECURSEREPARSE,
                )?;
                for path in paths {
                    let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
                    op.DeleteItem(&item, None)?;
                }
                // Ask even on failure. An explicit operation error wins over
                // the batch flag, which may also be true on a system failure.
                let performed = op.PerformOperations();
                let aborted = op.GetAnyOperationsAborted();
                Ok(match performed {
                    Ok(()) => shell_result(Ok(aborted?.as_bool())),
                    Err(error) => shell_result(Err(error)),
                })
            })();
            CoUninitialize();
            result.map_err(|e| e.to_string())
        }
    })
    .join()
    .map_err(|_| failure)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ChangeReport;

    #[test]
    fn shell_codes_separate_interruptions_from_unrelated_failures() {
        use windows::{
            core::{Error, HRESULT},
            Win32::{Foundation::*, UI::Shell::*},
        };
        assert_eq!(shell_result(Ok(false)), ShellResult::Complete);
        assert_eq!(shell_result(Ok(true)), ShellResult::Interrupted);
        for code in [
            E_ACCESSDENIED,
            HRESULT::from_win32(ERROR_CANCELLED.0),
            COPYENGINE_E_USER_CANCELLED,
            COPYENGINE_E_ACCESS_DENIED_SRC,
            COPYENGINE_E_REQUIRES_ELEVATION,
        ] {
            assert_eq!(
                shell_result(Err(Error::from_hresult(code))),
                ShellResult::Interrupted
            );
        }
        for code in [
            E_FAIL,
            COPYENGINE_E_SHARING_VIOLATION_SRC,
            COPYENGINE_E_RECYCLE_BIN_NOT_FOUND,
            COPYENGINE_E_RECYCLE_FORCE_NUKE,
        ] {
            assert!(matches!(
                shell_result(Err(Error::from_hresult(code))),
                ShellResult::Failed(_)
            ));
        }
    }

    #[test]
    fn shell_interruption_preserves_unchanged_folder_and_reports_only_its_id() {
        let root = fixture();
        let file = root.join("marker.txt");
        fs::write(&file, b"unchanged").unwrap();
        let mut rows = vec![];
        offer(&mut rows, root.clone(), |_| true);
        let mut denied = rows.pop().unwrap();
        denied.id = "kept".into();
        // Simulate a source already moved by the shell. No delete, shell,
        // inventory, permission prompt or live application involved.
        let moved = Item {
            id: "moved".into(),
            path: root.join("missing").display().to_string(),
            ..denied.clone()
        };
        let mut report = ChangeReport::default();
        report.shell_result(&[&moved, &denied], ShellResult::Interrupted);
        assert!(report.interrupted());
        assert_eq!(
            serde_json::to_value(report).unwrap(),
            serde_json::json!({"done":["moved"], "denied":["kept"], "errors":[]})
        );
        assert_eq!(fs::read(&file).unwrap(), b"unchanged");

        let mut report = ChangeReport::default();
        report.shell_result(&[&moved], ShellResult::Complete);
        assert!(!report.interrupted());
        assert_eq!(report.done, ["moved"]);
    }

    #[test]
    fn shell_errors_and_modified_folders_are_never_downgraded_to_denials() {
        let root = fixture();
        let mut rows = vec![];
        offer(&mut rows, root.clone(), |_| true);
        let row = &rows[0];
        for outcome in [
            ShellResult::Failed("test error".into()),
            ShellResult::Complete,
        ] {
            let mut report = ChangeReport::default();
            report.shell_result(&[row], outcome);
            assert_eq!(report.errors.len(), 1);
            assert!(report.denied.is_empty() && report.done.is_empty());
        }
        fs::write(root.join("new.txt"), b"foreign").unwrap();
        let mut report = ChangeReport::default();
        report.shell_result(&[row], ShellResult::Interrupted);
        assert!(report.denied.is_empty() && report.done.is_empty());
        assert!(report.errors[0].ends_with(CHANGED));
        assert!(report.interrupted());
    }

    fn fixture() -> PathBuf {
        let path = crate::isolated::fixture_dir()
            .join("target")
            .join("qa")
            .join(crate::stamp());
        fs::create_dir_all(&path).unwrap();
        path
    }
    #[test]
    fn only_a_complete_and_matching_shadow_qualifies() {
        let root = fixture();
        let shadow_dir = root.join("abcd-1234-a3ef-4321-0000");
        fs::create_dir(&shadow_dir).unwrap();
        for name in COPIES {
            fs::write(shadow_dir.join(name), name).unwrap();
        }
        let hashes = companion_hashes(&shadow_dir).unwrap();
        assert!(shadow(&shadow_dir, &hashes));
        assert!(!shadow_name("1234-567a-8990-1234-gggg"));
        assert!(!shadow_name("1234-567a-8990-1234"));
        fs::write(shadow_dir.join(COPIES[1]), "foreign").unwrap();
        assert!(!shadow(&shadow_dir, &hashes));
        fs::write(shadow_dir.join(COPIES[1]), COPIES[1]).unwrap();
        fs::write(shadow_dir.join("user.txt"), "user").unwrap();
        assert!(!shadow(&shadow_dir, &hashes));
    }
    #[test]
    fn logs_have_a_strict_structure_and_changed_content_is_not_recycled() {
        let root = fixture();
        let logs = root.join(r"Logs\com.logi.optionsplus.updater.logs");
        fs::create_dir_all(&logs).unwrap();
        let log = logs.join("20260101T012345-logioptionsplus_updater-42.log");
        fs::write(&log, "example").unwrap();
        assert!(layout(&root, "logs"));
        assert!(!layout(&root, "install"));
        let mut rows = vec![];
        offer(&mut rows, root.clone(), |p| layout(p, "logs"));
        assert!(rows[0].reviewed && rows[0].system_bin);
        assert!(cleanup::hold(&rows[0]).is_err());
        fs::write(log, "changed").unwrap();
        assert_ne!(fingerprint::program(&root).unwrap(), rows[0].digest);
        fs::write(logs.join("user.log"), "unknown").unwrap();
        assert!(!layout(&root, "logs"));
    }
    #[test]
    fn setup_payload_rejects_empty_and_modified_content() {
        let path = fixture();
        assert!(!setup_payload(&path));
        fs::write(path.join("logi_crashpad_handler.exe"), "different").unwrap();
        assert!(!setup_payload(&path));
    }
    #[test]
    #[ignore = "read-only check of existing Options+ installer staging folders"]
    fn check_setup_discovery_readonly() {
        let mut rows = vec![];
        cleanup::logi_hints::extend(
            &mut rows,
            &App {
                name: "Logi Options+".into(),
                ..App::default()
            },
        );
        let found = rows
            .iter()
            .filter(|r| r.name.ends_with("_logioptionsplus_setup"))
            .count();
        eprintln!("Installer staging directories: {found}");
        assert!(rows.iter().all(|r| !r.movable));
    }

    #[test]
    fn a_reinstall_or_shared_install_refuses_review() {
        let mut app = App {
            id: "HKLM:Example".into(),
            name: "Example".into(),
            ..App::default()
        };
        assert!(unique(&app, &[]));
        assert!(!unique(&app, std::slice::from_ref(&app)));
        app.shared = "Another".into();
        assert!(!unique(&app, &[]));
    }
}
