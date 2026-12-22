//! Only items from a validated scan can enter the vault. Only `purge` erases, and
//! only inside the vault.
use crate::{data, inventory::App, native::local, stamp, Res};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    time::SystemTime,
};
use winreg::{enums::*, RegKey, HKEY};
#[path = "logi_hints.rs"]
pub(crate) mod logi_hints;
#[path = "publisher.rs"]
mod publisher;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub path: String,
    pub category: String,
    pub bytes: u64,
    pub partial: bool,
    pub movable: bool,
    pub modified: u64,
    pub note: String,
    pub date: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub digest: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reviewed: bool,
    #[serde(
        default,
        rename = "systemBin",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub system_bin: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub safety: Option<crate::safety::Proof>,
}
pub fn envpath(name: &str) -> PathBuf {
    std::env::var_os(name)
        .map(PathBuf::from)
        .unwrap_or_default()
}
pub fn allowed_name(s: &str) -> bool {
    let s = s.trim().to_ascii_lowercase();
    s.chars().count() >= 3
        && s.len() <= 150
        && !s.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|', '\0'])
        && !matches!(
            s.as_str(),
            "org.plume.uninstaller"
                | "npm"
                | "npm-cache"
                | "mozilla"
                | "opera software"
                | "apple"
                | "java"
                | "python"
                | "microsoft shared"
                | "sublime text packages"
                | "jetbrains"
                | "electron"
                | "nativeimages"
                | "appmodel"
                | "startmenuexperiencehost"
                | "common"
                | "systemresources"
                | "installer"
                | "microsoftedge"
                | "systemapps"
                | "cachedata"
                | "packagescache"
        )
        && !s.ends_with('.')
        && !s.chars().any(|c| c.is_control())
        && !matches!(
            s.as_str(),
            "windows"
                | "microsoft"
                | "microsoft.net"
                | "programs"
                | "program files"
                | "programdata"
                | "packages"
                | "package cache"
                | "users"
                | "temp"
                | "appdata"
                | "local"
                | "roaming"
                | "system"
                | "system32"
                | "software"
                | "currentversion"
                | "plume"
                | "plume-data"
                | "google"
                | "adobe"
                | "nvidia"
                | "nvidia corporation"
                | "intel"
                | "common files"
                | "application data"
                | "public"
                | "desktop"
                | "documents"
                | "downloads"
                | "cache"
                | "data"
                | "logs"
                | "default"
                | "shared"
                | "fonts"
                | "comms"
                | "connecteddevicesplatform"
                | "publishers"
                | "policies"
                | "credentials"
                | "start menu"
                | "programmes"
                | "dossiers"
                | "applications"
                | "squirreltemp"
                | "crashdumps"
                | "history"
                | "recent"
        )
}
pub fn plain(p: &Path) -> bool {
    local(p)
        && p.components()
            .all(|c| !matches!(c, std::path::Component::ParentDir))
        && p.ancestors().all(|f| {
            fs::symlink_metadata(f)
                .map(|m| m.file_attributes() & 0x400 == 0)
                .unwrap_or(false)
        })
}
pub fn measure(p: &Path) -> (u64, bool, u64) {
    measure_with(p, |_, _| {})
}

fn measure_with(p: &Path, mut visit: impl FnMut(&Path, bool)) -> (u64, bool, u64) {
    use std::hash::{Hash, Hasher};
    let mut stamp = 0u64;
    let mut stack = vec![p.to_owned()];
    let mut bytes = 0u64;
    let mut remaining = 75000;
    let mut partial = false;
    while let Some(d) = stack.pop() {
        let Ok(entries) = fs::read_dir(d) else {
            partial = true;
            continue;
        };
        for e in entries {
            if remaining == 0 || crate::cancelled() {
                return (bytes, true, stamp);
            }
            remaining -= 1;
            let Ok(x) = e else {
                partial = true;
                continue;
            };
            let path = x.path();
            // NTFS refreshes the listed dates of subfolders lazily. Ask the folder
            // itself, or a recent change looks like a new one on the next check.
            let Ok(m) = x.metadata().and_then(|m| {
                if m.is_dir() {
                    fs::symlink_metadata(&path)
                } else {
                    Ok(m)
                }
            }) else {
                partial = true;
                continue;
            };
            if m.file_attributes() & 0x400 != 0 {
                partial = true;
                continue;
            }
            let mut fp = std::hash::DefaultHasher::new();
            let relative = path.strip_prefix(p).unwrap_or(&path);
            visit(relative, m.is_dir());
            relative.hash(&mut fp);
            m.len().hash(&mut fp);
            m.last_write_time().hash(&mut fp);
            m.creation_time().hash(&mut fp);
            stamp = stamp.wrapping_add(fp.finish());
            if m.is_dir() {
                stack.push(path)
            } else {
                bytes = bytes.saturating_add(m.len())
            }
        }
    }
    (bytes, partial, stamp)
}

const EXACT_PROFILE: &str = "Nom exact · peut contenir des données personnelles";

// Negative evidence only. A matching folder name is not a reason to take a
// vault, a saved game, a project or a document with it. Check every level
// during the existing size walk, without opening personal files.
fn personal_marker(path: &Path, directory: bool) -> bool {
    const NAMES: &[&str] = &[
        ".git",
        ".ssh",
        "backup",
        "backups",
        "bookmarks",
        "coffre",
        "coffres",
        "credentials",
        "documents",
        "downloads",
        "exports",
        "keyfiles",
        "keys",
        "local storage",
        "login data",
        "passwords",
        "photos",
        "pictures",
        "private",
        "projects",
        "sauvegarde",
        "sauvegardes",
        "saved games",
        "savegames",
        "saves",
        "shared",
        "vault",
        "vaults",
        "wallet",
        "workspaces",
    ];
    const TYPES: &[&str] = &[
        "7z", "asc", "avi", "backup", "bak", "csv", "db", "db3", "dbx", "doc", "docm", "docx",
        "eml", "epub", "flac", "gpg", "gz", "heic", "jpeg", "jpg", "kdb", "kdbp", "kdbx", "kdbx4",
        "key", "keyfile", "keyx", "m3u", "m3u8", "mbox", "md", "mkv", "mov", "mp3", "mp4", "nfo",
        "odp", "ods", "odt", "opvault", "ost", "p12", "p7b", "p7c", "pdf", "pem", "pfx", "png",
        "ppk", "ppt", "pptx", "psafe", "psafe3", "psd", "pst", "pwm", "rar", "rtf", "sav", "save",
        "sql", "sqlite", "sqlite3", "svg", "svgz", "tar", "tsv", "txt", "wallet", "wav", "webp",
        "xls", "xlsm", "xlsx", "xspf", "xz", "zip",
    ];
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return true;
    };
    let lower = name.to_lowercase();
    NAMES.contains(&lower.as_str())
        || (!directory && lower.split('.').skip(1).any(|ext| TYPES.contains(&ext)))
}

