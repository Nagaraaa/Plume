//! Reversible quarantine for eligible per-user keys of an uninstalled application.
//! No recursive deletion. Machine keys have their own narrow verification path.
use crate::{
    cleanup::{allowed_name, Item},
    inventory::App,
    Res,
};
use std::io::ErrorKind;
use winreg::{enums::*, RegKey};
#[path = "registry_alias.rs"]
pub(crate) mod alias;
#[path = "registry_options.rs"]
mod options;
#[path = "registry_value.rs"]
pub(crate) mod value;
pub(crate) use options::open as open_plain;
#[path = "registry_tree.rs"]
pub(crate) mod tree;

/// Called only for a verified removal. Manual scans must leave this key read-only.
pub(crate) fn enable_options_key(item: &mut Item) -> bool {
    options::enable(&RegKey::predef(HKEY_CURRENT_USER), item)
}

pub(crate) fn allowed_part(x: &str) -> bool {
    let lc = x.to_lowercase();
    allowed_name(x)
        && x.trim() == x
        && !lc.starts_with("plume-")
        && !matches!(
            lc.as_str(),
            "classes"
                | "clients"
                | "registeredapplications"
                | "environment"
                | "wow6432node"
                | "policies"
                | "systemcertificates"
                | "policymanager"
                | "shell"
                | "autorun"
                | "run"
                | "runonce"
                | "odbc"
                | "cryptography"
                | "passwords"
                | "vpn"
                | "security"
                | "identities"
                | "microsoftedge"
        )
}
fn relative(path: &str) -> Option<(&str, &str)> {
    let rel = path.strip_prefix("HKCU\\Software\\")?;
    let parts = rel.split('\\').collect::<Vec<_>>();
    if parts.len() > 2 || parts.iter().any(|x| !allowed_part(x)) {
        return None;
    }
    path.strip_prefix("HKCU\\")?.rsplit_once('\\')
}
fn marker(id: &str) -> Option<String> {
    (id.len() >= 12 && id.len() < 56 && id.bytes().all(|c| c.is_ascii_digit() || c == b'-'))
        .then(|| format!("Plume-Saved-{id}"))
}
fn parent(s: &str, write: bool) -> Res<RegKey> {
    let mut node = RegKey::predef(HKEY_CURRENT_USER);
    let mut parts = s.split('\\').peekable();
    while let Some(part) = parts.next() {
        node = options::open(
            &node,
            part,
            if write && parts.peek().is_none() {
                KEY_CREATE_SUB_KEY
            } else {
                0
            },
        )
        .ok_or("Clé indisponible.")?;
    }
    Ok(node)
}

fn snapshot(key: &RegKey, origin: &str) -> Option<(u64, String)> {
    use sha2::{Digest, Sha256};
    let info = key.query_info().ok()?;
    if info.sub_keys != 0 {
        return None;
    }
    let mut hash = Sha256::new();
    hash.update(b"Plume/leaf/1\0");
    hash.update(origin.as_bytes());
    hash.update([0]);
    let mut budget = 2 * 1024 * 1024;
    options::values(key, &info, &mut budget, &mut hash)?;
    let end = key.query_info().ok()?;
    let timestamp = options::modified(&info);
    (end.sub_keys == 0 && end.values == info.values && options::modified(&end) == timestamp)
        .then(|| (timestamp, crate::residue::hex(&hash.finalize())))
}
pub fn enable(items: &mut [Item], app: &App) {
    for it in items.iter_mut().filter(|i| i.category == "Registre") {
        if options::reserved(it) || tree::reserved(&it.path) {
            continue;
        }
        let Some((folder, name)) = relative(&it.path) else {
            continue;
        };
        if name != app.name
            || app.name.chars().count() < 5
            || (folder != "Software" && folder != format!("Software\\{}", app.publisher))
        {
            continue;
        }
        let Some((ts, hash)) = parent(folder, false)
            .ok()
            .and_then(|b| snapshot(&options::open(&b, name, 0)?, &it.path))
        else {
            continue;
        };
        it.movable = true;
        it.modified = ts;
        it.safety.get_or_insert_default().hash = hash;
        it.note = "Clé utilisateur · renommage réversible".into();
    }
}

