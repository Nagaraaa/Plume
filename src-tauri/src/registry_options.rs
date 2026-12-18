//! Product-specific HKCU policy for Options+. The vendor key and
//! its other products are never enumerated, renamed or used as destinations.
use super::{marker, App, Item, Res};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fmt::Write, io::ErrorKind, ptr};
use windows_sys::Win32::{
    Foundation::ERROR_FILE_NOT_FOUND,
    Storage::FileSystem::DELETE,
    System::Registry::{
        RegEnumValueW, RegQueryValueExW, RegRenameKey, KEY_CREATE_SUB_KEY, KEY_READ,
        KEY_WOW64_64KEY, KEY_WRITE, REG_LINK, REG_OPTION_OPEN_LINK, REG_QWORD,
    },
};
use winreg::{RegKey, RegKeyMetadata};

pub(super) const PATH: &str = r"HKCU\Software\Logitech\LogiOptionsPlus";
const NAME: &str = "LogiOptionsPlus";
const INVALID: &str = "Clé modifiée ou indisponible.";
const MAX_TREE_BYTES: usize = 2 * 1024 * 1024;
const MAX_VALUE_BYTES: u32 = 1024 * 1024;
const MAX_VALUES: u32 = 256;
const MAX_NAME: usize = 1024;

pub(super) fn registered(app: &App) -> bool {
    crate::native::logi::product(app)
        || app.name.eq_ignore_ascii_case("Logi Options+")
        || app.name.eq_ignore_ascii_case(NAME)
}

pub(super) fn reserved(it: &Item) -> bool {
    it.path.eq_ignore_ascii_case(PATH) || !it.digest.is_empty()
}

fn exact(it: &Item) -> bool {
    it.category == "Registre"
        && it.path == PATH
        && it.name == NAME
        && !it.partial
        && !it.system_bin
        && it.bytes == 0
}

// Each segment is opened independently. A missing, unreadable or linked
// segment cannot be treated as an ordinary registry key.
pub(crate) fn open(base: &RegKey, name: &str, extra: u32) -> Option<RegKey> {
    let key = base
        .open_subkey_with_options_flags(
            name,
            REG_OPTION_OPEN_LINK,
            KEY_READ | KEY_WOW64_64KEY | extra,
        )
        .ok()?;
    let mut kind = 0;
    // SAFETY: the key is live and no value data is requested.
    let status = unsafe {
        RegQueryValueExW(
            key.raw_handle(),
            windows_sys::w!("SymbolicLinkValue"),
            ptr::null(),
            &mut kind,
            ptr::null_mut(),
            ptr::null_mut(),
        )
    };
    (status == ERROR_FILE_NOT_FOUND).then_some(key)
}

fn parent(root: &RegKey, write: bool) -> Option<RegKey> {
    let software = open(root, "Software", 0)?;
    open(
        &software,
        "Logitech",
        if write { KEY_CREATE_SUB_KEY } else { 0 },
    )
}

pub(super) fn modified(info: &RegKeyMetadata) -> u64 {
    (u64::from(info.last_write_time.dwHighDateTime) << 32)
        | u64::from(info.last_write_time.dwLowDateTime)
}

// Bound allocations even if the key changes during enumeration. Never log or
// serialize the underlying value names or data, including the default value.
pub(super) fn values(
    key: &RegKey,
    info: &RegKeyMetadata,
    budget: &mut usize,
    hash: &mut Sha256,
) -> Option<()> {
    if info.values > MAX_VALUES
        || info.max_value_name_len as usize > MAX_NAME
        || info.max_value_len > MAX_VALUE_BYTES
    {
        return None;
    }
    let mut name = [0u16; MAX_NAME + 1];
    let mut bytes = vec![0u8; info.max_value_len.max(1) as usize];
    let mut rows = BTreeMap::new();
    for index in 0..info.values {
        let mut count = name.len() as u32;
        let mut length = bytes.len() as u32;
        let mut kind = 0;
        // SAFETY: both arrays are writable to their stated lengths. A changed
        // entry or a larger return value fails this snapshot without retrying.
        let status = unsafe {
            RegEnumValueW(
                key.raw_handle(),
                index,
                name.as_mut_ptr(),
                &mut count,
                ptr::null(),
                &mut kind,
                bytes.as_mut_ptr(),
                &mut length,
            )
        };
        if status != 0 || count as usize > MAX_NAME || kind == REG_LINK || kind > REG_QWORD {
            return None;
        }
        let data = bytes.get(..length as usize)?;
        *budget = budget.checked_sub(data.len())?;
        let mut row = Sha256::new();
        row.update(kind.to_le_bytes());
        row.update(length.to_le_bytes());
        row.update(data);
        if rows
            .insert(name[..count as usize].to_vec(), row.finalize())
            .is_some()
        {
            return None;
        }
    }
    hash.update(info.values.to_le_bytes());
    for (name, digest) in rows {
        hash.update((name.len() as u32).to_le_bytes());
        for unit in name {
            hash.update(unit.to_le_bytes());
        }
        hash.update(digest);
    }
    Some(())
}