pub fn inspect(p: PathBuf, category: &str, note: &str, movable: bool) -> Option<Item> {
    if crate::cancelled() || !plain(&p) {
        return None;
    }
    let m = fs::symlink_metadata(&p).ok()?;
    let retained = if m.is_dir() {
        crate::scope::retained_folder(&p)
    } else {
        None
    };
    let mut personal = false;
    let (bytes, partial, fingerprint) =
        if m.is_dir() && category == "Dossier" && note == EXACT_PROFILE {
            measure_with(&p, |relative, directory| {
                personal = personal || personal_marker(relative, directory);
            })
        } else if m.is_dir() {
            measure(&p)
        } else {
            (m.len(), false, 0)
        };
    let retained = retained.or(personal.then_some("Données personnelles possibles"));
    let name = p.file_name()?.to_str()?.to_owned();
    let path = p.to_str()?.to_owned();
    Some(Item {
        id: path.clone(),
        name,
        path,
        category: category.into(),
        bytes,
        partial,
        movable: movable && !partial && retained.is_none(),
        modified: m.last_write_time() ^ fingerprint,
        note: retained.unwrap_or(note).into(),
        date: String::new(),
        digest: String::new(),
        reviewed: false,
        system_bin: false,
        safety: None,
    })
}
fn valid_folder(p: &Path) -> bool {
    let Some(parent) = p.parent() else {
        return false;
    };
    [envpath("LOCALAPPDATA"), envpath("APPDATA")].contains(&parent.to_owned())
        && p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(allowed_name)
}
const TEMP_TYPES: [&str; 6] = ["tmp", "temp", "log", "dmp", "old", "bak"];
fn supported_extension(p: &Path) -> bool {
    p.extension()
        .is_some_and(|s| TEMP_TYPES.iter().any(|e| s.eq_ignore_ascii_case(e)))
}
fn old_temp(p: &Path, days: u64) -> bool {
    if p.parent() != Some(std::env::temp_dir().as_path()) {
        return false;
    }
    if !supported_extension(p) {
        return false;
    }
    let Ok(meta) = fs::symlink_metadata(p) else {
        return false;
    };
    meta.is_file()
        && meta.file_attributes() & (0x400 | 4 | 1) == 0
        && meta
            .accessed()
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age.as_secs() >= 86400)
        && meta
            .modified()
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age.as_secs() >= days * 86400)
}
pub fn temps(days: u64, types: Option<&[String]>) -> Res<Vec<Item>> {
    if types.is_some_and(|list| {
        list.is_empty() || list.iter().any(|t| !TEMP_TYPES.contains(&t.as_str()))
    }) {
        return Err("Types de fichiers incorrects.".into());
    }
    if !matches!(days, 7 | 30 | 90) {
        return Err("Ancienneté incorrecte.".into());
    }
    let mut found = vec![];
    for e in fs::read_dir(std::env::temp_dir())
        .map_err(|e| e.to_string())?
        .flatten()
    {
        if crate::cancelled() {
            break;
        }
        let path = e.path();
        if types.is_some_and(|list| {
            !list.iter().any(|t| {
                path.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case(t))
            })
        }) {
            continue;
        }
        if old_temp(&path, days) {
            if let Some(v) = inspect(
                e.path(),
                "Temporaire",
                &format!("Fichier temporaire · au moins {days} jours"),
                true,
            ) {
                found.push(v)
            }
        }
    }
    found.sort_by_key(|x| std::cmp::Reverse(x.bytes));
    Ok(found)
}
fn add_key(items: &mut Vec<Item>, root: HKEY, prefix: &str, sub: &str, view: u32) {
    let Ok(k) = RegKey::predef(root).open_subkey_with_flags(sub, KEY_READ | view) else {
        return;
    };
    let n = k.query_info().map(|x| x.values).unwrap_or_default();
    record_key(items, prefix, sub, n);
}
fn record_key(items: &mut Vec<Item>, prefix: &str, sub: &str, n: u32) {
    let path = format!(r"{prefix}\{sub}");
    if !items.iter().any(|x| x.path.eq_ignore_ascii_case(&path)) {
        items.push(Item {
            id: path.clone(),
            name: sub.rsplit('\\').next().unwrap_or("").into(),
            path,
            category: "Registre".into(),
            bytes: 0,
            partial: false,
            movable: false,
            modified: 0,
            note: format!("{n} valeur{} · lecture seule", if n > 1 { "s" } else { "" }),
            date: String::new(),
            digest: String::new(),
            reviewed: false,
            system_bin: false,
            safety: None,
        })
    }
}

// Probe only a direct child. Do not enumerate a profile, follow a junction,
// measure game data, or infer ownership from a display name.
fn profile_hint(out: &mut Vec<Item>, path: PathBuf) {
    profile_hint_if(out, path, local_directory);
}

pub(crate) fn local_directory(path: &Path) -> bool {
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
        FILE_ATTRIBUTE_RECALL_ON_OPEN, FILE_ATTRIBUTE_REPARSE_POINT,
    };
    const SKIP: u32 = FILE_ATTRIBUTE_REPARSE_POINT
        | FILE_ATTRIBUTE_OFFLINE
        | FILE_ATTRIBUTE_RECALL_ON_OPEN
        | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;
    path.ancestors()
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .all(|p| {
            fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && m.file_attributes() & SKIP == 0)
        })
}

fn profile_hint_if(out: &mut Vec<Item>, path: PathBuf, exists: impl FnOnce(&Path) -> bool) {
    let (Some(location), Some(name)) = (path.to_str(), path.file_name().and_then(|n| n.to_str()))
    else {
        return;
    };
    if crate::cancelled()
        || !crate::fingerprint::valid_path(&path)
        || out
            .iter()
            .any(|i| i.path.trim_end_matches('\\').eq_ignore_ascii_case(location))
        || !exists(&path)
    {
        return;
    }
    out.push(Item {
        id: location.into(),
        name: name.into(),
        path: location.into(),
        category: "Emplacement".into(),
        bytes: 0,
        partial: false,
        movable: false,
        modified: 0,
        note: "Nom dérivé ou données partagées · lecture seule".into(),
        date: String::new(),
        digest: String::new(),
        reviewed: false,
        system_bin: false,
        safety: None,
    });
}

// No linguistic matching, accent folding or Unicode normalization. An API
// failure must suppress the hint or veto the move on a possible conflict.
pub(crate) fn same_windows_name(a: &str, b: &str) -> Option<bool> {
    use windows_sys::Win32::Globalization::{
        CompareStringOrdinal, CSTR_EQUAL, CSTR_GREATER_THAN, CSTR_LESS_THAN,
    };
    if a.is_empty() || b.is_empty() || (a.is_ascii() && b.is_ascii()) {
        return Some(a.eq_ignore_ascii_case(b));
    }
    let left: Vec<_> = a.encode_utf16().collect();
    let right: Vec<_> = b.encode_utf16().collect();
    let lengths = (
        i32::try_from(left.len()).ok()?,
        i32::try_from(right.len()).ok()?,
    );
    // SAFETY: both UTF-16 buffers live for the call, with explicit element counts.
    match unsafe { CompareStringOrdinal(left.as_ptr(), lengths.0, right.as_ptr(), lengths.1, 1) } {
        CSTR_EQUAL => Some(true),
        CSTR_LESS_THAN | CSTR_GREATER_THAN => Some(false),
        _ => None,
    }
}

// Called only for a receipt-backed deep scan. Probe one child, never enumerate
// Temp or measure its contents. A matching name cannot authorize quarantine.
pub(crate) fn temp_product_hint(out: &mut Vec<Item>, app: &App, current: &[App]) {
    let name = app.name.trim();
    let install = Path::new(app.location.trim_end_matches('\\'));
    let conflicts = |other: &str| same_windows_name(name, other) != Some(false);
    if !crate::scope::profile_product(name)
        || conflicts(app.publisher.trim())
        || !crate::fingerprint::valid_path(install)
        || install
            .file_name()
            .and_then(|leaf| leaf.to_str())
            .and_then(|leaf| same_windows_name(name, leaf))
            != Some(true)
    {
        return;
    }
    let root = std::env::temp_dir();
    let candidate = root.join(name);
    // GetTempPath can return a trailing separator. Validate the complete
    // path (including all parent components) in profile_hint.
    if root.file_name().is_none() || candidate.parent() != Some(root.as_path()) {
        return;
    }
    let lower = PathBuf::from(candidate.to_string_lossy().to_lowercase());
    if current.iter().any(|peer| {
        let path = PathBuf::from(peer.location.trim().trim_matches('"').to_lowercase());
        conflicts(crate::scope::basic_name(&peer.name))
            || crate::scope::versioned_profile(&peer.name).is_some_and(conflicts)
            || conflicts(peer.publisher.trim())
            || (!path.as_os_str().is_empty()
                && (lower.starts_with(&path) || path.starts_with(&lower)))
    }) {
        return;
    }
    let index = out.len();
    profile_hint(out, candidate);
    if let Some(row) = out.get_mut(index) {
        row.note = "Dossier temporaire · nom exact · lecture seule".into();
    }
}

fn profile_hints(out: &mut Vec<Item>, display: &str, deep: bool) {
    if !allowed_name(display) {
        return;
    }
    let product = if let Some(name) = crate::scope::versioned_profile(display) {
        for root in ["APPDATA", "LOCALAPPDATA"] {
            profile_hint(out, envpath(root).join(name));
        }
        name
    } else {
        display
    };
    if deep && crate::scope::profile_product(product) {
        // No guessed slug, publisher, installation leaf or arbitrary sibling.
        let label = product.to_ascii_lowercase();
        let updater = format!("{label}-updater");
        if !label.ends_with("-updater") && allowed_name(&updater) {
            profile_hint(out, envpath("LOCALAPPDATA").join(updater));
        }
    }
}

