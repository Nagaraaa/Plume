//! Individual, opt-in Windows history values. Never move a shared key.
//! Require an exact reference observed while both the executable and its
//! registration existed. Only the digest of the bytes enters the receipt.
use super::{App, Item, Res};
use crate::machine_key::ordinary_name;
use crate::{
    cleanup::{self, envpath},
    inventory::{self, reference_path},
    shortcuts,
};
use sha2::{Digest, Sha256};
use std::{
    fmt::Write,
    io::ErrorKind,
    path::{Path, PathBuf},
};
use windows_sys::Win32::{
    Foundation::ERROR_FILE_NOT_FOUND,
    System::Registry::{RegQueryValueExW, REG_OPTION_OPEN_LINK},
};
use winreg::{enums::*, transaction::Transaction, RegKey, RegValue};
#[path = "registry_history.rs"]
mod history;
pub(crate) use history::{component_owned, msi_code, profile_launcher, unclaimed};

const SHC: &str = r"Software\Microsoft\Windows\CurrentVersion\UFH\SHC";
const BADGE: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\FeatureUsage\AppBadgeUpdated";
const SAVE: &str = r"Software\Plume\SavedValues";
const PREFIX: &str = "hkcu-value-v1:";
const NOTE: &str = "Historique du raccourci";
const NOTIFICATION: &str = "Historique des notifications";
const REFUSED: &str = "Valeur modifiée ou indisponible. Aucune modification.";
const LIMIT: u32 = 16384;

pub(crate) struct Proof {
    item: Item,
    // The attributed file may be a package-owned script. A shared
    // interpreter is never the file whose disappearance permits cleanup.
    owned: PathBuf,
    link: Option<PathBuf>,
}

pub(crate) fn matches(it: &Item) -> bool {
    it.category == "Registre" && it.digest.starts_with(PREFIX)
}

pub(crate) fn binary(app: &App) -> Option<PathBuf> {
    if app.kind == "MSI" {
        return msi_executable(app);
    }
    if app.kind != "EXE"
        || app.protected
        || app.missing
        || !app.shared.is_empty()
        || app.publisher.trim().is_empty()
    {
        return None;
    }
    let icon = app.icon.trim();
    let icon = if let Some((p, i)) = icon.rsplit_once(',') {
        i.trim().parse::<i32>().ok()?;
        p.trim()
    } else {
        icon
    };
    let icon = icon
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(icon);
    let exe = reference_path(icon)?;
    let dir = exe.parent()?;
    if app.id == "HKLM:7-Zip" {
        return super::tree::seven_zip_executable(app, &exe).then_some(exe);
    }
    if app.id == "HKCU:SumatraPDF" {
        let expected = envpath("LOCALAPPDATA").join(r"Programs\SumatraPDF\SumatraPDF.exe");
        return (app.name == "SumatraPDF"
            && app.publisher == "Krzysztof Kowalczyk"
            && !app.inferred_metadata
            && app.scope == "Session"
            && reference_path(expected.to_str()?)? == exe
            && reference_path(app.location.trim_end_matches('\\'))?.as_path() == dir
            && reference_path(&app.plan().ok()?.0)? == exe)
            .then_some(exe);
    }
    let stem = exe.file_stem()?.to_str()?;
    if app.publisher == "MPC-HC Team"
        && app.name == format!("MPC-HC {} (64-bit)", app.version)
        && app.id == "HKLM:{2ACBF1FA-F5C3-4B19-A774-B22A31F231B9}_is1"
    {
        let root =
            reference_path(crate::empty_install::program_files(false)?.to_str()?)?.join("mpc-hc");
        return (exe == root.join("mpc-hc64.exe")
            && reference_path(app.location.trim_end_matches('\\'))? == root
            && reference_path(&app.plan().ok()?.0)? == root.join("unins000.exe"))
        .then_some(exe);
    }
    let name = app.name.to_lowercase();
    let rest = name.strip_prefix(stem)?;
    if exe.extension()? != "exe"
        || !(rest.is_empty() || rest.starts_with(' '))
        || stem.len() < 3
        || !stem
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '+' | '-' | '_'))
        || stem.starts_with("unins")
        || matches!(
            stem,
            "setup" | "launcher" | "update" | "installer" | "helper" | "service" | "start"
        )
        || !(dir.file_name()?.to_str()? == stem
            || (app.id == "HKLM32:KeePassPasswordSafe2_is1"
                && app.publisher == "Dominik Reichl"
                && stem == "keepass"
                && dir.file_name()?.to_str()? == "keepass password safe 2"))
        || reference_path(app.location.trim_end_matches('\\'))?.as_path() != dir
    {
        return None;
    }
    let uninstaller = reference_path(&app.plan().ok()?.0)?;
    if uninstaller == exe || uninstaller.parent()? != dir {
        return None;
    }
    for root in ["ProgramFiles", "ProgramFiles(x86)"] {
        let Some(root) = crate::empty_install::program_files(root == "ProgramFiles(x86)")
            .and_then(|p| reference_path(p.to_str()?))
        else {
            continue;
        };
        if dir.parent() == Some(&root)
            || (dir.parent()?.parent() == Some(&root)
                && dir
                    .parent()?
                    .file_name()?
                    .to_str()?
                    .eq_ignore_ascii_case(&app.publisher))
        {
            return Some(exe);
        }
    }
    None
}

