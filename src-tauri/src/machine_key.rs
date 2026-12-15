//! Machine-wide application settings. A receipt proves ownership; a name
//! match, a path from the UI or administrator rights alone never do.
mod permission;
mod snapshot;
#[cfg(test)]
pub(crate) use permission::TEST_PERMISSION;
#[cfg(not(test))]
pub(crate) use permission::{dispatch, CANCELLED, SWITCH};

use crate::{
    cleanup::Item,
    inventory::{self, App},
    registry, Res,
};
use snapshot::{ordinary, read, Snapshot};
use std::{
    fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
    ptr,
};
use windows_sys::Win32::{
    Storage::FileSystem::DELETE,
    System::Registry::{
        RegRenameKey, KEY_CREATE_SUB_KEY, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY, KEY_WRITE,
        REG_OPTION_OPEN_LINK,
    },
};
use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};

const VERIFIED: &str = "Clé de l’application vérifiée";
const PERMISSION: &str = "Clé de l’application vérifiée · autorisation Windows";
const UNPROVEN: &str = "Propriétaire de la clé non confirmé";
const CHANGED: &str = "Clé modifiée ou indisponible.";
const DENIED: &str = "Windows a refusé la modification. La clé reste en place.";
const OCCUPIED: &str = "La destination existe ou est inaccessible.";
const PREFIX: &str = r"HKLM\Software\";
const CATALOG: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

pub(crate) struct Proof {
    path: String,
    digest: String,
    modified: u64,
}

pub(crate) fn is_machine(item: &Item) -> bool {
    item.category == "Registre" && item.path.starts_with(r"HKLM\")
}

fn label(name: &str) -> bool {
    registry::allowed_part(name)
        && name.chars().count() >= 5
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || " ._+-()".contains(c))
        && name.chars().filter(|c| c.is_alphabetic()).count() >= 4
        && !matches!(
            name.to_lowercase().as_str(),
            "microsoft"
                | "microsoft corporation"
                | "windows"
                | "windows nt"
                | "internet explorer"
                | "component based servicing"
                | "drivers"
                | "shared files"
                | "common files"
                | "installshield"
                | "installer"
                | "policies"
                | "wow6432node"
                | "uninstall"
                | "autodesk"
                | "logitech"
                | "security"
                | "settings"
                | "products"
                | "mozilla"
                | "updates"
                | "shared"
                | "capabilities"
                | "registeredapplications"
        )
}

struct Leaf<'a> {
    vendor: &'a str,
    product: &'a str,
}

impl<'a> Leaf<'a> {
    fn new(vendor: &'a str, product: &'a str) -> Option<Self> {
        (label(vendor) && label(product) && !same(vendor, product))
            .then_some(Self { vendor, product })
    }
    fn from_item(it: &'a Item) -> Option<Self> {
        let (vendor, product) = it.path.strip_prefix(PREFIX)?.split_once('\\')?;
        if it.name != product
            || !is_machine(it)
            || !it.movable
            || it.partial
            || it.reviewed
            || it.system_bin
            || it.bytes != 0
            || it.modified == 0
            || !matches!(it.note.as_str(), VERIFIED | PERMISSION)
            || it.digest.len() != 64
            || !it.digest.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return None;
        }
        Self::new(vendor, product)
    }
    fn path(&self) -> String {
        format!(r"{PREFIX}{}\{}", self.vendor, self.product)
    }
    fn parent(&self, writable: bool) -> io::Result<RegKey> {
        let base = open(&RegKey::predef(HKEY_LOCAL_MACHINE), "Software", 0)?;
        open(
            &base,
            self.vendor,
            if writable { KEY_CREATE_SUB_KEY } else { 0 },
        )
    }
    fn fields(&self, snapshot: &Snapshot) -> Option<PathBuf> {
        if snapshot.publisher != self.vendor
            || snapshot.product != self.product
            || snapshot.version.is_empty()
            || snapshot.version.len() > 64
            || !snapshot
                .version
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || ".-_ ".contains(c))
        {
            return None;
        }
        let raw = snapshot.install_dir.trim_end_matches('\\');
        let dir = inventory::reference_path(raw)?;
        let base = program_files()?;
        let root = inventory::reference_path(base.to_str()?)?;
        let root = root.join(self.vendor.to_lowercase());
        (dir == root.join(self.product.to_lowercase())
            && crate::scope::retained_folder(&dir).is_none())
        .then_some(dir)
    }
}