pub fn leftovers(a: &App, manual: bool, deep: bool) -> Res<Vec<Item>> {
    let mut out = vec![];
    let exact = a.name.trim();
    if manual && !allowed_name(exact) {
        return Err("Choisissez un nom de dossier précis (3 caractères minimum).".into());
    }
    let mut names = vec![exact.to_owned()];
    if !manual {
        if deep {
            publisher::extend(&mut out, a);
        }
        let short = exact.split(" (").next().unwrap_or(exact).trim();
        if short != exact && short.len() >= 4 {
            names.push(short.to_owned())
        }
        if a.kind == "Store" && allowed_name(&a.family) {
            if let Some(it) = inspect(
                envpath("LOCALAPPDATA").join("Packages").join(&a.family),
                "Store",
                "Données du paquet · lecture seule",
                false,
            ) {
                out.push(it)
            }
        }
        let loc = Path::new(&a.location);
        if local(loc)
            && loc.components().count() >= 3
            && !out.iter().any(|row| {
                row.path
                    .eq_ignore_ascii_case(a.location.trim_end_matches('\\'))
            })
            && loc.is_dir()
            && !loc.starts_with(envpath("WINDIR"))
        {
            if let Some(it) = inspect(
                loc.to_owned(),
                "Installation",
                "Emplacement déclaré · lecture seule",
                false,
            ) {
                out.push(it)
            }
        }
    }
    if deep {
        let short = crate::scope::basic_name(exact);
        let location = Path::new(&a.location);
        let leaf = if local(location) && location.components().count() >= 3 {
            location
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default()
        } else {
            ""
        };
        for extra in [short, leaf] {
            if extra.chars().count() >= 5
                && allowed_name(extra)
                && !names.iter().any(|n| n.eq_ignore_ascii_case(extra))
            {
                names.push(extra.to_owned());
            }
        }
    }
    for name in names.iter().filter(|n| allowed_name(n)) {
        for folder in ["APPDATA", "LOCALAPPDATA", "PROGRAMDATA"] {
            let p = envpath(folder).join(name);
            if out
                .iter()
                .any(|i| i.path.eq_ignore_ascii_case(&p.display().to_string()))
            {
                continue;
            }
            if p.is_dir() {
                let movable = name == exact && valid_folder(&p);
                if let Some(it) = inspect(
                    p,
                    "Dossier",
                    if movable {
                        EXACT_PROFILE
                    } else {
                        "Nom dérivé ou données partagées · lecture seule"
                    },
                    movable,
                ) {
                    out.push(it)
                }
            }
        }
        let mut keys = vec![format!(r"Software\{name}")];
        if allowed_name(&a.publisher) {
            keys.push(format!(r"Software\{}\{name}", a.publisher));
        }
        for sub in keys {
            add_key(&mut out, HKEY_CURRENT_USER, "HKCU", &sub, KEY_WOW64_64KEY);
            add_key(&mut out, HKEY_LOCAL_MACHINE, "HKLM", &sub, KEY_WOW64_64KEY);
            add_key(
                &mut out,
                HKEY_LOCAL_MACHINE,
                "HKLM",
                &sub.replacen("Software", r"Software\WOW6432Node", 1),
                KEY_WOW64_64KEY,
            );
        }
    }
    if a.kind != "Store" {
        profile_hints(&mut out, exact, deep);
    }
    if !manual {
        if let Some(folder) = crate::inventory::ReferenceTarget::product_folder_hint(a) {
            if let Some(leaf) = folder.file_name() {
                for root in ["APPDATA", "LOCALAPPDATA", "PROGRAMDATA"] {
                    profile_hint(&mut out, envpath(root).join(leaf));
                }
            }
            profile_hint(&mut out, folder);
        }
    }
    Ok(out)
}

pub fn vault() -> Res<PathBuf> {
    let d = data()?.join("Quarantaine");
    fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    if !plain(&d) {
        return Err("Emplacement non sûr.".into());
    }
    Ok(d)
}

// Each category has its own origin rules. An existing file or folder in the
// vault is not evidence that it may be moved to any other supported location.
fn permitted_origin(it: &Item, content: &Path) -> bool {
    let path = Path::new(&it.path);
    if !it.movable
        || it.system_bin
        || it.partial
        || !crate::fingerprint::valid_path(path)
        || path.file_name() != Some(std::ffi::OsStr::new(&it.name))
    {
        return false;
    }
    let Ok(meta) = fs::symlink_metadata(content) else {
        return false;
    };
    if meta.file_attributes() & 0x400 != 0 || !(meta.is_dir() || meta.is_file()) {
        return false;
    }
    if crate::residue::verified(it) {
        return crate::residue::validate(it, content);
    }
    match it.category.as_str() {
        "Dossier" => meta.is_dir() && valid_folder(path),
        "Temporaire" => {
            meta.is_file()
                && path.parent() == Some(std::env::temp_dir().as_path())
                && supported_extension(path)
        }
        crate::trace::CATEGORY => meta.is_file() && crate::trace::verify(it, content),
        crate::shortcuts::CATEGORY => meta.is_file() && crate::shortcuts::validate(it, content),
        _ => crate::scope::permitted(path, &it.category, meta.is_dir()),
    }
}

fn check_source(it: &Item) -> Res<()> {
    let p = Path::new(&it.path);
    if !plain(p) || !permitted_origin(it, p) || (it.category == "Temporaire" && !old_temp(p, 7)) {
        return Err("Emplacement protégé ou modifié.".into());
    }
    let fresh =
        inspect(p.to_owned(), &it.category, &it.note, true).ok_or("Fichier inaccessible.")?;
    if fresh.modified != it.modified || fresh.bytes != it.bytes || !fresh.movable {
        return Err("Le contenu a changé. Relancez l’analyse.".into());
    }
    Ok(())
}
const MAX_MANIFEST: usize = 65536;
pub fn hold(it: &Item) -> crate::ChangeResult {
    if it.system_bin || (it.reviewed && it.category != "Registre") {
        return Err("Emplacement protégé ou modifié.".into());
    }
    if let Some(reason) = crate::scope::retained_folder(Path::new(&it.path)) {
        return Err(reason.into());
    }
    let machine_folder = crate::machine_key::data::matches(it);
    if it.category != "Registre" && !machine_folder {
        check_source(it)?;
    }
    let mut saved = it.clone();
    crate::safety::seal_file(&mut saved)?;
    if it.category == "Programme local" {
        saved.digest = crate::fingerprint::program(Path::new(&it.path))?;
        check_source(it)?;
    }
    saved.id = stamp();
    saved.date = chrono::Local::now().format("%d/%m/%Y %H:%M").to_string();
    let original = if machine_folder {
        Some(
            crate::machine_key::data::Origin::open(&saved)
                .ok_or("Dossier modifié ou indisponible.")?,
        )
    } else {
        None
    };
    let dir = write_manifest(&saved).map_err(|error| {
        if crate::registry::tree::is_tree(&saved) || crate::registry::alias::is_alias(&saved) {
            "Sauvegarde impossible. La clé reste en place.".to_owned()
        } else {
            error
        }
    })?;
    if it.category == "Registre" || machine_folder {
        // A failed exchange may still need its recovery record.
        let result = pinned_exchange(&dir, &saved, false);
        if result.is_err()
            && (crate::machine_key::unchanged(&saved)
                || crate::registry::value::unchanged(&saved)
                || original
                    .as_ref()
                    .is_some_and(|source| source.still_at_source(&saved)))
        {
            retire_manifest(&dir, &saved);
        }
        return result;
    }
    // The destination is new. Reject cross-drive moves even for individual files.
    let src = Path::new(&it.path);
    let result = pinned_exchange(&dir, &saved, false);
    if result.is_err() && permitted_origin(&saved, src) && verify_saved_content(&saved, src).is_ok()
    {
        retire_manifest(&dir, &saved);
    }
    result
}

fn write_manifest(saved: &Item) -> Res<PathBuf> {
    let json = serde_json::to_vec_pretty(saved).map_err(|e| e.to_string())?;
    // Never move content if the vault reader would ignore its manifest.
    if json.len() > MAX_MANIFEST {
        return Err("Fiche de quarantaine trop volumineuse.".into());
    }
    let dir = vault()?.join(&saved.id);
    fs::create_dir(&dir).map_err(|e| e.to_string())?;
    use std::{io::Write, os::windows::fs::OpenOptionsExt};
    let mut manifest = fs::OpenOptions::new()
        .share_mode(windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ)
        .create_new(true)
        .write(true)
        .open(dir.join("origine.json"))
        .map_err(|e| e.to_string())?;
    manifest
        .write_all(&json)
        .and_then(|_| manifest.sync_all())
        .map_err(|e| e.to_string())?;
    drop(manifest);
    Ok(dir)
}

// Pin the synced receipt across the rename, including any Windows prompt.
fn pinned_exchange(dir: &Path, item: &Item, restore: bool) -> crate::ChangeResult {
    use std::io::Read;
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::*;

    let machine_folder = crate::machine_key::data::matches(item);
    const ERROR: &str = "Élément de quarantaine absent ou modifié.";
    let pin = |path: &Path, folder: bool| -> Res<fs::File> {
        let flags = FILE_FLAG_OPEN_NO_RECALL | FILE_FLAG_OPEN_REPARSE_POINT;
        let file = fs::File::options()
            .read(true)
            // Windows must be able to open the destination directory to add
            // the payload. Still deny delete sharing on both handles.
            .share_mode(if folder {
                FILE_SHARE_READ | FILE_SHARE_WRITE
            } else {
                FILE_SHARE_READ
            })
            .custom_flags(if folder {
                flags | FILE_FLAG_BACKUP_SEMANTICS
            } else {
                flags
            })
            .open(path)
            .map_err(|_| ERROR)?;
        if !plain(path) || file.metadata().map_err(|_| ERROR)?.is_dir() != folder {
            return Err(ERROR.into());
        }
        Ok(file)
    };
    let _folder = pin(dir, true)?;
    let path = dir.join("origine.json");
    let file = pin(&path, false)?;
    let expected = serde_json::to_vec_pretty(item).map_err(|_| ERROR)?;
    let mut actual = Vec::new();
    (&file)
        .take((MAX_MANIFEST + 1) as u64)
        .read_to_end(&mut actual)
        .map_err(|_| ERROR)?;
    if expected.len() > MAX_MANIFEST || actual != expected {
        return Err(ERROR.into());
    }
    #[cfg(test)]
    crate::safety::checkpoint("receipt");
    crate::safety::check(item)?;
    if machine_folder {
        crate::machine_key::data::exchange(item, restore)?;
    } else if item.category == "Registre" {
        crate::registry::exchange(item, restore)?;
    } else {
        let path = Path::new(&item.path);
        let held = dir.join("contenu");
        if restore {
            move_content(item, &held, path)?
        } else {
            move_content(item, path, &held)?
        }
    }
    if !restore && get_saved(dir).as_ref() != Some(item) {
        return Err(ERROR.into());
    }
    Ok(())
}