fn read_tree(key: &RegKey) -> Option<(u64, String)> {
    let mut hash = Sha256::new();
    hash.update(PATH.as_bytes());
    let mut budget = MAX_TREE_BYTES;
    let root = key.query_info().ok()?;
    if root.sub_keys > 1 {
        return None;
    }
    values(key, &root, &mut budget, &mut hash)?;
    hash.update(root.sub_keys.to_le_bytes());
    if root.sub_keys == 1 {
        if key.enum_keys().next()?.ok()? != "Data" {
            return None;
        }
        let data = open(key, "Data", 0)?;
        let child = data.query_info().ok()?;
        if child.sub_keys != 0 {
            return None;
        }
        hash.update(b"Data");
        values(&data, &child, &mut budget, &mut hash)?;
        if modified(&child) != modified(&data.query_info().ok()?) {
            return None;
        }
    }
    let stamp = modified(&root);
    if stamp == 0 || stamp != modified(&key.query_info().ok()?) {
        return None;
    }
    let mut digest = String::with_capacity(64);
    for byte in hash.finalize() {
        write!(&mut digest, "{byte:02x}").ok()?;
    }
    Some((stamp, digest))
}

fn snapshot(key: &RegKey) -> Option<(u64, String)> {
    let first = read_tree(key)?;
    (read_tree(key)? == first).then_some(first)
}

pub(super) fn enable(root: &RegKey, it: &mut Item) -> bool {
    if !exact(it) {
        return false;
    }
    it.movable = false;
    let Some((stamp, digest)) = parent(root, false)
        .and_then(|base| open(&base, NAME, 0))
        .and_then(|key| snapshot(&key))
    else {
        return false;
    };
    // A recheck of an existing row must never silently bless changed data.
    if !it.digest.is_empty() && (it.digest != digest || it.modified != stamp) {
        return false;
    }
    it.modified = stamp;
    it.digest = digest;
    it.movable = true;
    true
}

fn saved_name(it: &Item) -> Option<String> {
    if !exact(it)
        || !it.movable
        || !it.reviewed
        || it.modified == 0
        || it.digest.len() != 64
        || !it.digest.bytes().all(|c| c.is_ascii_hexdigit())
    {
        return None;
    }
    let (time, process) = it.id.split_once('-')?;
    if time.is_empty() || process.is_empty() || process.contains('-') {
        return None;
    }
    // A changed manifest must not turn this into a generic saved leaf.
    Some(format!("{}-OptionsPlus", marker(&it.id)?))
}

pub(super) fn retained(root: &RegKey, it: &Item) -> bool {
    // A changed backup remains visible. Exchange verifies its contents again.
    saved_name(it)
        .and_then(|saved| open(&parent(root, false)?, &saved, 0))
        .is_some()
}