fn program_files() -> Option<PathBuf> {
    #[cfg(test)]
    if std::env::var_os("PLUME_HIVE_CASE").is_some() {
        return Some(crate::cleanup::envpath("ProgramFiles"));
    }
    crate::empty_install::program_files(false)
}

fn same(a: &str, b: &str) -> bool {
    crate::cleanup::same_windows_name(a, b) != Some(false)
}

fn open(base: &RegKey, name: &str, extra: u32) -> io::Result<RegKey> {
    open_in(base, name, KEY_WOW64_64KEY | extra)
}

fn open_in(base: &RegKey, name: &str, flags: u32) -> io::Result<RegKey> {
    let key = base.open_subkey_with_options_flags(name, REG_OPTION_OPEN_LINK, KEY_READ | flags)?;
    if !ordinary(&key) {
        return Err(io::Error::from(ErrorKind::InvalidData));
    }
    Ok(key)
}

fn missing(base: &RegKey, name: &str) -> bool {
    matches!(open(base,name,0),Err(e) if e.kind()==ErrorKind::NotFound)
}

// Inaccessible, redirected or still occupied directories are not absence.
fn gone(dir: &Path) -> bool {
    for parent in dir.ancestors().collect::<Vec<_>>().into_iter().rev() {
        match fs::symlink_metadata(parent) {
            Ok(m) if m.is_dir() && !m.is_symlink() && crate::cleanup::plain(parent) => (),
            Err(e) if e.kind() == ErrorKind::NotFound => return true,
            _ => return false,
        }
    }
    false
}

fn text(key: &RegKey, name: &str) -> Option<String> {
    match key.get_value::<String, _>(name) {
        Ok(value) => Some(value.trim().to_owned()),
        Err(e) if e.kind() == ErrorKind::NotFound => Some(String::new()),
        Err(_) => None,
    }
}

// An existing counterpart makes the product ambiguous, even if its 32-bit
// registration has disappeared. Never open a registry link along the way.
fn other_view_absent(leaf: &Leaf) -> bool {
    let mut key = RegKey::predef(HKEY_LOCAL_MACHINE);
    for segment in ["Software", leaf.vendor, leaf.product] {
        // The two views alias each other in the isolated app hive.
        #[cfg(test)]
        let segment = if segment == "Software" && std::env::var_os("PLUME_HIVE_CASE").is_some() {
            "Fixture32"
        } else {
            segment
        };
        match open_in(&key, segment, KEY_WOW64_32KEY) {
            Ok(next) => key = next,
            Err(e) => return e.kind() == ErrorKind::NotFound,
        }
    }
    false
}

// Inspect both machine catalogues and the user's registrations, including
// hidden products. A failed enumeration cannot prove exclusivity.
fn exclusive(leaf: &Leaf, dir: &Path, before: Option<&App>) -> Option<()> {
    if !other_view_absent(leaf) {
        return None;
    }
    let mut matched = false;
    for (root, view, tag, _) in inventory::roots() {
        #[cfg(test)]
        if tag == "HKLM32" && std::env::var_os("PLUME_HIVE_CASE").is_some() {
            continue;
        }
        let list = match RegKey::predef(root).open_subkey_with_flags(CATALOG, KEY_READ | view) {
            Ok(k) => k,
            Err(e) if e.kind() == ErrorKind::NotFound && tag != "HKLM" => continue,
            Err(_) => return None,
        };
        let start = list.query_info().ok()?;
        let mut count = 0;
        for id in list.enum_keys() {
            let id = id.ok()?;
            count += 1;
            let key = list
                .open_subkey_with_options_flags(&id, REG_OPTION_OPEN_LINK, KEY_READ | view)
                .ok()?;
            let display = text(&key, "DisplayName")?;
            let publisher = text(&key, "Publisher")?;
            let location = text(&key, "InstallLocation")?;
            if let Some(app) = before.filter(|a| a.id == format!("{tag}:{id}")) {
                if matched
                    || display != leaf.product
                    || publisher != leaf.vendor
                    || location.trim_end_matches('\\') != app.location.trim_end_matches('\\')
                    || text(&key, "DisplayVersion")? != app.version
                {
                    return None;
                }
                matched = true;
                continue;
            }
            if same(&publisher, leaf.vendor)
                || crate::scope::edition_conflict(&display, |n| same(n, leaf.product))
                || (!location.is_empty()
                    && inventory::reference_path(location.trim_end_matches('\\'))
                        .is_some_and(|p| dir.starts_with(&p) || p.starts_with(dir)))
                || [text(&key, "DisplayIcon")?, text(&key, "UninstallString")?]
                    .iter()
                    .any(|s| {
                        s.to_lowercase()
                            .contains(&dir.to_string_lossy().to_lowercase())
                    })
            {
                return None;
            }
        }
        let end = list.query_info().ok()?;
        if count != start.sub_keys
            || count != end.sub_keys
            || start.last_write_time.dwHighDateTime != end.last_write_time.dwHighDateTime
            || start.last_write_time.dwLowDateTime != end.last_write_time.dwLowDateTime
        {
            return None;
        }
    }
    (matched == before.is_some()).then_some(())
}