// Best effort only. Never scan for old receipts or undo a successful restore.
// The handles prevent replacement while we check the exact files being retired.
fn retire_manifest(dir: &Path, it: &Item) {
    use std::io::Read;
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::*;

    fn open(path: &Path, directory: bool) -> Option<fs::File> {
        let flags = FILE_FLAG_OPEN_NO_RECALL | FILE_FLAG_OPEN_REPARSE_POINT;
        let file = fs::File::options()
            .access_mode(FILE_GENERIC_READ | DELETE)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(if directory {
                flags | FILE_FLAG_BACKUP_SEMANTICS
            } else {
                flags
            })
            .open(path)
            .ok()?;
        let meta = file.metadata().ok()?;
        let skip = FILE_ATTRIBUTE_REPARSE_POINT
            | FILE_ATTRIBUTE_OFFLINE
            | FILE_ATTRIBUTE_RECALL_ON_OPEN
            | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;
        (meta.is_dir() == directory && meta.file_attributes() & skip == 0).then_some(file)
    }

    fn retire(file: &fs::File) -> bool {
        let disposition = FILE_DISPOSITION_INFO { DeleteFile: true };
        // The borrowed handle and disposition remain alive for the call. Windows
        // rejects nonempty directories. No path-based or recursive fallback.
        unsafe {
            SetFileInformationByHandle(
                file.as_raw_handle(),
                FileDispositionInfo,
                std::ptr::from_ref(&disposition).cast(),
                size_of::<FILE_DISPOSITION_INFO>() as u32,
            ) != 0
        }
    }

    if dir.file_name().and_then(|s| s.to_str()) != Some(it.id.as_str())
        || !it.id.bytes().all(|c| c.is_ascii_digit() || c == b'-')
        || !vault().is_ok_and(|base| dir.parent() == Some(base.as_path()))
        || !plain(dir)
    {
        return;
    }
    let Some(folder) = open(dir, true) else {
        return;
    };
    let Some(file) = open(&dir.join("origine.json"), false) else {
        return;
    };
    let Ok(expected) = serde_json::to_vec_pretty(it) else {
        return;
    };
    let mut actual = Vec::new();
    if expected.len() > MAX_MANIFEST
        || (&file)
            .take((MAX_MANIFEST + 1) as u64)
            .read_to_end(&mut actual)
            .is_err()
        || actual != expected
    {
        return;
    }
    let Ok(mut entries) = fs::read_dir(dir) else {
        return;
    };
    if !matches!(entries.next(), Some(Ok(entry)) if entry.file_name() == "origine.json")
        || entries.next().is_some()
    {
        return;
    }
    drop(entries);
    if retire(&file) {
        drop(file);
        retire(&folder);
    }
}
fn move_content(item: &Item, src: &Path, dest: &Path) -> Res<()> {
    if item.category == "Dossier" && item.note == EXACT_PROFILE && src == Path::new(&item.path) {
        check_source(item)?;
    }
    // Recheck after the manifest has been flushed, including on restoration.
    if crate::residue::verified(item) && !crate::residue::validate(item, src) {
        return Err("Le contenu a changé. Relancez l’analyse.".into());
    }
    if item.category == crate::shortcuts::CATEGORY {
        crate::shortcuts::move_verified(item, src, dest)
    } else {
        let origin = Path::new(&item.path);
        let transient;
        let expected = match crate::safety::hash(item) {
            Some(hash) => hash,
            None if item.safety.is_none() && dest == origin => {
                transient = crate::fingerprint::seal(origin, src)?;
                &transient
            }
            None => return Err("Empreinte absente.".into()),
        };
        crate::fingerprint::move_checked(origin, src, dest, expected, || crate::safety::check(item))
    }
}

pub(crate) fn move_once(src: &Path, dest: &Path) -> Res<()> {
    use std::os::windows::ffi::OsStrExt;
    if src.components().next() != dest.components().next() {
        return Err("La quarantaine et le fichier doivent être sur le même lecteur.".into());
    }
    let a: Vec<_> = src.as_os_str().encode_wide().chain([0]).collect();
    let b: Vec<_> = dest.as_os_str().encode_wide().chain([0]).collect();
    if unsafe { windows_sys::Win32::Storage::FileSystem::MoveFileW(a.as_ptr(), b.as_ptr()) } == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(())
}
fn read_receipt(dir: &Path) -> Option<Item> {
    use std::io::Read;
    let path = dir.join("origine.json");
    if !plain(dir) || !plain(&path) {
        return None;
    }
    let file = fs::File::open(path).ok()?;
    let metadata = file.metadata().ok()?;
    if !metadata.is_file() || metadata.len() > MAX_MANIFEST as u64 {
        return None;
    }
    let mut json = Vec::new();
    file.take((MAX_MANIFEST + 1) as u64)
        .read_to_end(&mut json)
        .ok()?;
    if json.len() > MAX_MANIFEST {
        return None;
    }
    let item: Item = serde_json::from_slice(&json).ok()?;
    if item.system_bin
        || (item.reviewed && item.category != "Registre")
        || dir.file_name()?.to_str()? != item.id
        || !item.id.bytes().all(|x| x.is_ascii_digit() || x == b'-')
    {
        return None;
    }
    Some(item)
}
fn get_saved(dir: &Path) -> Option<Item> {
    let item = read_receipt(dir)?;
    if item.category == "Registre" {
        if !crate::registry::retained(&item) {
            return None;
        }
    } else if crate::machine_key::data::matches(&item) {
        if !crate::machine_key::data::retained(&item) {
            return None;
        }
    } else if !plain(&dir.join("contenu")) {
        return None;
    }
    Some(item)
}
pub fn saved() -> Res<Vec<Item>> {
    let mut items: Vec<_> = fs::read_dir(vault()?)
        .map_err(|e| e.to_string())?
        .flatten()
        .filter_map(|e| get_saved(&e.path()))
        .collect();
    items.sort_by(|a, b| b.id.cmp(&a.id));
    Ok(items)
}
// Include stranded payloads in the view only. Never infer a destination.
pub fn listed() -> Res<Vec<Item>> {
    let mut rows = Vec::new();
    for entry in fs::read_dir(vault()?).map_err(|e| e.to_string())?.flatten() {
        let dir = entry.path();
        if let Some(item) = get_saved(&dir) {
            rows.push(item);
            continue;
        }
        let Some(id) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !plain(&dir)
            || !id.bytes().all(|b| b.is_ascii_digit() || b == b'-')
            || (fs::symlink_metadata(dir.join("contenu")).is_err()
                && !read_receipt(&dir)
                    .is_some_and(|it| crate::registry::value::backup_present(&it)))
        {
            continue;
        }
        rows.push(Item {
            id: id.clone(),
            name: "Sauvegarde incomplète".into(),
            path: id,
            category: "Récupération".into(),
            bytes: 0,
            partial: true,
            movable: false,
            modified: 0,
            note: "Fiche absente ou illisible. Contenu conservé.".into(),
            date: String::new(),
            digest: String::new(),
            reviewed: false,
            system_bin: false,
            safety: None,
        });
    }
    rows.sort_by(|a, b| b.id.cmp(&a.id));
    Ok(rows)
}

