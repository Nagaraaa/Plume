//! An indirect per-user reference is evidence only for the reference itself.
//! Never grant access to the named folder or other keys from its contents.
use super::{marker, options, tree, App, Item, Res};
use crate::{cleanup, empty_install, fingerprint, inventory, machine_key, scope, shortcuts};
use sha2::{Digest, Sha256};
use std::{fmt::Write, fs, io::ErrorKind, path::Path, ptr};
use windows_sys::Win32::{
    Foundation::ERROR_FILE_NOT_FOUND,
    Storage::FileSystem::DELETE,
    System::Registry::{
        RegQueryValueExW, KEY_READ, KEY_WOW64_64KEY, KEY_WRITE, REG_OPTION_OPEN_LINK, REG_SZ,
    },
};
use winreg::RegKey;

const PREFIX: &str = "hkcu-alias-v1:";
const NOTE: &str = "Ancien chemin d’installation";
const INVALID: &str = "Clé modifiée ou indisponible.";
const CATALOG: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

pub(crate) fn is_alias(it: &Item) -> bool {
    it.category == "Registre" && (it.note == NOTE || it.digest.starts_with(PREFIX))
}

fn alias(path: &str) -> Option<(&str, &str)> {
    let (vendor, name) = tree::parts(path)?;
    let compact = inventory::compact(name);
    (empty_install::distinctive(name, vendor)
        && scope::profile_product(vendor)
        && ![
            "shared",
            "common",
            "global",
            "partag",
            "commun",
            "settings",
            "config",
            "default",
            "preferences",
            "préférences",
            "products",
            "installer",
            "suite",
            "plume",
        ]
        .iter()
        .any(|p| compact.contains(p)))
    .then_some((vendor, name))
}