pub(crate) fn capture(app: &App) -> Option<Proof> {
    let reg_id = app.id.strip_prefix("HKLM:")?;
    if reg_id.is_empty()
        || reg_id.contains(['\\', '/', '\0'])
        || app.key != format!(r"HKLM\{CATALOG}\{reg_id}")
        || app.scope != "PC"
        || app.kind != "EXE"
        || app.inferred_metadata
        || app.protected
        || app.missing
        || !app.shared.is_empty()
        || !app.family.is_empty()
    {
        return None;
    }
    let leaf = Leaf::new(&app.publisher, &app.name)?;
    let parent = leaf.parent(false).ok()?;
    let key = open(&parent, leaf.product, 0).ok()?;
    let state = read(&key)?;
    let dir = leaf.fields(&state)?;
    let icon = inventory::ReferenceTarget::icon_executable(&app.icon)?;
    let uninstaller = inventory::reference_path(&app.plan().ok()?.0)?;
    if state.version != app.version
        || inventory::reference_path(app.location.trim_end_matches('\\'))? != dir
        || icon == uninstaller
        || [icon, uninstaller].iter().any(|exe| {
            exe.parent() != Some(dir.as_path()) || !crate::cleanup::plain(exe) || !exe.is_file()
        })
    {
        return None;
    }
    exclusive(&leaf, &dir, Some(app))?;
    Some(Proof {
        path: leaf.path(),
        digest: state.digest,
        modified: state.modified,
    })
}

fn prove(item: &Item, app: &App, proof: &Proof) -> Option<()> {
    let leaf = Leaf::from_item(item)?;
    if item.path != proof.path
        || item.modified != proof.modified
        || item.digest != proof.digest
        || app.publisher != leaf.vendor
        || app.name != leaf.product
        || !app.shared.is_empty()
        || app.protected
        || app.missing
        || !app.id.starts_with("HKLM:")
    {
        return None;
    }
    checked(item, false, false).ok()?;
    Some(())
}

pub(crate) fn offer(rows: &mut [Item], app: &App, proof: Option<&Proof>) {
    for item in rows.iter_mut().filter(|it| is_machine(it)) {
        if item.path == format!(r"{PREFIX}{}\{}", app.publisher, app.name) {
            item.note = UNPROVEN.into();
        }
        let Some(proof) = proof.filter(|p| p.path == item.path) else {
            continue;
        };
        let mut candidate = item.clone();
        candidate.movable = true;
        candidate.modified = proof.modified;
        candidate.digest.clone_from(&proof.digest);
        candidate.note = VERIFIED.into();
        if prove(&candidate, app, proof).is_none() {
            continue;
        }
        let Ok(access) = access(&candidate, false) else {
            continue;
        };
        if !access {
            candidate.note = PERMISSION.into();
        }
        *item = candidate;
    }
}

pub(crate) fn recheck(chosen: &[&Item], app: &App, proof: Option<&Proof>) -> Res<()> {
    for item in chosen.iter().filter(|it| is_machine(it)) {
        prove(item, app, proof.ok_or(CHANGED)?).ok_or(CHANGED)?;
    }
    Ok(())
}

fn saved_name(id: &str) -> Option<String> {
    let (ticks, pid) = id.split_once('-')?;
    if !(12..=21).contains(&ticks.len())
        || !(1..=10).contains(&pid.len())
        || !ticks.bytes().chain(pid.bytes()).all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Some(format!("Plume-Saved-{id}-Machine64"))
}

