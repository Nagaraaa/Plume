//! Read a single machine registry leaf without resolving links or copying it to disk.
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fmt::Write, mem::size_of_val, ptr};
use windows_sys::{
    Wdk::System::Registry::{KeyFlagsInformation, NtQueryKey},
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_INSUFFICIENT_BUFFER, ERROR_NO_MORE_ITEMS},
        Security::{
            GetSecurityDescriptorLength, IsValidSecurityDescriptor, DACL_SECURITY_INFORMATION,
            GROUP_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION,
        },
        System::Registry::{RegEnumValueW, RegGetKeySecurity, RegQueryValueExW, REG_LINK, REG_SZ},
    },
};
use winreg::{RegKey, RegKeyMetadata};

const MAX_VALUES: u32 = 256;
const MAX_NAME: usize = 1024;
const MAX_VALUE_BYTES: u32 = 1024 * 1024;
const MAX_TOTAL_BYTES: usize = 2 * 1024 * 1024;
const MAX_SECURITY_BYTES: u32 = 128 * 1024;

#[derive(Default)]
pub(super) struct Snapshot {
    pub(super) digest: String,
    pub(super) modified: u64,
    pub(super) install_dir: String,
    pub(super) publisher: String,
    pub(super) product: String,
    pub(super) version: String,
    pub(super) data_dir: Option<String>,
}

