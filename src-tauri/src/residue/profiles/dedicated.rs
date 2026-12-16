//! Strict, flat profiles. In particular, hashing only the contents of an
//! empty directory would let a replacement pass as the original.
mod greenshot;

use super::{empty_install, envpath, fingerprint, hex, Product};
use crate::{inventory, registry};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::Read,
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::Path,
};
use windows_sys::Win32::Storage::FileSystem::{
    GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY,
    FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_SYSTEM,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_NO_RECALL, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_READ_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
};
use winreg::{
    enums::{HKEY_CURRENT_USER, REG_SZ},
    RegKey,
};

const MAX_BYTES: u64 = 256 * 1024;

pub(super) fn hash(product: Product, path: &Path, before: Option<&str>) -> Option<String> {
    if product == Product::Heidi && before.is_some() {
        // Even an empty directory needs independent evidence of a user profile.
        let settings = user_key("HeidiSQL")?;
        if settings.query_info().ok()?.sub_keys != 0
            || settings.get_value::<u32, _>("MainWinWidth").ok()? == 0
            || settings.get_value::<u32, _>("MainWinHeight").ok()? == 0
        {
            return None;
        }
        for field in [
            "ColWidths_MainForm.ListDatabases",
            "ColWidths_MainForm.ListTables",
        ] {
            let widths = text(&settings, field)?;
            if !widths.contains(',') || !widths.split(',').all(|v| v.parse::<u16>().is_ok()) {
                return None;
            }
        }
    }
    let root = File::options()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_NO_RECALL | FILE_FLAG_OPEN_REPARSE_POINT,
        )
        .open(path)
        .ok()?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the live directory handle denies deletion throughout the walk.
    // The writable result buffer outlives the synchronous call.
    if unsafe { GetFileInformationByHandle(root.as_raw_handle(), &mut info) } == 0
        || info.dwFileAttributes
            & (FILE_ATTRIBUTE_DIRECTORY
                | FILE_ATTRIBUTE_REPARSE_POINT
                | FILE_ATTRIBUTE_SYSTEM
                | FILE_ATTRIBUTE_HIDDEN)
            != FILE_ATTRIBUTE_DIRECTORY
        || (info.nFileIndexHigh == 0 && info.nFileIndexLow == 0)
        || !empty_install::no_streams(path)
    {
        return None;
    }

    let mut required = product.required().to_vec();
    let tree = fingerprint::checked_tree(path, MAX_BYTES, |relative, directory| {
        let name = relative.to_str()?;
        if directory {
            return None;
        }
        let index = required.iter().position(|f| *f == name)?;
        required.swap_remove(index);
        let file = path.join(relative);
        if !fingerprint::unnamed_only(&file) {
            return None;
        }
        let mut bytes = vec![];
        let handle = File::open(file).ok()?;
        let metadata = handle.metadata().ok()?;
        if metadata.file_attributes() & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) != 0
            || metadata.len() > MAX_BYTES
        {
            return None;
        }
        handle.take(MAX_BYTES + 1).read_to_end(&mut bytes).ok()?;
        if bytes.len() as u64 != metadata.len() {
            return None;
        }
        match product {
            Product::Mpc => playlist(&bytes, metadata.last_write_time(), path == product.path())?,
            Product::Greenshot | Product::GreenshotLocal => {
                greenshot::recognize(name, &bytes, before)?
            }
            _ => return None,
        }
        Some(true)
    })
    .ok()?;
    if !required.is_empty() || !empty_install::no_streams(path) {
        return None;
    }
    let mut digest = Sha256::new();
    digest.update(b"Plume/dedicated-profile/v1\0");
    for word in [
        info.dwVolumeSerialNumber,
        info.nFileIndexHigh,
        info.nFileIndexLow,
        info.ftCreationTime.dwHighDateTime,
        info.ftCreationTime.dwLowDateTime,
    ] {
        digest.update(word.to_le_bytes());
    }
    digest.update(tree);
    Some(hex(&digest.finalize()))
}