// Another edition can still use the same settings even if its installation
// directory differs. Reduced names only veto a move, never authorize one.
fn shared_key(item: &Item, current: &[App]) -> bool {
    if item.category != "Registre"
        || (options::reserved(item) && !tree::is_tree(item) && !alias::is_alias(item))
        || orphan_leaf(&item.path).is_some()
    {
        return false;
    }
    let Some((folder, name)) = relative(&item.path) else {
        return false;
    };
    let qualified = folder
        .strip_prefix(r"Software\")
        .map(|publisher| format!("{publisher} {name}"));
    let conflicts = |candidate: &str| {
        let matches =
            |expected: &str| crate::cleanup::same_windows_name(expected, candidate) != Some(false);
        matches(name) || qualified.as_deref().is_some_and(matches)
    };
    current.iter().any(|app| {
        crate::scope::edition_conflict(&app.name, conflicts)
            || (qualified.is_none() && conflicts(app.publisher.trim()))
    })
}

pub(crate) fn protect_shared(items: &mut [Item], current: &[App]) {
    for row in items
        .iter_mut()
        .filter(|row| row.movable && shared_key(row, current))
    {
        row.movable = false;
        row.note = "Autre application inscrite · lecture seule".into();
    }
}

pub(crate) fn recheck_shared(chosen: &[&Item], current: &[App]) -> Res<()> {
    if chosen.iter().any(|item| shared_key(item, current)) {
        return Err("Une application a changé. Relancez l’analyse.".into());
    }
    Ok(())
}

pub fn retained(it: &Item) -> bool {
    if value::matches(it) {
        return value::retained(it);
    }
    if crate::machine_key::is_machine(it) {
        return crate::machine_key::retained(it);
    }
    if alias::is_alias(it) {
        return alias::retained(it);
    }
    if tree::is_tree(it) {
        return tree::retained(it);
    }
    if options::reserved(it) {
        return options::retained(&RegKey::predef(HKEY_CURRENT_USER), it);
    }
    if orphan_leaf(&it.path).is_some() {
        return orphan_saved(it);
    }
    let (Some((folder, _)), Some(saved)) = (relative(&it.path), marker(&it.id)) else {
        return false;
    };
    parent(folder, false).is_ok_and(|base| base.open_subkey(saved).is_ok())
}
pub fn exchange(it: &Item, restore: bool) -> crate::ChangeResult {
    if crate::machine_key::is_machine(it) {
        return crate::machine_key::exchange(it, restore);
    }
    user_exchange(it, restore).map_err(Into::into)
}

fn user_exchange(it: &Item, restore: bool) -> Res<()> {
    if value::matches(it) {
        return value::exchange(it, restore);
    }
    if alias::is_alias(it) {
        return alias::exchange(it, restore);
    }
    if tree::is_tree(it) {
        recheck_shared(&[it], &crate::inventory::desktop())?;
        return tree::exchange(it, restore);
    }
    if !restore && tree::reserved(&it.path) {
        return Err("Clé non prise en charge.".into());
    }
    if options::reserved(it) {
        if crate::inventory::desktop().iter().any(options::registered) {
            return Err("Windows répertorie à nouveau cette application.".into());
        }
        return options::exchange(&RegKey::predef(HKEY_CURRENT_USER), it, restore);
    }
    if orphan_leaf(&it.path).is_some() {
        return flag_orphan(it, restore);
    }
    let (folder, name) = relative(&it.path).ok_or("Clé protégée.")?;
    let saved = marker(&it.id).ok_or("Référence invalide.")?;
    if !it.movable || it.name != name || it.modified == 0 {
        return Err("Clé non prise en charge.".into());
    }
    recheck_shared(&[it], &crate::inventory::desktop())?;
    let base = parent(folder, true)?;
    let (from, to) = if restore {
        (saved.as_str(), name)
    } else {
        (name, saved.as_str())
    };
    const INVALID: &str = "Clé modifiée ou indisponible.";
    let key = options::open(
        &base,
        from,
        KEY_WRITE | windows_sys::Win32::Storage::FileSystem::DELETE,
    )
    .ok_or(INVALID)?;
    if !matches!(base.open_subkey_with_options_flags(to,REG_OPTION_OPEN_LINK,KEY_READ|KEY_WOW64_64KEY),Err(e) if e.kind()==ErrorKind::NotFound)
    {
        return Err("La destination existe ou est inaccessible.".into());
    }
    let (now, digest) = snapshot(&key, &it.path).ok_or(INVALID)?;
    if (!restore && now != it.modified)
        || match crate::safety::hash(it) {
            Some(expected) => expected != digest,
            None => !restore || it.safety.is_some(),
        }
    {
        return Err(INVALID.into());
    }
    crate::safety::check(it)?;
    options::rename(&key, to)?;
    if !snapshot(&key, &it.path).is_some_and(|(_, h)| h == digest) {
        options::rename(&key, from)?;
        return Err(INVALID.into());
    }
    Ok(())
}

const ENTRY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\";
const OWNER: &str = "PlumeQuarantine";
pub(crate) fn orphan_leaf(path: &str) -> Option<&str> {
    path.strip_prefix(ENTRY).filter(|key| {
        !key.contains(['\\', '/', '\0']) && !key.trim().is_empty() && *key != ".." && *key != "."
    })
}
fn orphan_key(it: &Item, write: bool) -> Res<RegKey> {
    let leaf = orphan_leaf(&it.path).ok_or("Enregistrement hors périmètre.")?;
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(
            format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{leaf}"),
            KEY_READ | if write { KEY_SET_VALUE } else { 0 },
        )
        .map_err(|e| e.to_string())?;
    if crate::inventory::value(&key, "DisplayName") != it.name {
        return Err("L’application a changé.".into());
    }
    Ok(key)
}
fn orphan_saved(it: &Item) -> bool {
    orphan_key(it, false).is_ok_and(|key| {
        key.get_value::<String, _>(OWNER)
            .ok()
            .is_some_and(|s| s == it.id)
            && key.get_value::<u32, _>("SystemComponent").ok() == Some(1)
    })
}
pub(crate) fn can_flag(key: &RegKey) -> bool {
    let absent = |k: &str| matches!(key.get_raw_value(k),Err(e) if e.kind()==ErrorKind::NotFound);
    if !absent("SystemComponent")
        || !absent(OWNER)
        || key.get_value::<u32, _>("NoRemove").unwrap_or(0) != 0
        || key.get_value::<u32, _>("WindowsInstaller").unwrap_or(0) != 0
    {
        return false;
    }
    let raw = crate::native::expand(&crate::inventory::value(key, "UninstallString"));
    let Ok((file, _)) = crate::inventory::parse(&raw) else {
        return false;
    };
    !file.to_ascii_lowercase().ends_with("msiexec.exe")
        && matches!(std::fs::metadata(file),Err(e) if e.kind()==ErrorKind::NotFound)
}
pub fn include_orphan(items: &mut Vec<Item>, a: &App) {
    if !a.can_hide || !a.missing || a.kind != "EXE" || orphan_leaf(&a.key).is_none() {
        return;
    }
    let entry = Item {
        id: a.key.clone(),
        name: a.name.clone(),
        path: a.key.clone(),
        category: "Registre".into(),
        bytes: 0,
        partial: false,
        movable: true,
        modified: 0,
        note: "Désinstalleur absent · masquer cette entrée Windows sans effacer sa clé".into(),
        date: String::new(),
        digest: String::new(),
        reviewed: false,
        system_bin: false,
        safety: None,
    };
    if orphan_key(&entry, false).is_ok_and(|key| can_flag(&key)) {
        items.push(entry)
    }
}
fn flag_orphan(it: &Item, restore: bool) -> Res<()> {
    let key = orphan_key(it, true)?;
    if marker(&it.id).is_none() {
        return Err("Référence invalide.".into());
    }
    if restore {
        if !orphan_saved(it) {
            return Err("Cette entrée a changé.".into());
        }
        key.delete_value("SystemComponent")
            .map_err(|e| e.to_string())?;
        key.delete_value(OWNER).map_err(|e| e.to_string())?;
    } else {
        if !can_flag(&key) {
            return Err("Cette entrée n’est plus orpheline.".into());
        }
        key.set_value(OWNER, &it.id).map_err(|e| e.to_string())?;
        if let Err(e) = key.set_value("SystemComponent", &1u32) {
            if key
                .get_value::<String, _>(OWNER)
                .is_ok_and(|owner| owner == it.id)
            {
                let _ = key.delete_value(OWNER);
            }
            return Err(e.to_string());
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn orphan_has_to_be_one_current_user_entry() {
        for value in [
            r"HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\Foo",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Foo\Extra",
            ENTRY,
        ] {
            assert!(orphan_leaf(value).is_none())
        }
        assert_eq!(orphan_leaf(&format!("{ENTRY}Example")), Some("Example"))
    }
    #[test]
    fn deny_sensitive_keys() {
        for s in [
            r"HKLM\Software\Editor",
            r"HKCU\Software\Microsoft\Windows",
            r"HKCU\Software\Classes",
            r"HKCU\Software\Policies\Foo",
            r"HKCU\Software\Studio\Editor\Extra",
            r"HKCU\Software\Studio\..",
            r"HKCU\Software\Plume-Saved-123",
            r"HKCU\Software\Wow6432Node",
        ] {
            assert!(relative(s).is_none(), "{s}");
        }
        assert_eq!(
            relative(r"HKCU\Software\Acme\Editor"),
            Some((r"Software\Acme", "Editor"))
        );
        assert!(marker("../12345567890").is_none());
    }
}