// A declared, dedicated machine install and a known package layout.
// Never infer a root from the name of a shared executable or the MSI engine.
fn msi_executable(app: &App) -> Option<PathBuf> {
    let id = app.id.strip_prefix("HKLM:")?;
    if app.protected
        || app.missing
        || !app.shared.is_empty()
        || !inventory::guid(id)
        || !app
            .plan()
            .ok()?
            .1
            .eq_ignore_ascii_case(&format!("/x {id} /norestart"))
        || app.key != format!(r"HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\{id}")
    {
        return None;
    }
    let (folder, file) = match (app.name.as_str(), app.publisher.as_str()) {
        ("CMake", "Kitware") => ("CMake", r"bin\cmake-gui.exe"),
        ("KeePassXC", "KeePassXC Team") => ("KeePassXC", "KeePassXC.exe"),
        ("Audacity 4.0", "Audacity") => ("Audacity 4", r"bin\Audacity4.exe"),
        ("Flameshot", "flameshot-org") => ("Flameshot", r"bin\flameshot.exe"),
        ("DB Browser for SQLite", "DB Browser for SQLite Team") => {
            ("DB Browser for SQLite", "DB Browser for SQLite.exe")
        }
        _ => return None,
    };
    let dir = crate::empty_install::program_files(false)?.join(folder);
    if reference_path(dir.to_str()?)? != reference_path(app.location.trim_end_matches('\\'))? {
        return None;
    }
    reference_path(dir.join(file).to_str()?)
}

// A suite may ship several launchers. Only the exact package layouts
// below supply extra candidates. Each still needs its own real Shell link
// and matching history entry, plus the same before/after ownership checks.
fn launchers(app: &App) -> Vec<PathBuf> {
    let mut list: Vec<_> = binary(app).into_iter().collect();
    if app.name == "DB Browser for SQLite" {
        if let Some(sqlite) = list.first().filter(|_| app.kind == "MSI") {
            list.push(sqlite.with_file_name("db browser for sqlcipher.exe"));
        }
    } else if let Some(exes) = suite(app) {
        list.extend(exes);
    }
    list
}