// Query only one bounded field on publisher and sibling keys. Expansion,
// truncated data, ambiguous terminators and unreadable values veto the scan.
fn claim(key: &RegKey) -> Option<Option<String>> {
    let mut buffer = [0u16; 512];
    let mut size = size_of_val(&buffer) as u32;
    let mut kind = 0;
    // SAFETY: size is the number of writable bytes in the live UTF-16 buffer.
    let status = unsafe {
        RegQueryValueExW(
            key.raw_handle(),
            windows_sys::w!("InstallDir"),
            ptr::null(),
            &mut kind,
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Some(None);
    }
    if status != 0 {
        return None;
    }
    Some(Some(literal(kind, size as usize, &buffer)?))
}

fn literal(kind: u32, size: usize, buffer: &[u16]) -> Option<String> {
    if kind != REG_SZ || !size.is_multiple_of(2) {
        return None;
    }
    let units = buffer.get(..size / 2)?.strip_suffix(&[0])?;
    if units.is_empty() || units.contains(&0) {
        return None;
    }
    String::from_utf16(units).ok()
}

fn overlapping(dir: &Path, other: &str) -> Option<bool> {
    if other.contains('~') {
        return None;
    }
    let path = inventory::reference_path(other.trim_end_matches('\\'))?;
    for (a, b) in dir.iter().zip(path.iter()) {
        if !cleanup::same_windows_name(a.to_str()?, b.to_str()?)? {
            return Some(false);
        }
    }
    Some(true)
}

fn check_claim(
    dir: &Path,
    location: &str,
    value: &str,
    values: u32,
    already_found: bool,
) -> Option<bool> {
    if !overlapping(dir, value)? {
        return Some(false);
    }
    (value == location && !already_found && values == 1).then_some(true)
}

// Require exactly one direct claimant, never the publisher. Nested references,
// overlaps and a second matching key are ambiguous, even without registration.
fn claimant(base: &RegKey, location: &str) -> Option<String> {
    let dir = inventory::reference_path(location)?;
    let info = base.query_info().ok()?;
    if info.sub_keys > 64 || claim(base)?.is_some() {
        return None;
    }
    let mut found = None;
    let mut keys = base.enum_keys();
    for _ in 0..info.sub_keys {
        let name = keys.next()?.ok()?;
        if name.is_empty() || name.contains(['\\', '/', '\0']) || crate::cancelled() {
            return None;
        }
        let key = options::open(base, &name, 0)?;
        let before = key.query_info().ok()?;
        if before.sub_keys != 0 {
            return None;
        }
        if let Some(value) = claim(&key)? {
            if check_claim(&dir, location, &value, before.values, found.is_some())? {
                found = Some(name);
            }
        }
        if options::modified(&before) != options::modified(&key.query_info().ok()?) {
            return None;
        }
    }
    let end = base.query_info().ok()?;
    (keys.next().is_none()
        && info.sub_keys == end.sub_keys
        && options::modified(&info) == options::modified(&end))
    .then_some(found?)
}

fn conflicts(alias: &str, product: &str, label: &str) -> bool {
    scope::edition_conflict(label, |name| {
        [alias, product].iter().any(|target| {
            cleanup::same_windows_name(name, target) != Some(false)
                || inventory::compact(name) == inventory::compact(target)
        })
    })
}

fn text(key: &RegKey, field: &str) -> Option<String> {
    match key.get_value::<String, _>(field) {
        Ok(value) => Some(value),
        Err(e) if e.kind() == ErrorKind::NotFound => Some(String::new()),
        Err(_) => None,
    }
}

// Include hidden registrations as vetoes. A changed, inaccessible or
// incomplete catalogue cannot establish exclusivity. No publisher-wide veto
// for an independently registered edition with disjoint paths.
fn exclusive(location: &str, path: &str, before: Option<&App>) -> Option<()> {
    let (vendor, alias) = alias(path)?;
    let dir = inventory::reference_path(location)?;
    let product = Path::new(location).file_name()?.to_str()?;
    let qualified = format!("{vendor} {alias}");
    let target = format!(r"{}\", dir.display());
    let mut matched = false;
    for (root, view, tag, _) in inventory::roots() {
        let list = match RegKey::predef(root).open_subkey_with_flags(CATALOG, KEY_READ | view) {
            Ok(k) => k,
            Err(e) if tag == "HKLM32" && e.kind() == ErrorKind::NotFound => continue,
            Err(_) => return None,
        };
        let start = list.query_info().ok()?;
        if start.sub_keys > 4096 {
            return None;
        }
        let mut keys = list.enum_keys();
        for _ in 0..start.sub_keys {
            let id = keys.next()?.ok()?;
            if crate::cancelled() {
                return None;
            }
            let key = if view == KEY_WOW64_64KEY {
                options::open(&list, &id, 0)?
            } else {
                let key = list
                    .open_subkey_with_options_flags(&id, REG_OPTION_OPEN_LINK, KEY_READ | view)
                    .ok()?;
                if !matches!(key.get_raw_value("SymbolicLinkValue"), Err(e) if e.kind() == ErrorKind::NotFound)
                {
                    return None;
                }
                key
            };
            if let Some(app) = before.filter(|a| a.id == format!("{tag}:{id}")) {
                if matched
                    || ![
                        ("DisplayName", &app.name),
                        ("DisplayVersion", &app.version),
                        ("Publisher", &app.publisher),
                        ("InstallLocation", &app.location),
                        ("DisplayIcon", &app.icon),
                        ("UninstallString", &app.uninstall),
                    ]
                    .iter()
                    .all(|(field, value)| tree::matches_text(&key, field, value))
                {
                    return None;
                }
                matched = true;
                continue;
            }
            let name = text(&key, "DisplayName")?;
            let other =
                crate::native::expand(text(&key, "InstallLocation")?.trim().trim_matches('"'))
                    .replace('/', "\\");
            if conflicts(alias, product, &name)
                || conflicts(alias, &qualified, &name)
                || conflicts(alias, &qualified, &text(&key, "Publisher")?)
                || conflicts(alias, product, &id)
                || (!other.is_empty() && overlapping(&dir, &other)?)
            {
                return None;
            }
            for field in ["DisplayIcon", "UninstallString", "QuietUninstallString"] {
                let command = crate::native::expand(&text(&key, field)?)
                    .replace('/', "\\")
                    .to_lowercase();
                if command.contains(&target) || command.contains('~') {
                    return None;
                }
            }
        }
        let end = list.query_info().ok()?;
        if keys.next().is_some()
            || start.sub_keys != end.sub_keys
            || options::modified(&start) != options::modified(&end)
        {
            return None;
        }
    }
    (matched == before.is_some()).then_some(())
}

fn target<'a>(path: &str, location: &'a str) -> Option<&'a Path> {
    let (publisher, alias) = alias(path)?;
    let dir = Path::new(location);
    let name = dir.file_name()?.to_str()?;
    (scope::is_program_folder(dir)
        && location
            == cleanup::envpath("LOCALAPPDATA")
                .join("Programs")
                .join(name)
                .to_str()?
        && fingerprint::valid_path(dir)
        && !location.contains('~')
        && scope::retained_folder(dir).is_none()
        && empty_install::distinctive(name, publisher)
        && !conflicts(alias, alias, name))
    .then_some(dir)
}

