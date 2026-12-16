//! Notepad++ x64 keeps a single NSIS language setting in the other view.
//! The one-value schema alone is never sufficient. During capture, require
//! the matching native path key, registration, uninstaller and application.
use super::{gone, inventory, open, program_files, software, App, Leaf, Namespace, RegKey};
use crate::registry::tree::matches_text;
use std::path::{Path, PathBuf};
use windows_sys::Win32::System::Registry::KEY_WOW64_64KEY;

pub(super) const ID: &str = "HKLM:Notepad++";
pub(super) const PATH: &str = r"HKLM\Software\WOW6432Node\Notepad++";
const NAME: &str = "Notepad++";
const VENDOR: &str = "Notepad++ Team";

pub(super) fn leaf() -> Leaf<'static> {
    Leaf {
        vendor: VENDOR,
        product: NAME,
        namespace: Namespace::NotepadLanguage,
    }
}

pub(super) fn identity(app: &App) -> Option<Leaf<'static>> {
    (app.id == ID
        && app.inferred_metadata
        && app.name == "Notepad++ (64-bit x64)"
        && app.publisher == VENDOR
        && app.version.starts_with("8.")
        && app.version.len() < 32
        && app
            .version
            .split('.')
            .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())))
    .then(leaf)
}

pub(super) fn conflict(id: &str, display: &str) -> bool {
    [id, display]
        .iter()
        .any(|name| name.trim().to_ascii_lowercase().starts_with("notepad++"))
}

pub(super) fn directory() -> Option<PathBuf> {
    if !gone(&program_files(true)?.join(NAME)) {
        return None;
    }
    inventory::reference_path(program_files(false)?.join(NAME).to_str()?)
}

pub(super) fn native_installation(dir: &Path) -> Option<()> {
    let key = open(&software(KEY_WOW64_64KEY, 0).ok()?, NAME, 0).ok()?;
    let before = super::read(&key)?;
    let path = program_files(false)?.join(NAME);
    if inventory::reference_path(path.to_str()?)? != dir
        || key.query_info().ok()?.values != 1
        || !matches_text(&key, "", path.to_str()?)
    {
        return None;
    }
    let after = super::read(&key)?;
    (before.digest == after.digest && before.modified == after.modified).then_some(())
}

pub(super) fn catalogue_matches(key: &RegKey, app: &App) -> bool {
    matches_text(key, "DisplayIcon", &app.icon)
        && matches_text(key, "UninstallString", &app.uninstall)
        && matches_text(
            key,
            "QuietUninstallString",
            &format!("{} /S", app.uninstall),
        )
        && matches_text(key, "URLInfoAbout", "https://notepad-plus-plus.org/")
        && super::text(key, "InstallLocation").is_some_and(|s| s.is_empty())
}

pub(super) fn targets(app: &App, dir: &Path, before: bool) -> Option<()> {
    let icon = inventory::reference_path(&app.icon)?;
    let (path, args) = app.plan().ok()?;
    let uninstall = inventory::reference_path(&path)?;
    (args.is_empty()
        && inventory::reference_path(&app.location)? == dir
        && icon == dir.join("notepad++.exe")
        && uninstall == dir.join("uninstall.exe")
        && (!before
            || [icon, uninstall].iter().all(|path| {
                path.is_file()
                    && crate::cleanup::plain(path)
                    && crate::fingerprint::valid_path(path)
            })))
    .then_some(())
}