fn suite(app: &App) -> Option<Vec<PathBuf>> {
    if app.kind != "EXE"
        || app.protected
        || app.missing
        || !app.shared.is_empty()
        || app.inferred_metadata
    {
        return None;
    }
    let (root, icon, uninstall, files): (_, _, _, &[&str]) =
        match (app.id.as_str(), app.name.as_str(), app.publisher.as_str()) {
            ("HKLM:Git_is1", "Git", "The Git Development Community") => (
                "git",
                r"ucrt64\share\git\git-for-windows.ico",
                "unins000.exe",
                &["git-bash.exe", "git-cmd.exe", r"cmd\git-gui.exe"],
            ),
            _ => return None,
        };
    let base = reference_path(crate::empty_install::program_files(false)?.to_str()?)?.join(root);
    (reference_path(app.location.trim_end_matches('\\'))? == base
        && reference_path(&app.icon)? == base.join(icon)
        && reference_path(&app.plan().ok()?.0)? == base.join(uninstall))
    .then(|| files.iter().map(|file| base.join(file)).collect())
}

fn start_menu(link: &Path) -> bool {
    ["ProgramData", "APPDATA"].into_iter().any(|base| {
        let root = envpath(base).join(r"Microsoft\Windows\Start Menu");
        reference_path(&root.to_string_lossy()).is_some_and(|p| link.starts_with(p))
    }) && link.extension().is_some_and(|e| e == "lnk")
}

fn parts(raw: &RegValue) -> Option<(PathBuf, PathBuf, String)> {
    if raw.vtype != REG_MULTI_SZ
        || raw.bytes.len() > LIMIT as usize
        || !raw.bytes.len().is_multiple_of(2)
    {
        return None;
    }
    let words: Vec<_> = raw
        .bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_le_bytes(*b))
        .collect();
    let text = String::from_utf16(&words).ok()?;
    let mut fields = text.strip_suffix("\0\0")?.split('\0');
    let link = reference_path(fields.next()?)?;
    let exe = reference_path(fields.next()?)?;
    // Windows may store one extra field for the shortcut arguments.
    let arguments = fields.next().unwrap_or_default();
    if fields.next().is_some() || link.extension()? != "lnk" || exe.extension()? != "exe" {
        return None;
    }
    Some((link, exe, arguments.to_owned()))
}

// For shortcut history, require the installed binary and a matching shortcut.
// A command referring to a user's document is not a product shortcut.
fn standard_link(app: &App, link: &Path, exe: &Path, args: &str) -> bool {
    let Some(stem) = link.file_stem().and_then(|s| s.to_str()) else {
        return false;
    };
    if !start_menu(link) {
        return false;
    }
    if app.id == "HKLM:Git_is1" {
        let Some(file) = exe.file_name().and_then(|s| s.to_str()) else {
            return false;
        };
        return matches!(
            (file, stem, args),
            ("git-bash.exe", "git bash", "--cd-to-home")
                | ("git-cmd.exe", "git cmd", "--cd-to-home")
                | ("git-gui.exe", "git gui", "")
        ) && shortcuts::history_target(link, args).as_deref() == Some(exe);
    }
    if !args.is_empty() {
        return app.id == "HKLM:VLC media player"
            && app.publisher == "VideoLAN"
            && matches!(
                (stem, args),
                (
                    "vlc media player - reset preferences and cache files",
                    "--reset-config --reset-plugins-cache vlc://quit"
                ) | ("vlc media player skinned", "-Iskins")
            )
            && shortcuts::history_target(link, args).as_deref() == Some(exe);
    }
    let title = match app.id.as_str() {
        "HKLM:7-Zip" => "7-Zip File Manager",
        "HKLM:Notepad++" => "Notepad++",
        "HKLM32:KeePassPasswordSafe2_is1" => "KeePass 2",
        "HKLM:{2ACBF1FA-F5C3-4B19-A774-B22A31F231B9}_is1" => "MPC-HC x64",
        "HKLM:HeidiSQL_is1" => "HeidiSQL",
        _ if app.name == "CMake" => "CMake (cmake-gui)",
        _ if app.name == "DB Browser for SQLite"
            && exe.ends_with("db browser for sqlcipher.exe") =>
        {
            "DB Browser (SQLCipher)"
        }
        _ if app.name == "DB Browser for SQLite" => "DB Browser (SQLite)",
        _ => &app.name,
    };
    stem.eq_ignore_ascii_case(title)
        && shortcuts::history_target(link, args).as_deref() == Some(exe)
}