/// The caller must open each segment separately with REG_OPTION_OPEN_LINK.
/// A handle that already followed a link cannot tell us about the original key.
pub(super) fn ordinary(key: &RegKey) -> bool {
    // KeyFlagsInformation is reserved. Accept only the known 3-ULONG layout
    // (Wow64Flags, KeyFlags, ControlFlags) and no KeyFlags, including volatile
    // and link. See https://ntdoc.m417z.com/key_flags_information
    let mut flags = [u32::MAX; 3];
    let size = size_of_val(&flags) as u32;
    let mut written = 0;
    // SAFETY: the live key is borrowed, and the output is a DWORD-aligned buffer.
    let status = unsafe {
        NtQueryKey(
            key.raw_handle(),
            KeyFlagsInformation,
            flags.as_mut_ptr().cast(),
            size,
            &mut written,
        )
    };
    if status != 0 || written != size || flags[1] != 0 {
        return false;
    }
    // Also reject ordinary keys carrying a link marker, regardless of type.
    // SAFETY: the name is NUL-terminated. No value data is requested.
    let status = unsafe {
        RegQueryValueExW(
            key.raw_handle(),
            windows_sys::w!("SymbolicLinkValue"),
            ptr::null(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
        )
    };
    status == ERROR_FILE_NOT_FOUND
}

fn security(key: &RegKey) -> Option<Vec<u32>> {
    const PARTS: u32 =
        OWNER_SECURITY_INFORMATION | GROUP_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
    let mut size = 0;
    // SAFETY: query just the required length, without requesting SACL access.
    let status = unsafe { RegGetKeySecurity(key.raw_handle(), PARTS, ptr::null_mut(), &mut size) };
    if status != ERROR_INSUFFICIENT_BUFFER
        || !(20..=MAX_SECURITY_BYTES).contains(&size)
        || !size.is_multiple_of(4)
    {
        return None;
    }
    let mut words = vec![0u32; size as usize / 4];
    let descriptor = words.as_mut_ptr().cast();
    let mut written = size;
    // SAFETY: the aligned buffer holds exactly the advertised byte count. Only
    // inspect a complete self-relative descriptor returned by Windows.
    let valid = unsafe {
        RegGetKeySecurity(key.raw_handle(), PARTS, descriptor, &mut written) == 0
            && written == size
            && IsValidSecurityDescriptor(descriptor) != 0
            && GetSecurityDescriptorLength(descriptor) == size
    };
    valid.then_some(words)
}

fn modified(info: &RegKeyMetadata) -> u64 {
    (u64::from(info.last_write_time.dwHighDateTime) << 32)
        | u64::from(info.last_write_time.dwLowDateTime)
}

fn exact_text(kind: u32, bytes: &[u8]) -> Option<String> {
    if kind != REG_SZ || bytes.len() > 65536 {
        return None;
    }
    // No implicit expansion, trimming, lossy conversion, or embedded terminator.
    let (pairs, rest) = bytes.as_chunks::<2>();
    let (terminator, units) = pairs.split_last()?;
    if !rest.is_empty() || *terminator != [0, 0] || units.contains(&[0, 0]) {
        return None;
    }
    let wide: Vec<_> = units.iter().copied().map(u16::from_le_bytes).collect();
    String::from_utf16(&wide).ok()
}

// A sibling is only a veto. Read its one optional path, never its other data.
// Oversized, inaccessible or non-literal declarations are ambiguous.
pub(super) fn data_claim(key: &RegKey) -> Option<Option<String>> {
    let mut buffer = [0u8; 4096];
    let mut size = buffer.len() as u32;
    let mut kind = 0;
    // SAFETY: size describes the bounded writable buffer in bytes.
    let status = unsafe {
        RegQueryValueExW(
            key.raw_handle(),
            windows_sys::w!("DataDir"),
            ptr::null(),
            &mut kind,
            buffer.as_mut_ptr(),
            &mut size,
        )
    };
    match status {
        ERROR_FILE_NOT_FOUND => Some(None),
        0 => Some(Some(exact_text(kind, buffer.get(..size as usize)?)?)),
        _ => None,
    }
}

fn identity(snapshot: &mut Snapshot, name: &[u16], kind: u32, bytes: &[u8]) -> Option<()> {
    let name = String::from_utf16(name).ok()?;
    if name.contains('\0') {
        return None;
    }
    // Optional evidence only. A different type, spelling or truncated value
    // cannot authorize a directory and does not change legacy key eligibility.
    if name == "DataDir" {
        snapshot.data_dir = exact_text(kind, bytes);
        return Some(());
    }
    let (expected, field) = match name.to_ascii_lowercase().as_str() {
        "installlocation" => ("InstallLocation", &mut snapshot.install_dir),
        "publisher" => ("Publisher", &mut snapshot.publisher),
        "productname" => ("ProductName", &mut snapshot.product),
        "displayversion" => ("DisplayVersion", &mut snapshot.version),
        _ => return Some(()),
    };
    if name != expected {
        return None;
    }
    *field = exact_text(kind, bytes)?;
    Some(())
}

fn values(
    key: &RegKey,
    info: &RegKeyMetadata,
    snapshot: &mut Snapshot,
    hash: &mut Sha256,
) -> Option<()> {
    if info.values > MAX_VALUES
        || info.max_value_name_len as usize > MAX_NAME
        || info.max_value_len > MAX_VALUE_BYTES
    {
        return None;
    }
    let mut budget = MAX_TOTAL_BYTES;
    let mut name = [0u16; MAX_NAME + 1];
    let mut data = vec![0u8; info.max_value_len.max(1) as usize];
    let mut rows = BTreeMap::new();
    // Verify the end of enumeration too. A missing or extra row invalidates it.
    for index in 0..=info.values {
        let mut count = name.len() as u32;
        let mut size = data.len() as u32;
        let mut kind = 0;
        // SAFETY: both writable arrays are sized in the units required by Win32.
        let status = unsafe {
            RegEnumValueW(
                key.raw_handle(),
                index,
                name.as_mut_ptr(),
                &mut count,
                ptr::null(),
                &mut kind,
                data.as_mut_ptr(),
                &mut size,
            )
        };
        if index == info.values && status == ERROR_NO_MORE_ITEMS {
            break;
        }
        if status != 0
            || index == info.values
            || count > info.max_value_name_len
            || size > info.max_value_len
            || kind == REG_LINK
        {
            return None;
        }
        let units = name.get(..count as usize)?;
        let bytes = data.get(..size as usize)?;
        budget = budget.checked_sub(size_of_val(units) + bytes.len())?;
        identity(snapshot, units, kind, bytes)?;
        if rows
            .insert(units.to_vec(), (kind, bytes.to_vec()))
            .is_some()
        {
            return None;
        }
    }
    // Registry enumeration order is unspecified. Frame raw names and data
    // separately, preserving even an unnamed default value with zero bytes.
    hash.update(info.values.to_le_bytes());
    for (name, (kind, bytes)) in rows {
        hash.update((name.len() as u32).to_le_bytes());
        for unit in name {
            hash.update(unit.to_le_bytes());
        }
        hash.update(kind.to_le_bytes());
        hash.update((bytes.len() as u32).to_le_bytes());
        hash.update(bytes);
    }
    Some(())
}

pub(super) fn read(key: &RegKey) -> Option<Snapshot> {
    let before = key.query_info().ok()?;
    let stamp = modified(&before);
    if stamp == 0 || before.sub_keys != 0 || !ordinary(key) {
        return None;
    }
    let descriptor = security(key)?;
    let mut snapshot = Snapshot {
        modified: stamp,
        ..Snapshot::default()
    };
    // Key names and timestamps may change on rename. Neither is content.
    let mut hash = Sha256::new();
    hash.update(b"Plume/HKLM/leaf/v1\0");
    hash.update((descriptor.len() as u32).to_le_bytes());
    for word in &descriptor {
        hash.update(word.to_le_bytes());
    }
    values(key, &before, &mut snapshot, &mut hash)?;
    if !ordinary(key) || security(key)? != descriptor {
        return None;
    }
    let after = key.query_info().ok()?;
    if after.sub_keys != 0
        || modified(&after) != stamp
        || after.values != before.values
        || after.max_value_name_len != before.max_value_name_len
        || after.max_value_len != before.max_value_len
    {
        return None;
    }
    for byte in hash.finalize() {
        write!(&mut snapshot.digest, "{byte:02x}").ok()?;
    }
    Some(snapshot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::Registry::REG_EXPAND_SZ;

    #[test]
    fn only_exact_terminated_data_dir_is_machine_evidence() {
        fn utf16(text: &str) -> Vec<u8> {
            text.encode_utf16().flat_map(u16::to_le_bytes).collect()
        }
        let path = r"C:\ProgramData\Cobalt Atlas";
        let bytes = utf16(&format!("{path}\0"));
        let parse = |name: &str, kind: u32, data: &[u8]| {
            let mut state = Snapshot::default();
            let name: Vec<_> = name.encode_utf16().collect();
            identity(&mut state, &name, kind, data).unwrap();
            state.data_dir
        };
        assert_eq!(parse("DataDir", REG_SZ, &bytes).as_deref(), Some(path));
        assert!(parse("datadir", REG_SZ, &bytes).is_none());
        assert!(parse("DataDir", REG_EXPAND_SZ, &bytes).is_none());
        assert!(parse("DataDir", REG_SZ, &utf16(path)).is_none());
        assert!(parse("DataDir", REG_SZ, &utf16("A\0B\0")).is_none());
        assert!(parse("DataDir", REG_SZ, &[1, 0, 0]).is_none());
        assert!(parse("DataDir", REG_SZ, &[0, 0xd8, 0, 0]).is_none());
    }
}
