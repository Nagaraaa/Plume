//! Only items from a validated scan can enter the vault. No recursive deletion.
use crate::{data, inventory::App, native::local, stamp, Res};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    time::SystemTime,
};
use winreg::{enums::*, RegKey, HKEY};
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
            let Ok(m) = x.metadata() else {
                partial = true;
                continue;
            };
            if m.file_attributes() & 0x400 != 0 {
                partial = true;
                continue;
            }
            let mut fp = std::hash::DefaultHasher::new();
            x.path().strip_prefix(p).unwrap_or(&x.path()).hash(&mut fp);
            m.len().hash(&mut fp);
            m.last_write_time().hash(&mut fp);
            m.creation_time().hash(&mut fp);
            stamp = stamp.wrapping_add(fp.finish());
            if m.is_dir() {
                stack.push(x.path())
            } else {
                bytes = bytes.saturating_add(m.len())
            }
        }
    }
    (bytes, partial, stamp)
}
pub fn inspect(p: PathBuf, category: &str, note: &str, movable: bool) -> Option<Item> {
    if crate::cancelled() || !plain(&p) {
        return None;
    }
    let m = fs::symlink_metadata(&p).ok()?;
    let (bytes, partial, fingerprint) = if m.is_dir() {
        measure(&p)
    } else {
        (m.len(), false, 0)
    };
    let name = p.file_name()?.to_str()?.to_owned();
    let path = p.to_str()?.to_owned();
    Some(Item {
        id: path.clone(),
        name,
        path,
        category: category.into(),
        bytes,
        partial,
        movable: movable && !partial,
        modified: m.last_write_time() ^ fingerprint,
        note: note.into(),
        date: String::new(),
        digest: String::new(),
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
        })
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
                        "Nom exact · peut contenir des données personnelles"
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
fn check_source(it: &Item) -> Res<()> {
    let p = Path::new(&it.path);
    if !it.movable
        || !plain(p)
        || !(p.is_dir() && valid_folder(p)
            || old_temp(p, 7)
            || crate::trace::verify(it, p)
            || crate::scope::permitted(p, &it.category, p.is_dir()))
    {
        return Err("Emplacement protégé ou modifié.".into());
    }
    let fresh =
        inspect(p.to_owned(), &it.category, &it.note, true).ok_or("Fichier inaccessible.")?;
    if fresh.modified != it.modified || fresh.bytes != it.bytes || fresh.partial {
        return Err("Le contenu a changé. Relancez l’analyse.".into());
    }
    Ok(())
}
pub fn hold(it: &Item) -> Res<()> {
    if it.category != "Registre" {
        check_source(it)?;
    }
    let mut saved = it.clone();
    if it.category == "Programme local" {
        saved.digest = crate::fingerprint::program(Path::new(&it.path))?;
        check_source(it)?;
    }
    let dir = vault()?.join(stamp());
    fs::create_dir(&dir).map_err(|e| e.to_string())?;
    saved.id = dir.file_name().unwrap().to_string_lossy().into();
    saved.date = chrono::Local::now().format("%d/%m/%Y %H:%M").to_string();
    use std::io::Write;
    let mut manifest = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(dir.join("origine.json"))
        .map_err(|e| e.to_string())?;
    manifest
        .write_all(&serde_json::to_vec_pretty(&saved).map_err(|e| e.to_string())?)
        .and_then(|_| manifest.sync_all())
        .map_err(|e| e.to_string())?;
    if it.category == "Registre" {
        return crate::registry::exchange(&saved, false);
    }
    // The destination is new. Reject cross-drive moves even for individual files.
    move_once(Path::new(&it.path), &dir.join("contenu"))
}
fn move_once(src: &Path, dest: &Path) -> Res<()> {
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
fn get_saved(dir: &Path) -> Option<Item> {
    if !plain(dir)
        || !plain(&dir.join("origine.json"))
        || fs::metadata(dir.join("origine.json")).ok()?.len() > 65536
    {
        return None;
    }
    let item: Item = serde_json::from_slice(&fs::read(dir.join("origine.json")).ok()?).ok()?;
    if dir.file_name()?.to_str()? != item.id
        || !item.id.bytes().all(|x| x.is_ascii_digit() || x == b'-')
    {
        return None;
    }
    if item.category == "Registre" {
        if !crate::registry::retained(&item) {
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
pub fn restore(it: &Item) -> Res<()> {
    let dir = vault()?.join(&it.id);
    if it.category == "Registre" && get_saved(&dir).as_ref() == Some(it) {
        return crate::registry::exchange(it, true);
    }
    let src = dir.join("contenu");
    let p = Path::new(&it.path);
    if get_saved(&dir).as_ref() != Some(it)
        || !local(p)
        || p.file_name() != Some(std::ffi::OsStr::new(&it.name))
        || !p.parent().is_some_and(plain)
        || p.exists()
        || it.path.contains('\0')
    {
        return Err("Destination occupée ou modifiée. Aucun remplacement.".into());
    }
    if !(crate::trace::verify(it, &src)
        || crate::scope::permitted(p, &it.category, src.is_dir())
        || src.is_dir() && valid_folder(p)
        || src.is_file()
            && p.parent() == Some(std::env::temp_dir().as_path())
            && supported_extension(p))
    {
        return Err("Destination non autorisée.".into());
    }
    if it.category == "Programme local" {
        verify_saved_content(it, &src)?;
    } else if src.is_dir() && measure(&src).1 {
        return Err("Le dossier contient un lien ou des éléments inaccessibles.".into());
    }
    move_once(&src, p)
}
fn prepare_recycle(it: &Item) -> Res<PathBuf> {
    if it.category == "Programme local" && it.digest.is_empty() {
        return Err(
            "Ancienne quarantaine sans empreinte. Seule la restauration est disponible.".into(),
        );
    }
    let dir = vault()?.join(&it.id);
    if it.category == "Registre"
        || get_saved(&dir).as_ref() != Some(it)
        || it.partial
        || dir.as_os_str().len() > 220
    {
        return Err("Élément non admissible ou modifié.".into());
    }
    let entries = fs::read_dir(&dir).map_err(|e| e.to_string())?;
    if entries.count() != 2 {
        return Err("Le dossier de quarantaine a changé.".into());
    }
    verify_saved_content(it, &dir.join("contenu"))?;
    Ok(dir)
}
fn verify_saved_content(it: &Item, src: &Path) -> Res<()> {
    let actual = inspect(src.to_owned(), &it.category, "", false).ok_or("Contenu inaccessible.")?;
    if (it.category == crate::trace::CATEGORY && !crate::trace::verify(it, src))
        || actual.partial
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
pub fn recycle(it: &Item) -> Res<()> {
    crate::native::recycle(&prepare_recycle(it)?)
}
pub fn vault_folder() -> Res<String> {
    Ok(vault()?.display().to_string())
}

/// Exports only keys from the last scan. Never runs the exported file or imports it.
pub fn export_key(it: &Item) -> Res<String> {
    use std::{os::windows::process::CommandExt, process::Command};
    if it.category != "Registre"
        || !(it.path.starts_with(r"HKCU\Software\") || it.path.starts_with(r"HKLM\Software\"))
    {
        return Err("Clé indisponible.".into());
    }
    let Some(file) = rfd::FileDialog::new()
        .set_title("Sauvegarder la clé de registre")
        .add_filter("Registre", &["reg"])
        .set_file_name("Sauvegarde-Plume.reg")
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
    // A child process gets independent profile paths. No test changes the live registry.
    #[test]
    fn isolated_roundtrip() {
        const MARK: &str = "PLUME_TEST_FIXTURE";
        if std::env::var_os(MARK).is_none() {
            let root = std::env::current_dir()
                .unwrap()
                .join("target")
                .join("qa")
                .join(stamp());
            let roaming = root.join("Roaming");
            let local = root.join("Local");
            fs::create_dir_all(&roaming).unwrap();
            fs::create_dir_all(&local).unwrap();
            let r = std::process::Command::new(std::env::current_exe().unwrap())
                .env(MARK, "1")
                .env("TEMP", &root)
                .env("TMP", &root)
                .env("APPDATA", roaming)
                .env("LOCALAPPDATA", local)
                .args([
                    "--exact",
                    "cleanup::tests::isolated_roundtrip",
                    "--nocapture",
                ])
                .status()
                .unwrap();
            assert!(r.success());
            return;
        }
        let parent = envpath("APPDATA").parent().unwrap().to_path_buf();
        assert!(parent.starts_with(std::env::current_dir().unwrap().join("target").join("qa")));
        assert_eq!(envpath("LOCALAPPDATA"), parent.join("Local"));
        assert_eq!(std::env::temp_dir(), parent);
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
        let saved_dir = prepare_recycle(&items[0]).unwrap();
        let extra = saved_dir.join("contenu").join("NewFile.txt");
        fs::write(&extra, b"do not recycle").unwrap();
        assert!(prepare_recycle(&items[0]).is_err());
        fs::rename(extra, parent.join("kept.txt")).unwrap();
        fs::create_dir(&folder).unwrap();
        assert!(restore(&items[0]).is_err());
        fs::rename(&folder, parent.join("occupant-conserve")).unwrap();
        restore(&items[0]).unwrap();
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
        assert!(prepare_recycle(&saved().unwrap()[0]).is_ok());
        restore(&saved().unwrap()[0]).unwrap();
        let bin = envpath("LOCALAPPDATA").join(r"Programs\StudioPlume");
        fs::create_dir_all(&bin).unwrap();
        fs::write(bin.join("app.sample"), b"test").unwrap();
        let fake = App {
            name: "StudioPlume".into(),
            ..App::default()
        };
        let mut force = vec![];
        crate::scope::extend(&mut force, &fake, "force");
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
            crate::scope::extend(&mut rows, &restricted, "force");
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
        crate::scope::extend(&mut variant, &beta, "force");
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
        assert!(restore(item).unwrap_err().contains("changé"));
        assert!(prepare_recycle(item).is_err());
        replace(b"test");
        assert!(prepare_recycle(item).is_ok());
        let altered = vault()
            .unwrap()
            .join(&item.id)
            .join("contenu")
            .join("new.txt");
        fs::write(&altered, b"unexpected file").unwrap();
        assert!(restore(item).unwrap_err().contains("changé"));
        assert!(altered.is_file() && !bin.exists());
    }
}