fn installation(dir: &Path, primary: Option<&str>) -> Option<String> {
    let mut skipped = false;
    let hash = fingerprint::checked_tree(dir, 32 * 1024 * 1024, |entry, folder| {
        if folder || entry.components().count() != 1 {
            return None;
        }
        let include = crate::residue::install_entry(entry.to_str()?, primary)?;
        if !include && std::mem::replace(&mut skipped, true) {
            return None;
        }
        Some(include)
    })
    .ok()?;
    (skipped == primary.is_some()).then_some(hash)
}

fn absent_or_unchanged(dir: &Path, expected: &str) -> bool {
    dir.parent().is_some_and(cleanup::plain)
        && match fs::symlink_metadata(dir) {
            Ok(_) => installation(dir, None).as_deref() == Some(expected),
            Err(e) => e.kind() == ErrorKind::NotFound,
        }
}

fn digest(path: &str, key: &str, folder: &str) -> String {
    let mut hash = Sha256::new();
    for part in [PREFIX, path, key, folder] {
        hash.update(part.as_bytes());
        hash.update([0]);
    }
    let mut result = PREFIX.to_owned();
    for byte in hash.finalize() {
        write!(result, "{byte:02x}").expect("String write");
    }
    format!("{result}:{folder}")
}

#[derive(PartialEq)]
struct State {
    stamp: u64,
    location: String,
    digest: String,
}

fn read(key: &RegKey, path: &str, folder: &str) -> Option<State> {
    let stamp = machine_key::leaf_fingerprint(key)?;
    let location = claim(key)??;
    target(path, &location)?;
    if key.query_info().ok()?.values != 1 || stamp != machine_key::leaf_fingerprint(key)? {
        return None;
    }
    Some(State {
        stamp: stamp.0,
        location,
        digest: digest(path, &stamp.1, folder),
    })
}

pub(crate) struct Proof {
    id: String,
    path: String,
    folder: String,
    state: State,
}

pub(crate) fn capture(app: &App) -> Option<Proof> {
    let (product, exe) = tree::product(app)?;
    if app.version.is_empty()
        || !app.family.is_empty()
        || exe.file_stem()?.to_str()? != inventory::compact(&app.name)
        || !scope::local_uninstaller_present(app)
    {
        return None;
    }
    let base = tree::parent(&product, false)?;
    let name = claimant(&base, &app.location)?;
    let path = format!(r"HKCU\Software\{}\{name}", app.publisher);
    let dir = target(&path, &app.location)?;
    if conflicts(&name, &name, super::orphan_leaf(&app.key)?) {
        return None;
    }
    exclusive(&app.location, &path, Some(app))?;
    let folder = installation(dir, Some(exe.file_name()?.to_str()?))?;
    let state = read(&options::open(&base, &name, 0)?, &path, &folder)?;
    (state.location == app.location).then(|| Proof {
        id: app.id.clone(),
        path,
        folder,
        state,
    })
}

impl Proof {
    fn item(&self, app: &App, current: &[App]) -> Option<Item> {
        let (vendor, name) = alias(&self.path)?;
        let dir = target(&self.path, &app.location)?;
        let base = tree::parent(&self.path, false)?;
        if self.id != app.id
            || self.state.location != app.location
            || app.publisher != vendor
            || dir.file_name()?.to_str()? != app.name
            || !crate::reviewed::unique(app, current)
            || inventory::exact_registration(app).ok()?
            || !shortcuts::exclusive_directory(
                app,
                &inventory::reference_path(&app.location)?,
                current,
            )
            || !absent_or_unchanged(dir, &self.folder)
            || claimant(&base, &app.location)? != name
            || read(&options::open(&base, name, 0)?, &self.path, &self.folder)? != self.state
        {
            return None;
        }
        exclusive(&app.location, &self.path, None)?;
        Some(Item {
            path: self.path.clone(),
            id: self.path.clone(),
            name: name.into(),
            category: "Registre".into(),
            note: NOTE.into(),
            bytes: 0,
            movable: true,
            partial: false,
            reviewed: false,
            system_bin: false,
            safety: None,
            digest: self.state.digest.clone(),
            modified: self.state.stamp,
            date: String::new(),
        })
    }