fn badge(exe: &Path) -> Option<String> {
    let root = reference_path(envpath("ProgramFiles").to_str()?)?;
    Some(format!(
        r"{{6D809377-6AF0-444B-8957-A3773F02200E}}\{}",
        exe.strip_prefix(root).ok()?.to_str()?
    ))
}
fn number(s: &str) -> bool {
    !s.is_empty() && s.len() <= 10 && s.parse::<u32>().is_ok_and(|n| n.to_string() == s)
}

fn digest(path: &str, v: &RegValue) -> String {
    let mut h = Sha256::new();
    h.update(path.as_bytes());
    h.update([0]);
    h.update((v.vtype.clone() as u32).to_le_bytes());
    h.update(&v.bytes);
    let mut s = String::from(PREFIX);
    for b in h.finalize() {
        write!(s, "{b:02x}").unwrap();
    }
    s
}
#[cfg(test)]
pub(crate) fn history_fixture(
    base: &str,
    slot: &str,
    v: &RegValue,
    exe: &Path,
    link: Option<&Path>,
) -> Item {
    let mut row = item(base, slot, "Amber Test", v);
    row.safety = Some(crate::safety::Proof {
        owned: Some(exe.into()),
        link: link.map(PathBuf::from),
        ..Default::default()
    });
    crate::safety::prepare(
        &mut row,
        Some(&App {
            id: "HKCU:AmberTest".into(),
            name: "Amber Test".into(),
            ..Default::default()
        }),
    );
    row
}

fn item(base: &str, slot: &str, name: &str, v: &RegValue) -> Item {
    let path = format!(r"HKCU\{base} [{slot}]");
    Item {
        id: path.clone(),
        name: name.into(),
        digest: digest(&path, v),
        path,
        category: "Registre".into(),
        bytes: 0,
        modified: 0,
        date: String::new(),
        partial: false,
        movable: true,
        reviewed: false,
        system_bin: false,
        safety: None,
        note: if base == SHC { NOTE } else { NOTIFICATION }.into(),
    }
}
fn open(path: &str) -> Option<RegKey> {
    let mut k = RegKey::predef(HKEY_CURRENT_USER);
    for segment in path.split('\\') {
        k = inspect(&k, segment).ok()?;
    }
    Some(k)
}

fn bounded(key: &RegKey, slot: &str) -> Option<RegValue> {
    // A large, unrelated value must neither hide a valid backup nor cause
    // unbounded allocations when the requested slot changes concurrently.
    let name: Vec<_> = slot.encode_utf16().chain([0]).collect();
    let mut bytes = vec![0u8; LIMIT as usize];
    let mut size = LIMIT;
    let mut kind = 0u32;
    // SAFETY: name is terminated. Size is the byte capacity, not a hint.
    if unsafe {
        RegQueryValueExW(
            key.raw_handle(),
            name.as_ptr(),
            std::ptr::null(),
            &mut kind,
            bytes.as_mut_ptr(),
            &mut size,
        )
    } != 0
        || size > LIMIT
    {
        return None;
    }
    let vtype = if kind == REG_DWORD as u32 && size == 4 {
        REG_DWORD
    } else if kind == REG_MULTI_SZ as u32 {
        REG_MULTI_SZ
    } else {
        return None;
    };
    bytes.truncate(size as usize);
    Some(RegValue { bytes, vtype })
}

