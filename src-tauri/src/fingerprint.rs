//! Stable application tree digest. Only relative names, kinds, file lengths and
//! primary data streams enter the hash. Timestamps and volume IDs guard this read only.
use crate::Res;
use sha2::{Digest, Sha256};
use std::{
    fmt::Write,
    fs::{self, File},
    io::Read,
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::Path,
};
use windows_sys::Win32::Storage::FileSystem::*;

const MAX_BYTES: u64 = 512 * 1024 * 1024;
const MAX_ENTRIES: usize = 8192;
const MAX_DEPTH: usize = 64;
const MAX_PATH_BYTES: usize = 4096;
const UNSAFE: &str = "Chemin redirigé, distant, hors ligne ou non pris en charge.";
const CHANGED: &str = "Le programme a changé pendant la vérification.";
const UNREADABLE: &str = "Programme inaccessible ou en cours d’utilisation.";
const FORBIDDEN: u32 = FILE_ATTRIBUTE_REPARSE_POINT
    | FILE_ATTRIBUTE_DEVICE
    | FILE_ATTRIBUTE_OFFLINE
    | FILE_ATTRIBUTE_RECALL_ON_OPEN
    | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;

/// Reject alternate data streams and filesystems that cannot enumerate them.
pub(crate) fn unnamed_only(path: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_HANDLE_EOF, INVALID_HANDLE_VALUE};
    let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut info = WIN32_FIND_STREAM_DATA::default();
    let data: Vec<_> = "::$DATA".encode_utf16().chain([0]).collect();
    // SAFETY: both synchronous calls receive the same live result buffer.
    unsafe {
        let handle = FindFirstStreamW(
            wide.as_ptr(),
            FindStreamInfoStandard,
            std::ptr::from_mut(&mut info).cast(),
            0,
        );
        if handle == INVALID_HANDLE_VALUE {
            return false;
        }
        let ok = info.cStreamName.starts_with(&data)
            && FindNextStreamW(handle, std::ptr::from_mut(&mut info).cast()) == 0
            && GetLastError() == ERROR_HANDLE_EOF;
        FindClose(handle);
        ok
    }
}