    pub(crate) fn offer(&self, rows: &mut Vec<Item>, app: &App, current: &[App]) {
        if rows
            .iter()
            .all(|item| cleanup::same_windows_name(&item.path, &self.path) == Some(false))
        {
            if let Some(item) = self.item(app, current) {
                rows.push(item);
            }
        }
    }
}

pub(crate) fn recheck(
    chosen: &[&Item],
    app: &App,
    current: &[App],
    proof: Option<&Proof>,
) -> Res<()> {
    let mut verified = proof
        .and_then(|proof| proof.item(app, current))
        .ok_or(INVALID)?;
    let mut aliases = chosen.iter().copied().filter(|row| is_alias(row));
    let row = aliases.next().ok_or(INVALID)?;
    verified.id.clone_from(&row.id);
    if aliases.next().is_some() || &verified != row {
        return Err(INVALID.into());
    }
    Ok(())
}

fn receipt(item: &Item) -> Option<(String, &str)> {
    let (a, b) = item.digest.strip_prefix(PREFIX)?.split_once(':')?;
    let (time, pid) = item.id.split_once('-')?;
    if item.category != "Registre"
        || item.note != NOTE
        || item.bytes != 0
        || !item.movable
        || item.partial
        || item.reviewed
        || item.system_bin
        || item.modified == 0
        || alias(&item.path)?.1 != item.name
        || !(12..=21).contains(&time.len())
        || !(1..=10).contains(&pid.len())
        || !time.bytes().chain(pid.bytes()).all(|b| b.is_ascii_digit())
        || ![a, b].iter().all(|s| {
            s.len() == 64
                && s.bytes()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        })
    {
        return None;
    }
    Some((format!("{}-UserAlias", marker(&item.id)?), b))
}

pub(super) fn retained(item: &Item) -> bool {
    receipt(item)
        .and_then(|(name, _)| options::open(&tree::parent(&item.path, false)?, &name, 0))
        .is_some()
}