pub fn restore(it: &Item) -> crate::ChangeResult {
    let dir = vault()?.join(&it.id);
    if get_saved(&dir).as_ref() != Some(it) {
        return Err("Élément de quarantaine absent ou modifié.".into());
    }
    if it.category == "Registre" || crate::machine_key::data::matches(it) {
        pinned_exchange(&dir, it, true)?;
        retire_manifest(&dir, it);
        return Ok(());
    }
    let src = dir.join("contenu");
    let p = Path::new(&it.path);
    if !permitted_origin(it, &src) {
        return Err("Destination non autorisée.".into());
    }
    if !p.parent().is_some_and(plain)
        || !matches!(fs::symlink_metadata(p), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
    {
        return Err("Destination occupée ou modifiée. Aucun remplacement.".into());
    }
    verify_saved_content(it, &src)?;
    pinned_exchange(&dir, it, true)?;
    retire_manifest(&dir, it);
    Ok(())
}
// The only rule deciding what may be erased. The view and the command share it.
pub fn purge_block(it: &Item) -> Option<&'static str> {
    // Older versions could quarantine such folders. Leave restoration available.
    if crate::scope::retained_folder(Path::new(&it.path)).is_some() {
        return Some("Dossier protégé. Seule la restauration est disponible.");
    }
    if crate::machine_key::data::matches(it) {
        return Some("Ce dossier peut uniquement être restauré.");
    }
    if it.category == "Registre" {
        return Some("Les clés peuvent uniquement être restaurées.");
    }
    if !it.movable || it.system_bin || it.category == crate::shortcuts::CATEGORY {
        return Some("Élément non admissible ou modifié.");
    }
    if crate::safety::legacy(it)
        || (crate::safety::hash(it).is_none() && it.category != "Programme local")
    {
        return Some("Ancienne quarantaine sans empreinte. Seule la restauration est disponible.");
    }
    None
}
fn prepare_purge(it: &Item) -> Res<PathBuf> {
    if let Some(reason) = purge_block(it) {
        return Err(reason.into());
    }
    let dir = vault()?.join(&it.id);
    if get_saved(&dir).as_ref() != Some(it) || !permitted_origin(it, &dir.join("contenu")) {
        return Err("Élément non admissible ou modifié.".into());
    }
    let mut entries = fs::read_dir(&dir).map_err(|e| e.to_string())?;
    let mut expected = ["origine.json", "contenu"]
        .into_iter()
        .collect::<std::collections::HashSet<_>>();
    if !entries.all(|entry| {
        entry.is_ok_and(|e| e.file_name().to_str().is_some_and(|s| expected.remove(s)))
    }) || !expected.is_empty()
    {
        return Err("Le dossier de quarantaine a changé.".into());
    }
    verify_saved_content(it, &dir.join("contenu"))?;
    Ok(dir)
}
fn verify_saved_content(it: &Item, src: &Path) -> Res<()> {
    let actual = inspect(src.to_owned(), &it.category, "", false).ok_or("Contenu inaccessible.")?;
    if actual.partial
        || crate::safety::hash(it).is_some_and(|expected| {
            !crate::fingerprint::seal(Path::new(&it.path), src).is_ok_and(|hash| hash == expected)
        })
        || actual.bytes != it.bytes
        || actual.modified != it.modified
        || (it.category == "Programme local"
            && !it.digest.is_empty()
            && crate::fingerprint::program(src)? != it.digest)
    {
        return Err(
            "Le contenu a changé depuis sa mise en quarantaine. Contrôlez le dossier.".into(),
        );
    }
    Ok(())
}
const PURGING: &str = "purge-";
/// Erases one verified vault entry for good. The rename comes first, so a
/// partly erased entry can never be offered for restoration.
pub fn purge(it: &Item) -> Res<()> {
    let dir = prepare_purge(it)?;
    let doomed = vault()?.join(format!("{PURGING}{}", it.id));
    move_once(&dir, &doomed)
        .map_err(|_| "Suppression impossible. L’élément reste en quarantaine.")?;
    // Unlinks reparse points without following them.
    fs::remove_dir_all(&doomed)
        .map_err(|_| "Suppression incomplète. Rouvrez Récupération pour la terminer.".into())
}
/// Finishes erasures the user already approved. Nothing else uses this prefix.
pub fn finish_purges() {
    let Ok(entries) = vault().and_then(|d| fs::read_dir(d).map_err(|e| e.to_string())) else {
        return;
    };
    for entry in entries.flatten() {
        let approved = entry
            .file_name()
            .to_str()
            .and_then(|name| name.strip_prefix(PURGING))
            .is_some_and(|id| {
                !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit() || b == b'-')
            });
        if approved && plain(&entry.path()) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}
pub fn vault_folder() -> Res<String> {
    Ok(vault()?.display().to_string())
}