pub(super) fn exchange(root: &RegKey, it: &Item, restore: bool) -> Res<()> {
    let saved = saved_name(it).ok_or("Clé non prise en charge.")?;
    let (from, to) = if restore {
        (saved.as_str(), NAME)
    } else {
        (NAME, saved.as_str())
    };
    let base = parent(root, true).ok_or(INVALID)?;
    let key = open(&base, from, KEY_WRITE | DELETE).ok_or(INVALID)?;
    if !matches!(
        base.open_subkey_with_options_flags(to, REG_OPTION_OPEN_LINK, KEY_READ | KEY_WOW64_64KEY),
        Err(e) if e.kind() == ErrorKind::NotFound
    ) {
        return Err("La destination existe ou est inaccessible.".into());
    }
    // Renaming may change the root timestamp. The content digest is independent
    // of both the physical key name and timestamps, including on restoration.
    let (stamp, digest) = snapshot(&key).ok_or(INVALID)?;
    if digest != it.digest || (!restore && stamp != it.modified) {
        return Err(INVALID.into());
    }
    rename(&key, to)
}

pub(super) fn rename(key: &RegKey, to: &str) -> Res<()> {
    let name: Vec<_> = to.encode_utf16().chain([0]).collect();
    // SAFETY: NULL selects the exact handle that was inspected above. Windows
    // renames that key in place, without merging or replacing a destination.
    let result = unsafe { RegRenameKey(key.raw_handle(), ptr::null(), name.as_ptr()) };
    if result != 0 {
        return Err(std::io::Error::from_raw_os_error(result as i32).to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    // These tests pass the private hive directly to each helper. They never
    // rebind a predefined key or read a Windows profile or machine inventory.
    fn private_hive(case: &str) -> RegKey {
        let mut dir = crate::isolated::fixture_dir().to_owned();
        for component in ["target", "qa"] {
            dir.push(component);
            if let Err(e) = fs::create_dir(&dir) {
                assert_eq!(e.kind(), ErrorKind::AlreadyExists);
            }
            assert!(crate::cleanup::plain(&dir));
        }
        dir.push(format!("options-{case}-{}", crate::stamp()));
        fs::create_dir(&dir).unwrap();
        RegKey::load_app_key(dir.join("private.dat"), true).unwrap()
    }

    fn fixture(case: &str) -> RegKey {
        let hive = private_hive(case);
        let parent = hive.create_subkey(r"Software\Logitech").unwrap().0;
        parent
            .create_subkey("LGHUB")
            .unwrap()
            .0
            .set_value("Keep", &1u32)
            .unwrap();
        let key = parent.create_subkey(NAME).unwrap().0;
        key.set_value("", &"Fixture").unwrap();
        key.create_subkey("Data")
            .unwrap()
            .0
            .set_value("Choice", &1u32)
            .unwrap();
        hive
    }

    fn row() -> Item {
        Item {
            id: "123456789012345-1".into(),
            path: PATH.into(),
            name: NAME.into(),
            category: "Registre".into(),
            bytes: 0,
            partial: false,
            movable: false,
            modified: 0,
            date: String::new(),
            note: String::new(),
            digest: String::new(),
            reviewed: false,
            system_bin: false,
            safety: None,
        }
    }

    #[test]
    fn empty_root_and_two_binary_values_survive_manifest_round_trip() {
        let hive = private_hive("binary");
        let path = r"Software\Logitech\LogiOptionsPlus\Data";
        let data = hive.create_subkey(path).unwrap().0;
        for (name, bytes) in [("First", vec![0, 1, 0]), ("Second", vec![2, 0, 255])] {
            data.set_raw_value(
                name,
                &winreg::RegValue {
                    vtype: winreg::enums::REG_BINARY,
                    bytes,
                },
            )
            .unwrap();
        }
        drop(data);
        let mut it = row();
        assert!(enable(&hive, &mut it));
        it.reviewed = true;
        let receipt = serde_json::to_string(&it).unwrap();
        assert!(!receipt.contains("First") && !receipt.contains("Second"));
        exchange(&hive, &it, false).unwrap();
        let saved: Item = serde_json::from_str(&receipt).unwrap();
        let mut altered = saved.clone();
        altered.path = r"HKCU\Software\Logitech\LGHUB".into();
        assert!(exchange(&hive, &altered, true).is_err());
        exchange(&hive, &saved, true).unwrap();
        let restored = hive.open_subkey(path).unwrap();
        assert_eq!(restored.get_raw_value("First").unwrap().bytes, [0, 1, 0]);
        assert_eq!(restored.get_raw_value("Second").unwrap().bytes, [2, 0, 255]);
    }

    #[test]
    fn exact_subtree_round_trip_preserves_data_and_sibling() {
        let hive = fixture("round-trip");
        let mut it = row();
        assert!(enable(&hive, &mut it));
        assert!(it.movable && !it.reviewed && it.digest.len() == 64);
        assert!(exchange(&hive, &it, false).is_err());
        it.reviewed = true;
        let base = parent(&hive, false).unwrap();
        exchange(&hive, &it, false).unwrap();
        assert!(base.open_subkey(NAME).is_err());
        assert!(retained(&hive, &it));
        assert!(base.open_subkey(marker(&it.id).unwrap()).is_err());
        exchange(&hive, &it, true).unwrap();
        assert!(!retained(&hive, &it));
        let restored = base.open_subkey(NAME).unwrap();
        assert_eq!(restored.get_value::<String, _>("").unwrap(), "Fixture");
        assert_eq!(
            restored
                .open_subkey("Data")
                .unwrap()
                .get_value::<u32, _>("Choice")
                .unwrap(),
            1
        );
        assert_eq!(
            base.open_subkey("LGHUB")
                .unwrap()
                .get_value::<u32, _>("Keep")
                .unwrap(),
            1
        );
    }

    #[test]
    fn changed_data_blocks_both_directions_even_at_the_same_size() {
        let hive = fixture("changed");
        let base = parent(&hive, false).unwrap();
        let mut it = row();
        assert!(enable(&hive, &mut it));
        it.reviewed = true;
        let change = |name: &str, value: u32| {
            base.open_subkey_with_flags(format!(r"{name}\Data"), KEY_WRITE)
                .unwrap()
                .set_value("Choice", &value)
                .unwrap();
        };
        change(NAME, 2);
        assert!(exchange(&hive, &it, false).is_err());
        assert!(base.open_subkey(NAME).is_ok());
        assert!(!enable(&hive, &mut it));
        let mut it = row();
        assert!(enable(&hive, &mut it));
        it.reviewed = true;
        exchange(&hive, &it, false).unwrap();
        change(&saved_name(&it).unwrap(), 3);
        assert!(exchange(&hive, &it, true).is_err());
        assert!(retained(&hive, &it));
        assert!(base.open_subkey(NAME).is_err());
    }

    #[test]
    fn recreated_destination_is_never_overwritten() {
        let hive = fixture("collision");
        let mut it = row();
        assert!(enable(&hive, &mut it));
        it.reviewed = true;
        exchange(&hive, &it, false).unwrap();
        let new_key = hive
            .create_subkey(r"Software\Logitech\LogiOptionsPlus")
            .unwrap()
            .0;
        new_key.set_value("Keep", &7u32).unwrap();
        assert!(exchange(&hive, &it, true).is_err());
        assert_eq!(new_key.get_value::<u32, _>("Keep").unwrap(), 7);
        assert!(retained(&hive, &it));
    }

    #[test]
    fn aliases_extra_subkeys_and_link_markers_are_not_eligible() {
        let hive = fixture("shape");
        for path in [
            r"HKLM\Software\Logitech\LogiOptionsPlus",
            r"HKCU\Software\Logitech",
            r"HKCU\Software\Logitech\LGHUB",
            r"HKCU\Software\Logitech\LogiOptionsPlus\Data",
            r"HKCU\Software\Logitech\LogiOptionsPlusBeta",
        ] {
            assert!(!enable(
                &hive,
                &mut Item {
                    path: path.into(),
                    ..row()
                }
            ));
        }
        let key = hive
            .open_subkey_with_flags(r"Software\Logitech\LogiOptionsPlus", KEY_WRITE)
            .unwrap();
        key.create_subkey("Other").unwrap();
        assert!(!enable(&hive, &mut row()));
        let deep = fixture("deep");
        deep.create_subkey(r"Software\Logitech\LogiOptionsPlus\Data\Child")
            .unwrap();
        assert!(!enable(&deep, &mut row()));
        let link = fixture("link");
        link.open_subkey_with_flags(r"Software\Logitech", KEY_WRITE)
            .unwrap()
            .set_value("SymbolicLinkValue", &"fixture")
            .unwrap();
        assert!(!enable(&link, &mut row()));
    }
}