pub(super) fn exchange(item: &Item, restore: bool) -> Res<()> {
    let (saved, folder) = receipt(item).ok_or(INVALID)?;
    let (from, to) = if restore {
        (&saved, &item.name)
    } else {
        (&item.name, &saved)
    };
    let base = tree::parent(&item.path, true).ok_or(INVALID)?;
    let key = options::open(&base, from, KEY_WRITE | DELETE).ok_or(INVALID)?;
    let state = read(&key, &item.path, folder).ok_or(INVALID)?;
    if state.digest != item.digest || (!restore && state.stamp != item.modified) {
        return Err(INVALID.into());
    }
    // Both operations require an unclaimed target. The install folder may already be parked.
    exclusive(&state.location, &item.path, None).ok_or(INVALID)?;
    if !absent_or_unchanged(Path::new(&state.location), folder)
        || claimant(&base, &state.location).as_ref() != Some(from)
        || read(&key, &item.path, folder).as_ref() != Some(&state)
    {
        return Err(INVALID.into());
    }
    if !matches!(
        base.open_subkey_with_options_flags(to, REG_OPTION_OPEN_LINK, KEY_READ | KEY_WOW64_64KEY),
        Err(e) if e.kind() == ErrorKind::NotFound
    ) {
        return Err("La destination existe ou est inaccessible.".into());
    }
    options::rename(&key, to)?;
    let live = options::open(&base, to, 0).ok_or(INVALID)?;
    if read(&live, &item.path, folder).ok_or(INVALID)?.digest != item.digest {
        return Err(INVALID.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const PATH: &str = r"HKCU\Software\Orion Studio\Quartz2";

    #[test]
    fn only_a_single_exact_terminated_string_is_evidence() {
        let value = [65, 66, 0];
        assert_eq!(literal(REG_SZ, 6, &value).as_deref(), Some("AB"));
        for size in [0, 1, 2, 4, 5, 7, 8] {
            assert!(literal(REG_SZ, size, &value).is_none());
        }
        for kind in [0, 2, 3, 4, 7] {
            assert!(literal(kind, 6, &value).is_none());
        }
        for bad in [[0, 65, 0], [65, 0, 0], [0xd800, 66, 0]] {
            assert!(literal(REG_SZ, 6, &bad).is_none());
        }
    }

    #[test]
    fn duplicate_extra_and_overlapping_claims_veto_the_reference() {
        let location = r"C:\Profile\Programs\Agate Studio";
        let dir = inventory::reference_path(location).unwrap();
        let check =
            |claim: &str, count, duplicate| check_claim(&dir, location, claim, count, duplicate);
        assert_eq!(check(location, 1, false), Some(true));
        assert_eq!(check(location, 1, true), None);
        assert_eq!(check(location, 2, false), None);
        assert_eq!(check(&location.to_lowercase(), 1, false), None);
        assert_eq!(check(&format!(r"{location}\bin"), 1, false), None);
        assert_eq!(check(r"C:\Profile\Programs", 1, false), None);
        assert_eq!(check(&format!("{location} Beta"), 2, true), Some(false));
    }

    #[test]
    fn only_a_distinct_user_leaf_can_be_an_alias() {
        assert!(alias(PATH).is_some());
        for p in [
            r"HKLM\Software\Orion Studio\Quartz2",
            r"HKCU\Software\Orion Studio",
            r"HKCU\Software\Orion Studio\Quartz2\More",
            r"HKCU\Software\Orion Studio\Shared",
            r"HKCU\Software\Orion Studio\SharedData",
            r"HKCU\Software\Orion Studio\Commun",
            r"HKCU\Software\Orion Studio\Orion Studio",
            r"HKCU\Software\Classes\Quartz2",
            r"HKCU\Software\Microsoft\Quartz2",
        ] {
            assert!(alias(p).is_none(), "{p}");
        }
    }

    #[test]
    fn another_edition_and_noncanonical_claims_do_not_prove_exclusivity() {
        let dir = Path::new(r"c:\profile\programs\agate studio");
        for other in [
            r"C:\Profile\Programs",
            r"C:\PROFILE\Programs\Agate Studio",
            r"C:\Profile\Programs\Agate Studio\bin",
        ] {
            assert_eq!(overlapping(dir, other), Some(true));
        }
        for other in [
            r"C:\Profile\Programs\AGATES~1",
            r"%LOCALAPPDATA%\Programs\Agate Studio",
            r"C:\Profile\..\Other",
        ] {
            assert_eq!(overlapping(dir, other), None);
        }
        assert_eq!(
            overlapping(dir, r"C:\Profile\Programs\Agate Studio Beta"),
            Some(false)
        );
        for candidate in ["Quartz2", "Quartz2 2.4.0", "Agate Studio", "AgateStudio"] {
            assert!(conflicts("Quartz2", "Agate Studio", candidate));
        }
        assert!(!conflicts("Quartz2", "Agate Studio", "Agate Studio Beta"));
    }

    #[test]
    fn receipt_binds_the_original_path_value_and_directory() {
        let folder = "a".repeat(64);
        let value = "e".repeat(64);
        let mut item = Item {
            id: "123456789012-1".into(),
            name: "Quartz2".into(),
            path: PATH.into(),
            digest: digest(PATH, &value, &folder),
            modified: 8,
            bytes: 0,
            date: String::new(),
            note: NOTE.into(),
            category: "Registre".into(),
            movable: true,
            reviewed: false,
            partial: false,
            system_bin: false,
            safety: None,
        };
        assert_eq!(
            receipt(&item).unwrap().0,
            "Plume-Saved-123456789012-1-UserAlias"
        );
        assert_ne!(item.digest, digest(PATH, &value, &"c".repeat(64)));
        assert_ne!(item.digest, digest(PATH, &"b".repeat(64), &folder));
        assert_ne!(item.digest, digest(&format!("{PATH}2"), &value, &folder));
        assert!(recheck(&[&item], &App::default(), &[], None).is_err());
        item.id.push_str("-3");
        assert!(receipt(&item).is_none());
        item.id = "123456789012-1".into();
        item.digest.push('0');
        assert!(receipt(&item).is_none());
    }
}