fn user_key(name: &str) -> Option<RegKey> {
    let software = registry::open_plain(&RegKey::predef(HKEY_CURRENT_USER), "Software", 0)?;
    registry::open_plain(&software, name, 0)
}

fn text(key: &RegKey, name: &str) -> Option<String> {
    let raw = key.get_raw_value(name).ok()?;
    if raw.vtype != REG_SZ || raw.bytes.len() > 1024 || !raw.bytes.len().is_multiple_of(2) {
        return None;
    }
    let wide: Vec<_> = raw
        .bytes
        .as_chunks::<2>()
        .0
        .iter()
        .copied()
        .map(u16::from_le_bytes)
        .collect();
    let value = String::from_utf16(wide.strip_suffix(&[0])?).ok()?;
    (!value.chars().any(char::is_control)).then_some(value)
}

// Accept only the player's empty default or its single unannotated playback
// entry. Never open, resolve or even stat the referenced media path.
fn playlist(bytes: &[u8], written: u64, source: bool) -> Option<()> {
    let list = std::str::from_utf8(bytes)
        .ok()?
        .strip_prefix("\u{feff}MPCPLAYLIST\r\n")?;
    let media = if list.is_empty() {
        None
    } else {
        let (file, duration) = list
            .strip_prefix("1,type,0\r\n1,filename,")?
            .strip_suffix("\r\n")?
            .split_once("\r\n1,duration,")?;
        // A root-level media file only. MPC-HC may preserve a doubled
        // delimiter after the drive. The original spelling must match HKCU.
        let (drive, leaf) = file.split_once(":\\")?;
        let leaf = leaf.strip_prefix('\\').unwrap_or(leaf);
        let (stem, ext) = leaf.rsplit_once('.')?;
        if drive.len() != 1
            || !drive.as_bytes()[0].is_ascii_alphabetic()
            || stem.is_empty()
            || stem.len() > 100
            || !stem
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
            || !matches!(
                ext.to_ascii_lowercase().as_str(),
                "wav" | "mp3" | "flac" | "mp4" | "mkv" | "avi"
            )
            || duration.parse::<u32>().ok()? == 0
            || !duration.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        Some(file)
    };
    // A restore uses the digest of the saved bytes, independent of the
    // current playback history. At the live path recheck on every read.
    if !source {
        return Some(());
    }
    let player = registry::open_plain(&user_key("MPC-HC")?, "MPC-HC", 0)?;
    if inventory::reference_path(&text(&player, "ExePath")?)?
        != inventory::reference_path(
            envpath("ProgramFiles")
                .join(r"MPC-HC\mpc-hc64.exe")
                .to_str()?,
        )?
    {
        return None;
    }
    let Some(media) = media else { return Some(()) };
    let history = registry::open_plain(&player, "MediaHistory", 0)?;
    let info = history.query_info().ok()?;
    if info.sub_keys != 1 || info.values != 1 {
        return None;
    }
    let added = u64::from(history.get_value::<u32, _>("LastAdded").ok()?);
    let seconds = written.checked_sub(116_444_736_000_000_000)? / 10_000_000;
    if seconds.checked_sub(added)? > 5 {
        return None;
    }
    let slot = history.enum_keys().next()?.ok()?;
    if !registry::allowed_part(&slot) {
        return None;
    }
    let entry = registry::open_plain(&history, &slot, 0)?;
    let info = entry.query_info().ok()?;
    (info.sub_keys == 0
        && info.values == 4
        && text(&entry, "Filename")? == media
        && !text(&entry, "LastOpened")?.is_empty()
        && entry.get_value::<u32, _>("AudioTrackIndex").ok()? == 0
        && entry.get_value::<u32, _>("FilePosition").ok()? == 0)
        .then_some(())
}