/// Exports only keys from the last scan. Never runs the exported file or imports it.
pub fn export_key(it: &Item) -> Res<String> {
    use std::{os::windows::process::CommandExt, process::Command};
    if crate::registry::value::matches(it)
        || it.category != "Registre"
        || !(it.path.starts_with(r"HKCU\Software\") || it.path.starts_with(r"HKLM\Software\"))
    {
        return Err("Clé indisponible.".into());
    }
    let lang = crate::i18n::Lang::current();
    let Some(file) = rfd::FileDialog::new()
        .set_title(lang.text("Sauvegarder la clé de registre", "Back up the registry key"))
        .add_filter(lang.text("Registre", "Registry"), &["reg"])
        .set_file_name(lang.text("Sauvegarde-Plume.reg", "Plume-Backup.reg"))
        .save_file()
    else {
        return Ok(String::new());
    };
    if file.exists()
        || file
            .extension()
            .is_none_or(|v| !v.eq_ignore_ascii_case("reg"))
        || !local(&file)
    {
        return Err("Choisissez un nouveau fichier .reg sur un disque local.".into());
    }
    let status = Command::new(crate::native::system().join("reg.exe"))
        .creation_flags(0x08000000)
        .arg("export")
        .arg(&it.path)
        .arg(&file)
        .arg("/reg:64")
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    if !status.status.success() {
        return Err("Windows n’a pas pu exporter la clé.".into());
    }
    Ok("Clé sauvegardée.".into())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn temporary_names_preserve_accents_and_require_complete_ordinal_matches() {
        let title = "Éditeur Lumière";
        assert_eq!(same_windows_name(title, "éditeur LUMIÈRE"), Some(true));
        for other in [
            "Editeur Lumiere",
            "Éditeur Lumiere",
            "E\u{301}diteur Lumière",
            "Éditeur",
            "Éditeur Lumière Beta",
            "",
        ] {
            assert_eq!(same_windows_name(title, other), Some(false), "{other}");
        }
    }

    #[test]
    fn deny_broad_or_unsafe() {
        for n in [
            "..",
            "Windows",
            "a/b",
            "Microsoft",
            "ProgramData",
            r"..\user",
            "AppData",
            "Plume",
            "Temp",
            "*",
            "Desktop",
            "Packages",
            "ab",
        ] {
            assert!(!allowed_name(n), "{n}")
        }
        assert!(allowed_name("My Editor"));
    }
    #[test]
    fn disallow_cross_drive_moves() {
        let msg = move_once(
            Path::new(r"C:\PlumeFakeA\missing.tmp"),
            Path::new(r"Z:\PlumeFakeB\saved"),
        )
        .unwrap_err();
        assert!(msg.contains("même lecteur"));
    }
    #[test]
    fn no_shared_folder() {
        assert!(!valid_folder(Path::new(r"C:\Program Files\plume")));
        assert!(!valid_folder(&envpath("APPDATA").join("Microsoft")));
        assert!(valid_folder(&envpath("APPDATA").join("TestPlume123")));
    }
    // Keep every test in a separate process with its own profile, Temp and vault.
    fn isolated_profile() -> Option<PathBuf> {
        const MARK: &str = "PLUME_TEST_FIXTURE";
        let qa = std::env::current_dir().unwrap().join("target").join("qa");
        if std::env::var_os(MARK).is_none() {
            fs::create_dir_all(&qa).unwrap();
            assert!(plain(&qa));
            let root = qa.join(stamp());
            fs::create_dir(&root).unwrap();
            let roaming = root.join("Roaming");
            let local = root.join("Local");
            fs::create_dir(&roaming).unwrap();
            fs::create_dir(&local).unwrap();
            let r = std::process::Command::new(std::env::current_exe().unwrap())
                .env(MARK, &root)
                .env("TEMP", &root)
                .env("TMP", &root)
                .env("APPDATA", roaming)
                .env("LOCALAPPDATA", local)
                .env("USERPROFILE", root.join("User"))
                .env("PUBLIC", root.join("Public"))
                .env("PROGRAMDATA", root.join("ProgramData"))
                .env("ProgramFiles", root.join("ProgramFiles"))
                .env("ProgramFiles(x86)", root.join("ProgramFiles32"))
                .args([
                    "--exact",
                    std::thread::current().name().unwrap(),
                    "--nocapture",
                ])
                .status()
                .unwrap();
            assert!(r.success());
            return None;
        }
        let parent = envpath(MARK);
        assert_eq!(parent.parent(), Some(qa.as_path()));
        assert!(plain(&parent));
        assert_eq!(envpath("APPDATA"), parent.join("Roaming"));
        assert_eq!(envpath("LOCALAPPDATA"), parent.join("Local"));
        assert_eq!(std::env::temp_dir(), parent);
        Some(parent)
    }

    #[test]
    fn profile_hints_are_exact_read_only_and_cannot_be_promoted() {
        let Some(_root) = isolated_profile() else {
            return;
        };
        let roaming = envpath("APPDATA");
        let local = envpath("LOCALAPPDATA");
        for dir in [
            roaming.join("PolarisNotes"),
            local.join("polarisnotes-updater"),
            roaming.join("polarisnotes-updater"),
            local.join("polarisnotes-updater-old"),
            local.join("Overwolf"),
            local.join("Games"),
            envpath("PROGRAMDATA").join("PolarisNotes"),
        ] {
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("fixture.bin"), b"keep").unwrap();
        }
        let app = App {
            name: "PolarisNotes 3.12.4-127".into(),
            ..App::default()
        };
        let mut rows = vec![];
        profile_hints(&mut rows, &app.name, false);
        assert_eq!(rows.len(), 1);
        assert_eq!(Path::new(&rows[0].path), roaming.join("PolarisNotes"));
        profile_hints(&mut rows, &app.name, true);
        profile_hints(&mut rows, "PolarisNotes", true);
        assert_eq!(rows.len(), 2);
        assert_eq!(Path::new(&rows[1].path), local.join("polarisnotes-updater"));
        crate::scope::extend(&mut rows, &app, "force", &[]);
        assert_eq!(rows.len(), 2);
        for mut row in rows {
            assert!(!row.movable && row.note.contains("lecture seule"));
            assert_eq!(row.bytes, 0);
            row.movable = true;
            assert!(!permitted_origin(&row, Path::new(&row.path)));
            assert!(check_source(&row).is_err());
        }
        let mut explicit = inspect(roaming.join("PolarisNotes"), "Dossier", "", true).unwrap();
        assert!(explicit.movable);
        crate::scope::protect_shared(std::slice::from_mut(&mut explicit), &[&app]);
        assert!(!explicit.movable);
    }

    #[test]
    #[ignore = "Reads direct directory metadata for a versioned test name on the current profile"]
    fn live_profile_hints() {
        let mut rows = vec![];
        let display = std::env::var("PLUME_QA_DISPLAY_NAME").unwrap();
        assert!(crate::scope::versioned_profile(&display).is_some());
        profile_hints(&mut rows, &display, false);
        let profiles = rows.len();
        profile_hints(&mut rows, &display, true);
        assert!(profiles <= 2 && rows.len() <= profiles + 1);
        assert!(rows
            .iter()
            .all(|i| !i.movable && i.category == "Emplacement"));
        eprintln!("profiles={profiles}, updater={}", rows.len() > profiles);
    }

    #[test]
    fn vendor_folders_cannot_be_promoted_or_held_by_a_forged_selection() {
        let Some(_root) = isolated_profile() else {
            return;
        };
        for (dir, category) in [
            (envpath("LOCALAPPDATA").join("McAfee"), "Dossier"),
            (envpath("APPDATA").join("Autodesk"), "Dossier"),
            (
                envpath("LOCALAPPDATA").join(r"Programs\Autodesk Material Library 2023"),
                "Programme local",
            ),
            (
                envpath("LOCALAPPDATA").join(r"Programs\McAfee LiveSafe"),
                "Programme local",
            ),
        ] {
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("data.bin"), b"keep").unwrap();
            let mut item = inspect(dir.clone(), category, "", true).unwrap();
            assert!(!item.movable && item.note.contains("lecture seule"));
            let app = App {
                name: item.name.clone(),
                location: item.path.clone(),
                kind: "EXE".into(),
                ..App::default()
            };
            if category == "Programme local" {
                let mut rows = vec![inspect(dir.clone(), "Installation", "", false).unwrap()];
                crate::scope::extend(&mut rows, &app, "force", &[]);
                assert!(rows.iter().all(|row| !row.movable));
            }
            item.movable = true;
            item.note.clear();
            assert!(crate::scope::recheck(&[&item], &app, &[]).is_err());
            assert!(check_source(&item).is_err());
            assert!(hold(&item).is_err());
            item.name = "Autre".into();
            item.category = "Dossier".into();
            assert!(hold(&item).is_err());
            assert_eq!(fs::read(dir.join("data.bin")).unwrap(), b"keep");
        }
        assert!(saved().unwrap().is_empty());
    }

    #[test]
    fn protected_folders_in_legacy_quarantine_can_still_be_restored() {
        let Some(_root) = isolated_profile() else {
            return;
        };
        for (original, category) in [
            (envpath("LOCALAPPDATA").join("McAfee"), "Dossier"),
            (
                envpath("LOCALAPPDATA").join(r"Programs\Autodesk Material Library 2023"),
                "Programme local",
            ),
        ] {
            fs::create_dir_all(original.parent().unwrap()).unwrap();
            let id = stamp();
            let dir = vault().unwrap().join(&id);
            let content = dir.join("contenu");
            fs::create_dir_all(&content).unwrap();
            fs::write(content.join("data.bin"), b"keep").unwrap();
            let mut item = inspect(content.clone(), category, "", true).unwrap();
            item.id = id;
            item.path = original.display().to_string();
            item.name = original.file_name().unwrap().to_str().unwrap().into();
            if category == "Programme local" {
                item.digest = crate::fingerprint::program(&content).unwrap();
            }
            fs::write(
                dir.join("origine.json"),
                serde_json::to_vec_pretty(&item).unwrap(),
            )
            .unwrap();
            assert!(prepare_purge(&item).is_err());
            restore(&item).unwrap();
            assert_eq!(fs::read(original.join("data.bin")).unwrap(), b"keep");
        }
    }

    #[test]
    fn fresh_nested_folders_measure_the_same_twice() {
        let root = std::env::current_dir()
            .unwrap()
            .join("target")
            .join("qa")
            .join(format!("fresh-{}", stamp()));
        for round in 0..40 {
            let dir = root.join(round.to_string());
            let deep = dir.join("one").join("two");
            fs::create_dir_all(&deep).unwrap();
            fs::write(deep.join("data.bin"), b"fixture").unwrap();
            let first = measure(&dir);
            drop(fs::File::open(deep.join("data.bin")).unwrap());
            assert_eq!(first, measure(&dir), "round {round}");
        }
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn purge_erases_only_the_chosen_entry_and_finishes_interrupted_ones() {
        use std::os::windows::fs::OpenOptionsExt;
        let Some(root) = isolated_profile() else {
            return;
        };
        let hold_folder = |name: &str| {
            let dir = envpath("APPDATA").join(name);
            // Deeper than MAX_PATH once inside the vault.
            let deep = dir.join("d".repeat(60)).join("e".repeat(60));
            fs::create_dir_all(&deep).unwrap();
            fs::write(deep.join("data.bin"), name).unwrap();
            let locked = dir.join("readonly.bin");
            fs::write(&locked, b"fixture").unwrap();
            let mut access = fs::metadata(&locked).unwrap().permissions();
            access.set_readonly(true);
            fs::set_permissions(&locked, access).unwrap();
            hold(&inspect(dir.clone(), "Dossier", "", true).unwrap()).unwrap();
            assert!(!dir.exists());
            let path = dir.display().to_string();
            saved()
                .unwrap()
                .into_iter()
                .find(|r| r.path == path)
                .unwrap()
        };
        let base = vault().unwrap();
        let keep = hold_folder("KeepFixture");
        let gone = hold_folder("PurgeFixture");
        assert!(purge_block(&gone).is_none());
        purge(&gone).unwrap();
        assert!(!base.join(&gone.id).exists());
        assert_eq!(saved().unwrap(), std::slice::from_ref(&keep));
        assert_eq!(fs::read_dir(&base).unwrap().count(), 1);
        assert!(purge(&gone).is_err() && restore(&gone).is_err());

        // A file in use stops the erasure before anything is lost.
        let busy = hold_folder("BusyFixture");
        let file = base.join(&busy.id).join(r"contenu\readonly.bin");
        let lock = fs::File::options()
            .read(true)
            .share_mode(windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ)
            .open(&file)
            .unwrap();
        assert!(purge(&busy).is_err());
        assert!(saved().unwrap().contains(&busy));
        drop(lock);

        // An interrupted erasure is never listed. Unknown names stay untouched.
        fs::rename(
            base.join(&busy.id),
            base.join(format!("{PURGING}{}", busy.id)),
        )
        .unwrap();
        let unknown = base.join("purge-notes");
        fs::create_dir(&unknown).unwrap();
        assert_eq!(listed().unwrap(), std::slice::from_ref(&keep));
        finish_purges();
        assert!(!base.join(format!("{PURGING}{}", busy.id)).exists());
        assert!(unknown.is_dir());
        restore(&keep).unwrap();
        assert!(envpath("APPDATA").join("KeepFixture").is_dir());
        assert!(root.is_dir());
    }

    #[test]
    fn purge_rule_keeps_registry_shortcuts_and_unverified_entries() {
        let base = Item {
            category: "Dossier".into(),
            path: r"C:\PlumeLab\Roaming\Aster Reader".into(),
            name: "Aster Reader".into(),
            movable: true,
            safety: Some(crate::safety::Proof {
                hash: "a".repeat(64),
                ..Default::default()
            }),
            ..inspect(
                crate::isolated::fixture_dir().join("Cargo.toml"),
                "Dossier",
                "",
                true,
            )
            .unwrap()
        };
        assert!(purge_block(&base).is_none());
        for blocked in [
            Item {
                category: "Registre".into(),
                ..base.clone()
            },
            Item {
                category: crate::shortcuts::CATEGORY.into(),
                ..base.clone()
            },
            Item {
                path: r"C:\PlumeLab\Roaming\Autodesk".into(),
                ..base.clone()
            },
            Item {
                safety: None,
                ..base.clone()
            },
            Item {
                safety: Some(Default::default()),
                ..base.clone()
            },
            Item {
                movable: false,
                ..base.clone()
            },
            Item {
                system_bin: true,
                ..base.clone()
            },
        ] {
            assert!(purge_block(&blocked).is_some());
        }
    }

    #[test]
    fn refuses_missing_or_added_content_before_restore() {
        let Some(root) = isolated_profile() else {
            return;
        };
        for (dir, category) in [
            (envpath("APPDATA").join("StudioFixture"), "Dossier"),
            (
                envpath("LOCALAPPDATA").join(r"Google\Chrome\User Data\Default\Cache"),
                "Cache web",
            ),
            (
                envpath("LOCALAPPDATA").join(r"Programs\EditorFixture"),
                "Programme local",
            ),
        ] {
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("data.bin"), b"original").unwrap();
            let it = inspect(dir.clone(), category, "", true).unwrap();
            hold(&it).unwrap();
            let item = saved()
                .unwrap()
                .into_iter()
                .find(|r| r.path == it.path)
                .unwrap();
            let content = vault().unwrap().join(&item.id).join("contenu");
            let missing = root.join(&item.id);
            fs::rename(content.join("data.bin"), &missing).unwrap();
            assert!(prepare_purge(&item).is_err());
            assert!(restore(&item).is_err(), "missing: {category}");
            fs::rename(&missing, content.join("data.bin")).unwrap();
            fs::write(content.join("extra.bin"), b"extra").unwrap();
            assert!(prepare_purge(&item).is_err());
            assert!(restore(&item).is_err(), "added: {category}");
            assert!(content.join("extra.bin").is_file() && !dir.exists());
        }
    }

    #[test]
    fn rejects_inconsistent_and_incomplete_manifests() {
        let Some(root) = isolated_profile() else {
            return;
        };
        let dir = envpath("LOCALAPPDATA").join(r"Google\Chrome\User Data\Default\Cache");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("data.bin"), b"original").unwrap();
        let app = inspect(dir.clone(), "Cache web", "", true).unwrap();
        let oversized = Item {
            note: "x".repeat(MAX_MANIFEST),
            ..app.clone()
        };
        assert!(hold(&oversized).is_err());
        assert!(dir.join("data.bin").exists() && saved().unwrap().is_empty());
        hold(&app).unwrap();
        let item = saved().unwrap().pop().unwrap();
        let held = vault().unwrap().join(&item.id);
        let manifest = held.join("origine.json");
        let json = fs::read(&manifest).unwrap();
        fs::rename(&manifest, root.join("backup.json")).unwrap();
        assert!(saved().unwrap().is_empty());
        assert!(restore(&item).is_err());
        fs::write(&manifest, b"{").unwrap();
        assert!(saved().unwrap().is_empty());
        assert!(prepare_purge(&item).is_err());
        let mut oversized = json.clone();
        oversized.resize(MAX_MANIFEST + 1, b' ');
        fs::write(&manifest, oversized).unwrap();
        assert!(saved().unwrap().is_empty());
        let other = envpath("APPDATA").join("EditorFixture");
        let tampered = Item {
            name: "EditorFixture".into(),
            path: other.display().to_string(),
            ..item.clone()
        };
        fs::write(&manifest, serde_json::to_vec(&tampered).unwrap()).unwrap();
        assert!(restore(&tampered).is_err());
        assert!(prepare_purge(&tampered).is_err());
        assert!(!other.exists());
        fs::write(&manifest, json).unwrap();
        let content = held.join("contenu");
        fs::rename(&content, root.join("aside")).unwrap();
        assert!(saved().unwrap().is_empty());
        assert!(restore(&item).is_err());
        fs::rename(root.join("aside"), &content).unwrap();
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("new.bin"), b"new").unwrap();
        assert!(restore(&item).is_err());
        assert_eq!(fs::read(dir.join("new.bin")).unwrap(), b"new");
        fs::rename(&dir, root.join("existing")).unwrap();
        restore(&item).unwrap();
        assert_eq!(fs::read(dir.join("data.bin")).unwrap(), b"original");
    }

    #[test]
    fn rejects_changed_shortcut_and_mismatched_destination_type() {
        let Some(root) = isolated_profile() else {
            return;
        };
        let recent = envpath("APPDATA").join(r"Microsoft\Office\Recent");
        fs::create_dir_all(&recent).unwrap();
        let link = recent.join("demo.lnk");
        fs::write(&link, b"fixture").unwrap();
        let it = inspect(link.clone(), "Récents Office", "", true).unwrap();
        hold(&it).unwrap();
        let saved = saved().unwrap().pop().unwrap();
        let held = vault().unwrap().join(&saved.id).join("contenu");
        fs::rename(&held, root.join("old.lnk")).unwrap();
        fs::create_dir(&held).unwrap();
        assert!(restore(&saved).is_err());
        fs::rename(&held, root.join("wrong-type")).unwrap();
        fs::write(&held, b"longer than before").unwrap();
        assert!(prepare_purge(&saved).is_err());
        assert!(restore(&saved).is_err());
        assert!(held.exists() && !link.exists());
    }

    #[test]
    fn retires_only_the_verified_receipt_and_keeps_failed_restores_recoverable() {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
        let Some(_root) = isolated_profile() else {
            return;
        };
        let recent = envpath("APPDATA").join(r"Microsoft\Office\Recent");
        fs::create_dir_all(&recent).unwrap();
        let original = recent.join("fixture.lnk");
        fs::write(&original, b"preserve").unwrap();
        let entry = inspect(original.clone(), "Récents Office", "", true).unwrap();
        let vault_dir = vault().unwrap();
        let lock = |p: &Path| {
            fs::File::options()
                .read(true)
                .share_mode(FILE_SHARE_READ)
                .open(p)
                .unwrap()
        };
        let source_lock = lock(&original);
        assert!(hold(&entry).is_err());
        assert_eq!(fs::read(&original).unwrap(), b"preserve");
        assert!(fs::read_dir(&vault_dir).unwrap().next().is_none());
        drop(source_lock);

        hold(&entry).unwrap();
        let item = saved().unwrap().pop().unwrap();
        let dir = vault_dir.join(&item.id);
        let source = dir.join("contenu");
        let manifest = dir.join("origine.json");
        let receipt = fs::read(&manifest).unwrap();
        let held_lock = lock(&source);
        assert!(restore(&item).is_err());
        assert_eq!(fs::read(&source).unwrap(), b"preserve");
        assert_eq!(fs::read(&manifest).unwrap(), receipt);
        assert!(!original.exists());
        drop(held_lock);

        // A pre-existing receipt in a different directory is never swept up.
        let other = vault_dir.join(stamp());
        fs::create_dir(&other).unwrap();
        fs::write(other.join("origine.json"), &receipt).unwrap();
        retire_manifest(&other, &item);
        restore(&item).unwrap();
        assert_eq!(fs::read(&original).unwrap(), b"preserve");
        assert!(!dir.exists());
        assert_eq!(fs::read(other.join("origine.json")).unwrap(), receipt);
    }

    #[test]
    fn preserves_an_unexpected_receipt_even_if_json_decodes_to_the_same_item() {
        let Some(_root) = isolated_profile() else {
            return;
        };
        let original = envpath("APPDATA").join("PrivateFixture");
        fs::create_dir(&original).unwrap();
        fs::write(original.join("data"), b"keep").unwrap();
        let entry = inspect(original.clone(), "Dossier", "", true).unwrap();
        hold(&entry).unwrap();
        let item = saved().unwrap().pop().unwrap();
        let manifest = vault().unwrap().join(&item.id).join("origine.json");
        let mut altered = serde_json::to_value(&item).unwrap();
        altered["extra"] = serde_json::json!("unrecognized");
        let bytes = serde_json::to_vec_pretty(&altered).unwrap();
        fs::write(&manifest, &bytes).unwrap();
        assert!(restore(&item).is_err());
        assert_eq!(fs::read(&manifest).unwrap(), bytes);
        assert_eq!(
            fs::read(manifest.parent().unwrap().join(r"contenu\data")).unwrap(),
            b"keep"
        );
        assert!(!original.exists());
        fs::write(&manifest, serde_json::to_vec_pretty(&item).unwrap()).unwrap();
        restore(&item).unwrap();
        assert_eq!(fs::read(original.join("data")).unwrap(), b"keep");
    }

    #[test]
    fn temporary_files_cannot_change_category_or_overwrite_new_files() {
        let Some(root) = isolated_profile() else {
            return;
        };
        let original = root.join("original.tmp");
        fs::write(&original, b"old data").unwrap();
        let old = SystemTime::now() - std::time::Duration::from_secs(31 * 86400);
        fs::File::options()
            .write(true)
            .open(&original)
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(old).set_accessed(old))
            .unwrap();
        let entry = temps(7, None).unwrap().pop().unwrap();
        let wrong = Item {
            category: "Récents Windows".into(),
            ..entry.clone()
        };
        assert!(hold(&wrong).is_err());
        hold(&entry).unwrap();
        let item = saved().unwrap().pop().unwrap();
        let dir = vault().unwrap().join(&item.id);
        let content = dir.join("contenu");
        let wrong = Item {
            category: "Cache web".into(),
            ..item.clone()
        };
        assert!(!permitted_origin(&wrong, &content));
        fs::write(&original, b"new data").unwrap();
        assert!(restore(&item).is_err());
        assert_eq!(fs::read(&original).unwrap(), b"new data");
        fs::rename(&original, root.join("kept.bin")).unwrap();
        fs::write(dir.join("unrelated.dat"), b"keep").unwrap();
        assert!(prepare_purge(&item).is_err());
        restore(&item).unwrap();
        assert_eq!(fs::read(original).unwrap(), b"old data");
        assert_eq!(fs::read(dir.join("unrelated.dat")).unwrap(), b"keep");
        assert!(dir.join("origine.json").exists());
    }

    #[test]
    fn isolated_roundtrip() {
        let Some(parent) = isolated_profile() else {
            return;
        };
        let old = SystemTime::now() - std::time::Duration::from_secs(31 * 86400);
        for name in ["file.tmp", "log.LOG", "save.bak", "current.tmp", "doc.txt"] {
            let f = fs::File::create_new(parent.join(name)).unwrap();
            let accessed = if name == "current.tmp" {
                SystemTime::now()
            } else {
                old
            };
            f.set_times(
                fs::FileTimes::new()
                    .set_modified(old)
                    .set_accessed(accessed),
            )
            .unwrap();
        }
        let slice = temps(30, Some(&["tmp".into()])).unwrap();
        assert_eq!(slice.len(), 1);
        assert_eq!(slice[0].name, "file.tmp");
        assert_eq!(temps(7, None).unwrap().len(), 3);
        assert!(temps(90, None).unwrap().is_empty());
        assert!(temps(0, None).is_err());
        assert!(temps(7, Some(&["txt".into()])).is_err());
        let folder = envpath("APPDATA").join("EssaiPlume");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("fixture.txt"), b"abc").unwrap();
        let it = inspect(folder.clone(), "Dossier", "", true).unwrap();
        assert_eq!(it.bytes, 3);
        fs::rename(folder.join("fixture.txt"), folder.join("renamed.txt")).unwrap();
        assert!(hold(&it).is_err());
        fs::rename(folder.join("renamed.txt"), folder.join("fixture.txt")).unwrap();
        fs::write(folder.join("fixture.txt"), b"modification").unwrap();
        assert!(hold(&it).is_err());
        let it = inspect(folder.clone(), "Dossier", "", true).unwrap();
        hold(&it).unwrap();
        assert!(!folder.exists());
        let items = saved().unwrap();
        assert_eq!(items.len(), 1);
        assert!(prepare_purge(&items[0]).is_ok());
        let saved_dir = vault().unwrap().join(&items[0].id);
        let content = saved_dir.join("contenu");
        let modified = fs::metadata(&content).unwrap().modified().unwrap();
        let extra = content.join("NewFile.txt");
        fs::write(&extra, b"do not erase").unwrap();
        assert!(prepare_purge(&items[0]).is_err());
        assert!(restore(&items[0]).is_err());
        fs::rename(extra, parent.join("kept.txt")).unwrap();
        // Return the entire fixture, including the directory timestamp, to its saved state.
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_BACKUP_SEMANTICS, FILE_WRITE_ATTRIBUTES,
        };
        fs::File::options()
            .access_mode(FILE_WRITE_ATTRIBUTES)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(&content)
            .unwrap()
            .set_modified(modified)
            .unwrap();
        assert!(prepare_purge(&items[0]).is_ok());
        fs::create_dir(&folder).unwrap();
        assert!(restore(&items[0]).is_err());
        fs::rename(&folder, parent.join("occupant-conserve")).unwrap();
        restore(&items[0]).unwrap();
        assert!(!saved_dir.exists());
        assert_eq!(
            fs::read(folder.join("fixture.txt")).unwrap(),
            b"modification"
        );
        assert!(saved().unwrap().is_empty());
        assert!(restore(&items[0]).is_err());
        let chrome = envpath("LOCALAPPDATA").join(r"Google\Chrome\User Data\Default");
        let cache = chrome.join("Cache");
        fs::create_dir_all(&cache).unwrap();
        fs::write(cache.join("sample.bin"), b"1234").unwrap();
        fs::write(chrome.join("unrelated.txt"), b"keep").unwrap();
        let hits = crate::scope::browse("browsers").unwrap();
        assert_eq!(hits.len(), 1);
        assert!(hits[0].movable);
        hold(&hits[0]).unwrap();
        assert_eq!(fs::read(chrome.join("unrelated.txt")).unwrap(), b"keep");
        restore(&saved().unwrap()[0]).unwrap();
        assert_eq!(fs::read(cache.join("sample.bin")).unwrap(), b"1234");
        let office = envpath("APPDATA").join(r"Microsoft\Office\Recent");
        fs::create_dir_all(&office).unwrap();
        fs::write(office.join("note.lnk"), b"test").unwrap();
        fs::write(office.join("note.docx"), b"document").unwrap();
        let rc = crate::scope::browse("office").unwrap();
        assert_eq!(rc.len(), 1);
        hold(&rc[0]).unwrap();
        assert!(office.join("note.docx").exists());
        assert!(prepare_purge(&saved().unwrap()[0]).is_ok());
        restore(&saved().unwrap()[0]).unwrap();
        let bin = envpath("LOCALAPPDATA").join(r"Programs\StudioPlume");
        fs::create_dir_all(&bin).unwrap();
        fs::write(bin.join("app.sample"), b"test").unwrap();
        let fake = App {
            name: "StudioPlume".into(),
            location: bin.display().to_string(),
            ..App::default()
        };
        let mut force = vec![];
        crate::scope::extend(&mut force, &fake, "force", &[]);
        assert_eq!(force.len(), 1);
        assert!(force[0].movable);
        let versioned = App {
            name: "StudioPlume 1.2.3".into(),
            id: "other".into(),
            ..App::default()
        };
        assert!(crate::scope::recheck(&[&force[0]], &fake, &[versioned]).is_err());
        for restricted in [
            App {
                protected: true,
                ..fake.clone()
            },
            App {
                kind: "Store".into(),
                ..fake.clone()
            },
            App {
                location: parent.join("Elsewhere").display().to_string(),
                ..fake.clone()
            },
        ] {
            let mut rows = vec![];
            crate::scope::extend(&mut rows, &restricted, "force", &[]);
            assert!(!rows.is_empty());
            assert!(!rows.iter().any(|i| i.movable));
        }
        let mut ambiguous = force.clone();
        crate::scope::protect_shared(
            &mut ambiguous,
            &[&App {
                name: "Other".into(),
                location: bin.join("component").display().to_string(),
                ..App::default()
            }],
        );
        assert!(!ambiguous[0].movable);
        let mut variant = vec![];
        let beta = App {
            name: "StudioPlume (Beta)".into(),
            ..App::default()
        };
        crate::scope::extend(&mut variant, &beta, "force", &[]);
        assert!(!variant.is_empty());
        assert!(!variant.iter().any(|it| it.movable));
        hold(&force[0]).unwrap();
        restore(&saved().unwrap()[0]).unwrap();
        assert_eq!(fs::read(bin.join("app.sample")).unwrap(), b"test");
        hold(&force[0]).unwrap();
        let item = &saved().unwrap()[0];
        assert_eq!(item.digest.len(), 64);
        let held_file = vault()
            .unwrap()
            .join(&item.id)
            .join("contenu")
            .join("app.sample");
        let original_time = fs::metadata(&held_file).unwrap().modified().unwrap();
        let replace = |value: &[u8]| {
            fs::write(&held_file, value).unwrap();
            fs::OpenOptions::new()
                .write(true)
                .open(&held_file)
                .unwrap()
                .set_modified(original_time)
                .unwrap();
        };
        replace(b"edit");
        assert!(
            matches!(restore(item), Err(crate::ChangeError::Failed(e)) if e.contains("changé"))
        );
        assert!(prepare_purge(item).is_err());
        replace(b"test");
        assert!(prepare_purge(item).is_ok());
        let altered = vault()
            .unwrap()
            .join(&item.id)
            .join("contenu")
            .join("new.txt");
        fs::write(&altered, b"unexpected file").unwrap();
        assert!(
            matches!(restore(item), Err(crate::ChangeError::Failed(e)) if e.contains("changé"))
        );
        assert!(altered.is_file() && !bin.exists());
    }
}