pub(crate) fn capture(app: &App) -> Vec<Proof> {
    let mut proofs = Vec::new();
    let mut executables = launchers(app);
    let mut links = history::links(app);
    if executables.is_empty() && links.is_empty() {
        return proofs;
    }
    let current = inventory::desktop();
    links.retain(|entry| entry.available(app, &current));
    executables.retain(|exe| {
        cleanup::plain(exe) && exe.is_file() && shortcuts::exclusive_install(app, exe, &current)
    });
    if executables.is_empty() && links.is_empty() {
        return proofs;
    }
    if let Some(key) = open(SHC).filter(|k| {
        k.query_info()
            .is_ok_and(|x| x.values <= 2048 && x.max_value_len <= LIMIT)
    }) {
        for entry in key.enum_values().take(2048) {
            if crate::cancelled() || proofs.len() >= 32 {
                break;
            }
            let Ok((slot, v)) = entry else { continue };
            let Some((link, target, args)) = parts(&v) else {
                continue;
            };
            if !number(&slot) {
                continue;
            }
            let owned = if executables.contains(&target)
                && standard_link(app, &link, &target, &args)
            {
                target
            } else if let Some(entry) = links.iter().find(|e| e.verified(&link, &target, &args)) {
                entry.owned.clone()
            } else {
                continue;
            };
            let Some(name) = link.file_name().and_then(|x| x.to_str()) else {
                continue;
            };
            proofs.push(Proof {
                item: item(SHC, &slot, name, &v),
                owned,
                link: Some(link),
            });
        }
    }
    // Notification history needs the main executable, never a suite helper.
    let Some(exe) = binary(app).filter(|exe| executables.contains(exe)) else {
        return proofs;
    };
    if let (Some(key), Some(id)) = (open(BADGE), badge(&exe)) {
        // Keep the original value name (including case) for exact restoration.
        if key
            .query_info()
            .is_ok_and(|q| q.values <= 1024 && q.max_value_len <= LIMIT)
        {
            for (slot, v) in key.enum_values().take(1024).flatten() {
                if slot.eq_ignore_ascii_case(&id) && v.vtype == REG_DWORD && v.bytes.len() == 4 {
                    proofs.push(Proof {
                        item: item(BADGE, &slot, &app.name, &v),
                        owned: exe,
                        link: None,
                    });
                    break;
                }
            }
        }
    }
    proofs
}
fn address(it: &Item) -> Option<(&'static str, &str)> {
    if !matches(it) || it.partial || it.reviewed || it.system_bin || it.bytes != 0 || !it.movable {
        return None;
    }
    let (base, slot) = it
        .path
        .strip_prefix(r"HKCU\")?
        .strip_suffix(']')?
        .split_once(" [")?;
    match base {
        SHC if it.note == NOTE && number(slot) => Some((SHC, slot)),
        BADGE
            if it.note == NOTIFICATION
                && slot.len() < 512
                && !slot.contains(['\0', '[', ']'])
                && slot
                    .get(..39)?
                    .eq_ignore_ascii_case(r"{6D809377-6AF0-444B-8957-A3773F02200E}\")
                && reference_path(&format!(r"X:\{}", &slot[39..]))?.extension()? == "exe" =>
        {
            Some((BADGE, slot))
        }
        _ => None,
    }
}
fn valid(it: &Item, raw: &RegValue) -> bool {
    digest(&it.path, raw) == it.digest
        && address(it).is_some_and(|(key, _)| {
            if key == SHC {
                parts(raw).is_some()
            } else {
                raw.vtype == REG_DWORD && raw.bytes.len() == 4
            }
        })
}
fn live(it: &Item) -> bool {
    address(it)
        .and_then(|(base, slot)| bounded(&open(base)?, slot))
        .is_some_and(|raw| valid(it, &raw))
}
pub(crate) fn owned_absent(path: &Path) -> bool {
    shortcuts::executable_absent(path)
        && (!path.ends_with(r"gnucash\bin\install-fq-mods.ps1")
            || shortcuts::executable_absent(&path.with_file_name("gnucash.exe")))
}

impl Proof {
    // The registration can vanish before the installer removes its menu
    // entry. Only wait for a pair that was actually verified at capture.
    pub(crate) fn finishing(&self) -> bool {
        self.link
            .as_ref()
            .is_some_and(|path| !shortcuts::executable_absent(path) || !owned_absent(&self.owned))
    }
    fn present(&self, a: &App, current: &[App]) -> bool {
        (launchers(a).contains(&self.owned)
            || history::links(a)
                .iter()
                .any(|entry| entry.removed(a, current, &self.owned, self.link.as_deref())))
            && crate::reviewed::unique(a, current)
            && shortcuts::exclusive_install(a, &self.owned, current)
            && owned_absent(&self.owned)
            && self
                .link
                .as_ref()
                .is_none_or(|p| shortcuts::executable_absent(p))
            && live(&self.item)
    }
}
pub(crate) fn offer(out: &mut Vec<Item>, a: &App, current: &[App], proofs: &[Proof]) {
    for p in proofs {
        if p.present(a, current)
            && !out
                .iter()
                .any(|row| row.path.eq_ignore_ascii_case(&p.item.path))
        {
            let mut row = p.item.clone();
            let evidence = row.safety.get_or_insert_default();
            evidence.owned = Some(p.owned.clone());
            evidence.link = p.link.clone();
            crate::safety::prepare(&mut row, Some(a));
            out.push(row);
        }
    }
}
pub(crate) fn recheck(chosen: &[&Item], a: &App, current: &[App], proofs: &[Proof]) -> Res<()> {
    for it in chosen.iter().filter(|x| matches(x)) {
        if !proofs
            .iter()
            .any(|p| p.item.digest == it.digest && p.item.path == it.path && p.present(a, current))
        {
            return Err(REFUSED.into());
        }
    }
    Ok(())
}
fn marker(it: &Item) -> Option<&str> {
    ((12..=96).contains(&it.id.len()) && it.id.bytes().all(|b| b.is_ascii_digit() || b == b'-'))
        .then_some(&it.id)
}
pub(crate) fn backup_present(it: &Item) -> bool {
    matches(it)
        && marker(it)
            .and_then(|id| bounded(&open(SAVE)?, id))
            .is_some()
}
pub(crate) fn retained(it: &Item) -> bool {
    // Recognition does not depend on the *current* Start menu location.
    // Full validation runs again when a restore is requested.
    address(it).is_some()
        && marker(it)
            .and_then(|id| bounded(&open(SAVE)?, id))
            .is_some_and(|raw| digest(&it.path, &raw) == it.digest)
}

fn inspect(parent: &RegKey, segment: &str) -> std::io::Result<RegKey> {
    let key = parent.open_subkey_with_options_flags(
        segment,
        REG_OPTION_OPEN_LINK,
        KEY_READ | KEY_WOW64_64KEY,
    )?;
    ordinary_name(&key).ok_or(ErrorKind::InvalidData)?;
    Ok(key)
}

// Only retire the synced receipt for an intact source and a definitely
// absent backup. Access failures or conflicting data must preserve it.
pub(crate) fn unchanged(it: &Item) -> bool {
    let Some(id) = marker(it).filter(|_| matches(it) && live(it)) else {
        return false;
    };
    let mut key = RegKey::predef(HKEY_CURRENT_USER);
    for segment in SAVE.split('\\') {
        match inspect(&key, segment) {
            Ok(next) => key = next,
            Err(error) => return error.kind() == ErrorKind::NotFound,
        }
    }
    absent(&key, id)
}

// An uncommitted new key can be flagged volatile by Windows. Prepare only
// the two empty, private storage keys separately. Then check their ordinary,
// persistent identity just like the source, before transferring any value.
fn prepare_backup() -> Option<()> {
    if open(SAVE).is_some() {
        return Some(());
    }
    let mut parts = SAVE.split('\\');
    let mut parent = inspect(&RegKey::predef(HKEY_CURRENT_USER), parts.next()?).ok()?;
    for segment in parts {
        parent = match inspect(&parent, segment) {
            Ok(existing) => existing,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                let expected = format!(r"{}\{}", ordinary_name(&parent)?, segment);
                let (sub, status) = parent
                    .create_subkey_with_flags(segment, KEY_READ | KEY_WOW64_64KEY)
                    .ok()?;
                if status != REG_CREATED_NEW_KEY || ordinary_name(&sub)? != expected {
                    return None;
                }
                sub
            }
            Err(_) => return None,
        };
    }
    Some(())
}

// RegOpenKeyTransactedW reserves ulOptions (zero). At every level a second,
// no-follow handle independently proves the exact kernel object.
fn transacted(path: &str, tx: &Transaction) -> Option<RegKey> {
    let mut key = RegKey::predef(HKEY_CURRENT_USER);
    let mut plain = RegKey::predef(HKEY_CURRENT_USER);
    let mut parts = path.split('\\').peekable();
    while let Some(segment) = parts.next() {
        plain = inspect(&plain, segment).ok()?;
        let expected = ordinary_name(&plain)?;
        let mut flags = KEY_READ | KEY_WOW64_64KEY;
        if parts.peek().is_none() {
            flags |= KEY_SET_VALUE;
        }
        key = key
            .open_subkey_transacted_with_options_flags(segment, tx, 0, flags)
            .ok()?;
        if ordinary_name(&key)? != expected || ordinary_name(&plain)? != expected {
            return None;
        }
    }
    Some(key)
}
fn absent(k: &RegKey, slot: &str) -> bool {
    let name: Vec<_> = slot.encode_utf16().chain([0]).collect();
    // SAFETY: the name is NUL terminated. This probe requests no data.
    unsafe {
        RegQueryValueExW(
            k.raw_handle(),
            name.as_ptr(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        ) == ERROR_FILE_NOT_FOUND
    }
}
// Older receipts did not record the owner. Never guess a missing script
// path. For a direct reference require both the target and its link to
// remain absent, including at the last transaction boundary.
fn legacy_absent(it: &Item, raw: &RegValue) -> Option<()> {
    let (base, slot) = address(it)?;
    let exe = if base == SHC {
        let (link, exe, _) = parts(raw)?;
        shortcuts::executable_absent(&link).then_some(())?;
        exe
    } else {
        let path = envpath("ProgramFiles").join(&slot[39..]);
        reference_path(path.to_str()?)?
    };
    (shortcuts::executable_absent(&exe)
        && shortcuts::exclusive_install(
            &App {
                name: it.name.clone(),
                ..Default::default()
            },
            &exe,
            &inventory::desktop(),
        ))
    .then_some(())
}

fn transfer(it: &Item, restore: bool) -> Option<()> {
    let (base, slot) = address(it)?;
    let id = marker(it)?;
    if !restore {
        if !live(it) {
            return None;
        }
        prepare_backup()?;
    }
    let tx = Transaction::new().ok()?;
    let legacy_value = {
        let source = transacted(base, &tx)?;
        let backup = transacted(SAVE, &tx)?;
        let (from, name, to, destination) = if restore {
            (&backup, id, &source, slot)
        } else {
            (&source, slot, &backup, id)
        };
        let raw = bounded(from, name)?;
        let origin = ordinary_name(from)?;
        let target = ordinary_name(to)?;
        if !valid(it, &raw) || !absent(to, destination) {
            return None;
        }
        to.set_raw_value(destination, &raw).ok()?;
        if bounded(to, destination)? != raw || bounded(from, name)? != raw {
            return None;
        }
        from.delete_value(name).ok()?;
        if !absent(from, name)
            || bounded(to, destination)? != raw
            || ordinary_name(from)? != origin
            || ordinary_name(to)? != target
        {
            return None;
        }
        (restore && it.safety.is_none()).then_some(raw)
    };
    #[cfg(test)]
    crate::safety::checkpoint("transaction");
    if let Some(raw) = legacy_value {
        legacy_absent(it, &raw)?;
    }
    crate::safety::check(it).ok()?;
    tx.commit().ok()
}
pub(crate) fn exchange(it: &Item, restore: bool) -> Res<()> {
    transfer(it, restore).ok_or_else(|| REFUSED.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn multi(text: &str) -> RegValue {
        RegValue {
            vtype: REG_MULTI_SZ,
            bytes: text.encode_utf16().flat_map(u16::to_le_bytes).collect(),
        }
    }

    #[test]
    fn value_receipts_bind_slot_parent_type_and_content() {
        let v = multi("C:\\Example\\Demo.lnk\0C:\\Tools\\Demo.exe\0\0\0");
        let row = item(SHC, "5", "Demo.lnk", &v);
        assert!(valid(&row, &v));
        for key in ["", "05", "5\\other", "-1", "4294967296"] {
            assert!(address(&item(SHC, key, "x", &v)).is_none());
        }
        let mut tampered = row.clone();
        tampered.path = tampered.path.replace("[5]", "[7]");
        assert!(!valid(&tampered, &v));
        assert!(!valid(&item(r"Software\Other", "5", "x", &v), &v));
        let mut replacement = multi("C:\\Example\\Beta.lnk\0C:\\Tools\\Demo.exe\0\0");
        assert!(!valid(&row, &replacement));
        replacement.vtype = REG_BINARY;
        assert!(!valid(&item(SHC, "5", "x", &replacement), &replacement));
        assert!(!valid(&item(BADGE, "5", "x", &v), &v));
    }
    #[test]
    fn no_document_arguments_or_traversal() {
        let raw = multi("C:\\Links\\Demo.lnk\0C:\\Tools\\Demo.exe\0my-notes.txt\0\0");
        let (p, target, args) = parts(&raw).unwrap();
        assert!(!standard_link(&App::default(), &p, &target, &args));
        for s in [
            "C:\\..\\Demo.lnk\0C:\\x.exe\0\0",
            "\\\\server\\app.lnk\0C:\\x.exe\0\0",
            "C:\\a.lnk\0C:\\x.exe\0x\0surprise\0\0",
            "C:\\a.lnk\0C:\\x.exe\0",
            "C:\\a.lnk\0C:\\x.cmd\0\0",
        ] {
            assert!(parts(&multi(s)).is_none());
        }
    }
    #[test]
    fn suite_paths_require_the_original_install_and_publisher() {
        let Some(pf) = crate::empty_install::program_files(false) else {
            return;
        };
        let dir = pf.join("Git");
        let mut a = App {
            id: "HKLM:Git_is1".into(),
            name: "Git".into(),
            kind: "EXE".into(),
            publisher: "The Git Development Community".into(),
            location: dir.display().to_string(),
            uninstall: format!("\"{}\"", dir.join("unins000.exe").display()),
            icon: dir
                .join(r"ucrt64\share\git\git-for-windows.ico")
                .display()
                .to_string(),
            ..App::default()
        };
        assert_eq!(launchers(&a).len(), 3);
        a.shared = "Git Beta".into();
        assert!(launchers(&a).is_empty());
        a.shared.clear();
        a.publisher.push_str(" Beta");
        assert!(launchers(&a).is_empty());
        a.publisher = "The Git Development Community".into();
        a.location.push_str(" Beta");
        assert!(launchers(&a).is_empty());
    }

    #[test]
    fn history_copy_does_not_claim_the_parent_key() {
        let v = RegValue {
            vtype: REG_DWORD,
            bytes: 1u32.to_le_bytes().to_vec(),
        };
        let row = item(
            BADGE,
            r"{6D809377-6AF0-444B-8957-A3773F02200E}\Example\Demo.exe",
            "Demo",
            &v,
        );
        assert!(valid(&row, &v));
        for lang in [crate::Lang::Fr, crate::Lang::En] {
            let note = crate::held_notice(lang, &[&row], true);
            assert!(!note.contains("renomm") && !note.contains("renamed"));
            assert!(note.contains("valeurs") || note.contains("values"));
        }
    }
}