pub(crate) fn retained(item: &Item) -> bool {
    let Some(leaf) = Leaf::from_item(item) else {
        return false;
    };
    let Some(name) = saved_name(&item.id) else {
        return false;
    };
    leaf.parent(false)
        .is_ok_and(|base| open(&base, &name, 0).is_ok())
}

// Discard a failed attempt's receipt only when both sides prove no move.
pub(crate) fn unchanged(item: &Item) -> bool {
    let Some(leaf) = Leaf::from_item(item) else {
        return false;
    };
    let Some(name) = saved_name(&item.id) else {
        return false;
    };
    let Ok(parent) = leaf.parent(false) else {
        return false;
    };
    missing(&parent, &name)
        && open(&parent, leaf.product, 0).is_ok_and(|key| {
            read(&key).is_some_and(|s| s.digest == item.digest && s.modified == item.modified)
        })
}

fn access(item: &Item, restore: bool) -> Res<bool> {
    #[cfg(test)]
    if TEST_PERMISSION.get().is_some() {
        return Ok(false);
    }
    let leaf = Leaf::from_item(item).ok_or(CHANGED)?;
    let from = if restore {
        saved_name(&item.id).ok_or(CHANGED)?
    } else {
        item.name.clone()
    };
    match leaf
        .parent(true)
        .and_then(|base| open(&base, &from, KEY_WRITE | DELETE))
    {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == ErrorKind::PermissionDenied => Ok(false),
        Err(_) => Err(CHANGED.into()),
    }
}

fn checked(item: &Item, restore: bool, write: bool) -> Res<(RegKey, RegKey)> {
    let leaf = Leaf::from_item(item).ok_or(CHANGED)?;
    let from = if restore {
        saved_name(&item.id).ok_or(CHANGED)?
    } else {
        item.name.clone()
    };
    let base = leaf.parent(write).map_err(|_| CHANGED)?;
    let key =
        open(&base, &from, if write { KEY_WRITE | DELETE } else { 0 }).map_err(|_| CHANGED)?;
    let state = read(&key).ok_or(CHANGED)?;
    if item.digest != state.digest || (!restore && item.modified != state.modified) {
        return Err(CHANGED.into());
    }
    let dir = leaf.fields(&state).ok_or(CHANGED)?;
    if (!restore && !gone(&dir)) || exclusive(&leaf, &dir, None).is_none() {
        return Err(CHANGED.into());
    }
    if restore && !missing(&base, &item.name) {
        return Err(OCCUPIED.into());
    }
    Ok((base, key))
}

fn rename(item: &Item, restore: bool) -> Res<()> {
    let saved = saved_name(&item.id).ok_or(CHANGED)?;
    let (from, to) = if restore {
        (&saved, &item.name)
    } else {
        (&item.name, &saved)
    };
    let (base, key) = checked(item, restore, true)?;
    if !missing(&base, to) {
        return Err(OCCUPIED.into());
    }
    let state = read(&key).ok_or(CHANGED)?;
    if state.digest != item.digest || (!restore && state.modified != item.modified) {
        return Err(CHANGED.into());
    }
    // The catalog check may take time. Ensure the inspected handle still
    // names the intended source and the destination is still free.
    let live = open(&base, from, 0).map_err(|_| CHANGED)?;
    let expected = permission::name(live.raw_handle()).ok_or(CHANGED)?;
    if permission::name(key.raw_handle()).as_ref() != Some(&expected) || !missing(&base, to) {
        return Err(CHANGED.into());
    }
    let change = |name: &str| {
        let wide: Vec<_> = name.encode_utf16().chain([0]).collect();
        // SAFETY: null selects this exact inspected handle. RegRenameKey
        // does not replace an occupied destination or reconstruct ACLs.
        unsafe { RegRenameKey(key.raw_handle(), ptr::null(), wide.as_ptr()) }
    };
    if change(to) != 0 {
        return Err(DENIED.into());
    }
    let valid = || {
        read(&key).is_some_and(|s| s.digest == item.digest)
            && open(&base, to, 0).is_ok_and(|k| read(&k).is_some_and(|s| s.digest == item.digest))
            && missing(&base, from)
    };
    if !valid() {
        if missing(&base, from) {
            change(from);
        }
        return Err(CHANGED.into());
    }
    Ok(())
}

pub(crate) fn exchange(item: &Item, restore: bool) -> crate::ChangeResult {
    if !access(item, restore)? {
        return permission::request(item, restore);
    }
    rename(item, restore).map_err(Into::into)
}