fn component(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    if matches!(
        stem.as_str(),
        "CON" | "NUL" | "AUX" | "PRN" | "CONIN$" | "CONOUT$"
    ) || stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|s| {
            matches!(
                s,
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    {
        return false;
    }
    !name.is_empty()
        && !name.ends_with(['.', ' '])
        && !name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|'])
        && !name.chars().any(char::is_control)
}

/// Reject ambiguous Win32 paths before probing an origin from a manifest.
pub(crate) fn valid_path(path: &Path) -> bool {
    crate::native::local(path)
        && path
            .to_str()
            .is_some_and(|s| s[3..].split('\\').all(component))
}

#[derive(PartialEq)]
struct State {
    attrs: u32,
    volume: u32,
    size: u64,
    changed: i64,
    written: i64,
}
impl State {
    fn directory(&self) -> bool {
        self.attrs & FILE_ATTRIBUTE_DIRECTORY != 0
    }
    fn read(file: &File) -> Res<Self> {
        let h = file.as_raw_handle();
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        let mut basic = FILE_BASIC_INFO::default();
        // The borrowed handle and both writable output buffers live through these calls.
        unsafe {
            if GetFileType(h) != FILE_TYPE_DISK
                || GetFileInformationByHandle(h, &mut info) == 0
                || GetFileInformationByHandleEx(
                    h,
                    FileBasicInfo,
                    std::ptr::from_mut(&mut basic).cast(),
                    size_of::<FILE_BASIC_INFO>() as u32,
                ) == 0
            {
                return Err(UNREADABLE.into());
            }
        }
        let attrs = basic.FileAttributes;
        if (info.dwFileAttributes | attrs) & FORBIDDEN != 0
            || (attrs & FILE_ATTRIBUTE_DIRECTORY == 0 && info.nNumberOfLinks != 1)
        {
            return Err(UNSAFE.into());
        }
        Ok(Self {
            attrs,
            volume: info.dwVolumeSerialNumber,
            size: (u64::from(info.nFileSizeHigh) << 32) | u64::from(info.nFileSizeLow),
            changed: basic.ChangeTime,
            written: basic.LastWriteTime,
        })
    }
}

struct Guard {
    file: File,
    before: State,
}
impl Guard {
    fn open(path: &Path) -> Res<Self> {
        let meta = fs::symlink_metadata(path).map_err(|_| UNREADABLE)?;
        if meta.file_attributes() & FORBIDDEN != 0 {
            return Err(UNSAFE.into());
        }
        // No delete sharing. Keep ancestors pinned before descending, and deny write
        // sharing on every file until the final consistency pass.
        let mut options = File::options();
        options.read(true).share_mode(if meta.is_dir() {
            FILE_SHARE_READ | FILE_SHARE_WRITE
        } else {
            FILE_SHARE_READ
        });
        let flags = FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL;
        options.custom_flags(if meta.is_dir() {
            flags | FILE_FLAG_BACKUP_SEMANTICS
        } else {
            flags
        });
        let file = options.open(path).map_err(|_| UNREADABLE)?;
        let before = State::read(&file)?;
        if before.directory() != meta.is_dir()
            || !before.directory()
                && (before.size != meta.len() || before.written as u64 != meta.last_write_time())
        {
            return Err(CHANGED.into());
        }
        Ok(Self { file, before })
    }
    fn verify(&self) -> Res<()> {
        if State::read(&self.file)? != self.before {
            return Err(CHANGED.into());
        }
        Ok(())
    }
}

fn pin_path(root: &Path, directory: bool) -> Res<(Vec<Guard>, Guard)> {
    if !valid_path(root)
        || root.as_os_str().len() > MAX_PATH_BYTES
        || root.components().count() > MAX_DEPTH + 2
    {
        return Err(UNSAFE.into());
    }
    let mut ancestors = Vec::new();
    for path in root
        .ancestors()
        .skip(1)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        let guard = Guard::open(path)?;
        if !guard.before.directory() {
            return Err(UNSAFE.into());
        }
        ancestors.push(guard);
    }
    let base = Guard::open(root)?;
    if base.before.directory() != directory {
        return Err(UNSAFE.into());
    }
    let volume = base.before.volume;
    if ancestors.iter().any(|guard| guard.before.volume != volume) {
        return Err(UNSAFE.into());
    }
    Ok((ancestors, base))
}

/// Keep every directory and the unique, read-only file handle pinned until
/// the verified executable is handed to Windows. Drop them before waiting.
pub(crate) fn with_pinned_file<T>(path: &Path, use_file: impl FnOnce(&File) -> Res<T>) -> Res<T> {
    let (_ancestors, file) = pin_path(path, false)?;
    use_file(&file.file)
}

/// Bound the number of open handles as well as the bytes read. An incomplete
/// traversal never returns a digest. The filesystem is not locked after return.
pub fn program(root: &Path) -> Res<String> {
    checked_tree(root, MAX_BYTES, |_, _| Some(true))
}

/// Check each entry while pinned. Only the pre-uninstall comparison may omit
/// a declared executable. Unknown entries must fail the entire comparison.
pub(crate) fn checked_tree(
    root: &Path,
    budget: u64,
    mut include: impl FnMut(&Path, bool) -> Option<bool>,
) -> Res<String> {
    let (_ancestors, base) = pin_path(root, true)?;
    let volume = base.before.volume;
    let mut entries = vec![(String::new(), base)];
    let mut remaining = budget.min(MAX_BYTES);
    let mut next = 0;
    while next < entries.len() {
        let (relative, guard) = &entries[next];
        next += 1;
        if !guard.before.directory() {
            continue;
        }
        let folder = if relative.is_empty() {
            root.to_path_buf()
        } else {
            root.join(relative)
        };
        guard.verify()?;
        for child in fs::read_dir(&folder).map_err(|_| UNREADABLE)? {
            if crate::cancelled() {
                return Err("Vérification annulée.".into());
            }
            if entries.len() > MAX_ENTRIES {
                return Err("Programme de plus de 8 192 entrées.".into());
            }
            let child = child.map_err(|_| UNREADABLE)?;
            if !component(child.file_name().to_str().ok_or(UNSAFE)?) {
                return Err(UNSAFE.into());
            }
            let path = child.path();
            let rel = path.strip_prefix(root).map_err(|_| UNSAFE)?;
            if rel.components().count() > MAX_DEPTH || path.as_os_str().len() > MAX_PATH_BYTES {
                return Err("Arborescence trop profonde ou chemin trop long.".into());
            }
            let pin = Guard::open(&path)?;
            if pin.before.volume != volume {
                return Err(UNSAFE.into());
            }
            if !include(rel, pin.before.directory()).ok_or(UNSAFE)? {
                if pin.before.directory() {
                    return Err(UNSAFE.into());
                }
                continue;
            }
            if !pin.before.directory() {
                remaining = remaining
                    .checked_sub(pin.before.size)
                    .ok_or("Programme de plus de 512 Mio.")?;
            }
            entries.push((rel.to_str().ok_or(UNSAFE)?.to_owned(), pin));
        }
    }
    entries.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    let mut hash = Sha256::new();
    hash.update(b"Plume/program/v1\0");
    let mut buffer = vec![0u8; 65536];
    for (name, guard) in &entries {
        if crate::cancelled() {
            return Err("Vérification annulée.".into());
        }
        let dir = guard.before.directory();
        hash.update([u8::from(dir)]);
        hash.update((name.len() as u64).to_le_bytes());
        hash.update(name.as_bytes());
        if dir {
            continue;
        }
        let size = guard.before.size;
        hash.update(size.to_le_bytes());
        let mut stream = (&guard.file).take(size + 1);
        let mut total = 0;
        loop {
            if crate::cancelled() {
                return Err("Vérification annulée.".into());
            }
            let n = stream.read(&mut buffer).map_err(|_| UNREADABLE)?;
            if n == 0 {
                break;
            }
            total += n as u64;
            if total > size {
                return Err(CHANGED.into());
            }
            hash.update(&buffer[..n]);
        }
        if total != size {
            return Err(CHANGED.into());
        }
    }
    // Recheck the root last, including its change time for added/removed entries.
    for (_, guard) in entries.iter().rev() {
        guard.verify()?;
    }
    let mut digest = String::with_capacity(64);
    for byte in hash.finalize() {
        write!(&mut digest, "{byte:02x}").expect("write string");
    }
    Ok(digest)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> std::path::PathBuf {
        std::env::current_dir()
            .unwrap()
            .join("target")
            .join("qa")
            .join(crate::stamp())
    }
    #[test]
    fn root_rename_is_stable_but_content_and_relative_names_matter() {
        let tmp = fixture();
        let root = tmp.join("Programme témoin");
        let stored = tmp.join("contenu");
        fs::create_dir_all(root.join("bin")).unwrap();
        fs::write(root.join("bin").join("demo.dat"), b"abcd").unwrap();
        let initial = program(&root).unwrap();
        assert_eq!(initial.len(), 64);
        fs::rename(&root, &stored).unwrap();
        assert_eq!(program(&stored).unwrap(), initial);
        let file = stored.join("bin").join("demo.dat");
        fs::write(&file, b"dcba").unwrap();
        let edited = program(&stored).unwrap();
        assert_ne!(edited, initial);
        fs::rename(file, stored.join("demo.dat")).unwrap();
        let moved = program(&stored).unwrap();
        assert_ne!(moved, edited);
        fs::create_dir(stored.join("empty")).unwrap();
        assert_ne!(program(&stored).unwrap(), moved);
    }
    #[test]
    fn refuses_ambiguous_names_and_device_aliases() {
        for name in [
            ".",
            "..",
            "aux.dat",
            "NUL",
            "COM1",
            "lpt².ini",
            "x:stream",
            "a\\b",
            "x ",
        ] {
            assert!(!component(name));
        }
        assert!(component("Company.dll"));
    }
    #[test]
    fn refuses_traversal_and_open_writer() {
        let tmp = fixture();
        let root = tmp.join("programme");
        fs::create_dir_all(&root).unwrap();
        let writer = File::create_new(root.join("modification.dat")).unwrap();
        assert!(program(&root).is_err());
        drop(writer);
        assert!(program(&root).is_ok());
        assert!(program(&root.join("..").join("programme")).is_err());
        assert!(program(Path::new(r"\\server\share\programme")).is_err());
    }
}
