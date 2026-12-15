//! Machine-wide application settings. A receipt proves ownership; a name
//! match, a path from the UI or administrator rights alone never do.
pub(crate) mod data;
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
    app_id: String,
    path: String,
    digest: String,
    modified: u64,
}

// Shared, read-only snapshot for an already opened ordinary registry leaf.
pub(crate) fn leaf_fingerprint(key: &RegKey) -> Option<(u64, String)> {
    let state = read(key)?;
    Some((state.modified, state.digest))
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

#[derive(Debug, PartialEq, Eq)]
enum Layout {
    Vendor,
    Direct,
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
    fn layout(&self, root: &Path, dir: &Path) -> Option<Layout> {
        let product = self.product.to_lowercase();
        if dir == root.join(self.vendor.to_lowercase()).join(&product) {
            return Some(Layout::Vendor);
        }
        (dir == root.join(product) && crate::empty_install::distinctive(self.product, self.vendor))
            .then_some(Layout::Direct)
    }

    fn fields(&self, snapshot: &Snapshot) -> Option<(PathBuf, Layout)> {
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
        let base = program_files(false)?;
        let root = inventory::reference_path(base.to_str()?)?;
        let layout = self.layout(&root, &dir)?;
        if crate::scope::retained_folder(&dir).is_some() {
            return None;
        }
        if layout == Layout::Direct {
            // A direct install must not be a second copy, even when the
            // alternate installation has lost its catalogue entry.
            let x86 = inventory::reference_path(program_files(true)?.to_str()?)?;
            let product = self.product.to_lowercase();
            let nested = PathBuf::from(self.vendor.to_lowercase()).join(&product);
            if !gone(&root.join(&nested)) || !gone(&x86.join(&nested)) || !gone(&x86.join(product))
            {
                return None;
            }
        }
        Some((dir, layout))
    }
}

fn program_files(x86: bool) -> Option<PathBuf> {
    #[cfg(test)]
    if std::env::var_os("PLUME_HIVE_CASE").is_some() {
        return Some(crate::cleanup::envpath(if x86 {
            "ProgramFiles(x86)"
        } else {
            "ProgramFiles"
        }));
    }
    crate::empty_install::program_files(x86)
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

fn other_software() -> &'static str {
    // The two views alias each other in the isolated app hive.
    #[cfg(test)]
    if std::env::var_os("PLUME_HIVE_CASE").is_some() {
        return "Fixture32";
    }
    "Software"
}

// An existing counterpart makes the product ambiguous, even if its 32-bit
// registration has disappeared. Never open a registry link along the way.
fn other_view_absent(leaf: &Leaf) -> bool {
    let mut key = RegKey::predef(HKEY_LOCAL_MACHINE);
    for segment in [other_software(), leaf.vendor, leaf.product] {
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

fn registered_leaf(app: &App) -> Option<Leaf<'_>> {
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
    Leaf::new(&app.publisher, &app.name)
}

fn inspect(app: &App, before: bool) -> Option<(Leaf<'_>, Snapshot)> {
    let leaf = registered_leaf(app)?;
    let parent = leaf.parent(false).ok()?;
    let key = open(&parent, leaf.product, 0).ok()?;
    let state = read(&key)?;
    let (dir, layout) = leaf.fields(&state)?;
    let icon = inventory::ReferenceTarget::icon_executable(&app.icon)?;
    let uninstaller = inventory::reference_path(&app.plan().ok()?.0)?;
    if state.version != app.version
        || inventory::reference_path(app.location.trim_end_matches('\\'))? != dir
        || icon == uninstaller
        || (layout == Layout::Direct
            && icon.file_stem()?.to_str()? != inventory::compact(leaf.product))
        || [icon, uninstaller].iter().any(|exe| {
            exe.parent() != Some(dir.as_path())
                || (before && (!crate::cleanup::plain(exe) || !exe.is_file()))
        })
        || (!before && !gone(&dir))
    {
        return None;
    }
    exclusive(&leaf, &dir, before.then_some(app))?;
    Some((leaf, state))
}

pub(crate) fn capture(app: &App) -> Option<Proof> {
    let (leaf, state) = inspect(app, true)?;
    Some(Proof {
        app_id: app.id.clone(),
        path: leaf.path(),
        digest: state.digest,
        modified: state.modified,
    })
}

fn separate_claim(dir: &Path, claim: &str) -> Option<()> {
    if claim.contains('~') {
        return None; // A possible DOS short path cannot establish disjointness.
    }
    let other = inventory::reference_path(claim.trim_end_matches('\\'))?;
    for (a, b) in dir.iter().zip(other.iter()) {
        if !crate::cleanup::same_windows_name(a.to_str()?, b.to_str()?)? {
            return Some(());
        }
    }
    None // Same directory or one contains the other.
}

// Include the publisher itself, siblings (even unregistered) and their
// descendants. Visit at most 64 keys across both views, at most four levels
// below the publisher. Failure to establish exclusivity leaves the data alone.
fn check_claims(
    key: &RegKey,
    view: u32,
    dir: &Path,
    skip: Option<&str>,
    depth: usize,
    remaining: &mut usize,
) -> Option<()> {
    *remaining = remaining.checked_sub(1)?;
    let start = key.query_info().ok()?;
    if (depth == 4 && start.sub_keys != 0)
        || start.sub_keys as usize > *remaining + usize::from(skip.is_some())
    {
        return None;
    }
    if let Some(claim) = snapshot::data_claim(key)? {
        separate_claim(dir, &claim)?;
    }
    let mut found = false;
    let mut names = key.enum_keys();
    for _ in 0..start.sub_keys {
        let name = names.next()?.ok()?;
        if name.is_empty() || name.contains(['\\', '/', '\0']) {
            return None;
        }
        if skip == Some(&name) {
            found = true;
            continue;
        }
        let child = open_in(key, &name, view).ok()?;
        check_claims(&child, view, dir, None, depth + 1, remaining)?;
    }
    let end = key.query_info().ok()?;
    (found == skip.is_some()
        && names.next().is_none()
        && start.sub_keys == end.sub_keys
        && start.last_write_time.dwHighDateTime == end.last_write_time.dwHighDateTime
        && start.last_write_time.dwLowDateTime == end.last_write_time.dwLowDateTime)
        .then_some(())
}

fn exclusive_data(leaf: &Leaf, parent: &RegKey, dir: &Path) -> Option<()> {
    let mut remaining = 64;
    check_claims(
        parent,
        KEY_WOW64_64KEY,
        dir,
        Some(leaf.product),
        0,
        &mut remaining,
    )?;
    let mut other = RegKey::predef(HKEY_LOCAL_MACHINE);
    for segment in [other_software(), leaf.vendor] {
        match open_in(&other, segment, KEY_WOW64_32KEY) {
            Ok(next) => other = next,
            Err(e) => return (e.kind() == ErrorKind::NotFound).then_some(()),
        }
    }
    check_claims(&other, KEY_WOW64_32KEY, dir, None, 0, &mut remaining)
}

// This only attests the declared path. The file policy must still validate the
// canonical ProgramData root, dedicated directory and exact contents.
fn declared_data(leaf: &Leaf, state: &Snapshot, before: Option<&App>) -> Option<PathBuf> {
    let raw = state.data_dir.as_deref()?;
    let dir = inventory::reference_path(raw)?;
    if !crate::fingerprint::valid_path(&dir) {
        return None;
    }
    exclusive(leaf, &dir, before)?;
    // Enumerating catalogues can take time. Reopen the original name, never
    // infer a data directory from a key already renamed into recovery.
    let parent = leaf.parent(false).ok()?;
    exclusive_data(leaf, &parent, &dir)?;
    let current = read(&open(&parent, leaf.product, 0).ok()?)?;
    if current.modified != state.modified || current.digest != state.digest {
        return None;
    }
    Some(PathBuf::from(raw))
}

pub(crate) fn data_dir(proof: &Proof, app: &App, before: bool) -> Option<PathBuf> {
    if proof.app_id != app.id {
        return None;
    }
    let (leaf, state) = inspect(app, before)?;
    if leaf.path() != proof.path || state.digest != proof.digest || state.modified != proof.modified
    {
        return None;
    }
    declared_data(&leaf, &state, before.then_some(app))
}

// Use the original machine leaf, never the saved copy or a path from the UI.
pub(crate) fn checked_data(item: &Item) -> Option<PathBuf> {
    let leaf = Leaf::from_item(item)?;
    let (_parent, key) = checked(item, false, false).ok()?;
    let state = read(&key)?;
    if state.digest != item.digest || state.modified != item.modified {
        return None;
    }
    declared_data(&leaf, &state, None)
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
    let (dir, layout) = leaf.fields(&state).ok_or(CHANGED)?;
    if ((!restore || layout == Layout::Direct) && !gone(&dir))
        || exclusive(&leaf, &dir, None).is_none()
    {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        App {
            id: "HKLM:ExampleAtlas".into(),
            key: format!(r"HKLM\{CATALOG}\ExampleAtlas"),
            scope: "PC".into(),
            kind: "EXE".into(),
            publisher: "Iris Soft".into(),
            name: "Cobalt Atlas".into(),
            ..App::default()
        }
    }

    #[test]
    fn a_matching_user_registration_is_never_machine_evidence() {
        assert!(registered_leaf(&app()).is_some());
        for (root, scope) in [
            ("HKCU", "Session"),
            ("HKLM32", "PC · 32 bits"),
            ("HKCU", "PC"),
        ] {
            let mut candidate = app();
            candidate.id = format!("{root}:ExampleAtlas");
            candidate.key = format!(r"{root}\{CATALOG}\ExampleAtlas");
            candidate.scope = scope.into();
            assert!(registered_leaf(&candidate).is_none());
        }
        let mut candidate = app();
        candidate.shared = "Cobalt Atlas Beta".into();
        assert!(registered_leaf(&candidate).is_none());
        candidate.shared.clear();
        candidate.inferred_metadata = true;
        assert!(registered_leaf(&candidate).is_none());
    }

    #[test]
    fn only_a_distinct_product_at_exactly_one_of_two_layouts() {
        let app = app();
        let leaf = registered_leaf(&app).unwrap();
        let base = Path::new(r"c:\program files");
        let classify = |relative: &str| leaf.layout(base, &base.join(relative));
        assert_eq!(classify("cobalt atlas"), Some(Layout::Direct));
        assert_eq!(classify(r"iris soft\cobalt atlas"), Some(Layout::Vendor));
        for bad in [
            "cobalt atlas beta",
            "iris soft",
            r"shared\cobalt atlas",
            r"cobalt atlas\bin",
            r"c:\program files (x86)\cobalt atlas",
            r"c:\users\test\appdata\local\programs\cobalt atlas",
        ] {
            assert_eq!(classify(bad), None, "{bad}");
        }
        for generic in [
            "Shared Files",
            "Windows Tools",
            "Common Components",
            "Support",
        ] {
            assert!(Leaf::new("Iris Soft", generic)
                .and_then(|leaf| leaf.layout(base, &base.join(generic.to_lowercase())))
                .is_none());
        }
    }

    #[test]
    fn shared_data_veto_is_bidirectional_and_component_aware() {
        let dir = Path::new(r"c:\programdata\cobalt atlas");
        for claim in [
            r"C:\PROGRAMDATA\Cobalt Atlas",
            r"C:\ProgramData\Cobalt Atlas\",
            r"C:\ProgramData\Cobalt Atlas\Profiles",
            r"C:\ProgramData",
            r"%PROGRAMDATA%\Cobalt Atlas",
            r"C:\PROGRA~3\COBALT~1",
            r"C:\ProgramData\Shared\..\Cobalt Atlas",
        ] {
            assert!(separate_claim(dir, claim).is_none(), "{claim}");
        }
        assert!(separate_claim(dir, r"C:\ProgramData\Cobalt Atlas Beta").is_some());
        assert!(separate_claim(dir, r"C:\ProgramData\Iris Soft\Shared").is_some());
    }
}
