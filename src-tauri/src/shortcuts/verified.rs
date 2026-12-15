//! A matching LinkInfo entry is only a hint. Offer just the two conventional
//! user shortcuts we verified before the uninstaller ran, for this receipt.
use super::{
    absolute, envpath, number, plain, read_bytes, safe, target, App, Item, ReferenceTarget,
    CATEGORY,
};
use crate::{cleanup, fingerprint, inventory, reviewed, scope, Res};
use sha2::{Digest, Sha256};
use std::{
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};
use windows::{
    core::HSTRING,
    Win32::UI::Shell::{ILCreateFromPathW, ILFree, ILGetSize, SHGetPathFromIDListW},
};

const VERIFIED: &str = "Raccourci vérifié";
const CHANGED: &str = "Une application a changé. Relancez l’analyse.";

pub(crate) struct Proof {
    path: PathBuf,
    exe: PathBuf,
    modified: u64,
    digest: String,
}

fn roots() -> [PathBuf; 2] {
    [
        envpath("USERPROFILE").join("Desktop"),
        envpath("APPDATA").join(r"Microsoft\Windows\Start Menu\Programs"),
    ]
}

fn user_link(path: &Path) -> bool {
    fingerprint::valid_path(path)
        && path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("lnk"))
        && path
            .file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(cleanup::allowed_name)
        && roots()
            .iter()
            .any(|dir| path.parent() == Some(dir.as_path()))
        && path.components().next() == envpath("LOCALAPPDATA").components().next()
}

// Bind the saved bytes to their destination as well. A moved or edited
// manifest must not turn a Start menu restore into a Desktop restore.
fn digest(path: &Path, bytes: &[u8]) -> String {
    let mut sha = Sha256::new();
    sha.update(path.as_os_str().as_encoded_bytes());
    sha.update([0]);
    sha.update(bytes);
    use std::fmt::Write as _;
    let mut hex = String::with_capacity(64);
    for byte in sha.finalize() {
        write!(&mut hex, "{byte:02x}").expect("write string");
    }
    hex
}

// Build a reference ID list from the declared, present local program. Never
// pass untrusted shell-link bytes to Windows, expand variables or call Resolve.
fn canonical_id_list(exe: &Path, stored: &[u8], profile: bool) -> bool {
    let path = if profile {
        let Some(alias) = profile_alias(exe, &envpath("LOCALAPPDATA")) else {
            return false;
        };
        HSTRING::from(alias)
    } else {
        HSTRING::from(exe.as_os_str())
    };
    // SAFETY: the string outlives the call. ILGetSize measures the buffer
    // allocated by the Shell, which we release once after comparing it.
    unsafe {
        let id = ILCreateFromPathW(&path);
        if id.is_null() {
            return false;
        }
        let length = ILGetSize(Some(id)) as usize;
        let expected = std::slice::from_raw_parts(id.cast::<u8>(), length);
        let equal = if profile {
            // Only the newly generated ID list is passed to the Shell. Verify
            // that its physical location is the exact declared executable.
            let mut buffer = [0; 260];
            SHGetPathFromIDListW(id, &mut buffer).as_bool()
                && buffer
                    .iter()
                    .position(|&n| n == 0)
                    .and_then(|n| String::from_utf16(&buffer[..n]).ok())
                    .and_then(|s| absolute(&s))
                    .as_deref()
                    == Some(exe)
                && same_profile_list(expected, stored)
        } else {
            same_id_list(expected, stored)
        };
        ILFree(Some(id));
        equal
    }
}

// A Shell ID list contains per-creation metadata. Compare each component
// against the trusted Shell-generated layout, never offsets from the link.
// For v9 file entries keep both names, type and NTFS file reference intact.
// The timestamps and shell bookkeeping can differ even seconds apart.
fn same_id_list(mut expected: &[u8], mut stored: &[u8]) -> bool {
    if expected.len() != stored.len() {
        return false;
    }
    while expected.len() > 2 {
        let n = u16::from_le_bytes([expected[0], expected[1]]) as usize;
        if n < 3 || n > expected.len() {
            return false;
        }
        let (a, b) = (&expected[..n], &stored[..n]);
        if a != b {
            let ext = u16::from_le_bytes([a[n - 2], a[n - 1]]) as usize;
            if !matches!(a[2], 0x31 | 0x32)
                || ext < 16
                || ext + 50 > n
                || a[ext + 2..ext + 8] != [9, 0, 4, 0, 0xef, 0xbe]
                || a[ext + 16..ext + 18] != [46, 0]
                || a[ext + 20..ext + 28] == [0; 8]
                || a[..8] != b[..8]
                || a[12..ext + 8] != b[12..ext + 8]
                || a[ext + 16..ext + 38] != b[ext + 16..ext + 38]
                || a[ext + 46..] != b[ext + 46..]
            {
                return false;
            }
        }
        expected = &expected[n..];
        stored = &stored[n..];
    }
    expected == [0, 0] && stored == expected
}

// MS-SHLLINK §2.5.9 and §2.5.6. Windows can serialize the user's files
// namespace using a pair of blocks. Accept only the observed CSIDL sentinel
// and FOLDERID_UsersFiles. Both must identify the first child of the same
// 58-byte Shell item. A different offset could change the destination.
const USER_FILES_BLOCKS: [u8; 44] = [
    16, 0, 0, 0, 5, 0, 0, 0xa0, 0xff, 0xff, 0xff, 0xff, 58, 0, 0, 0, 28, 0, 0, 0, 11, 0, 0, 0xa0,
    0x7c, 0x0f, 0xce, 0xf3, 0x01, 0x49, 0xcc, 0x4a, 0x86, 0x48, 0xd5, 0xd4, 0x4b, 0x04, 0xef, 0x8f,
    58, 0, 0, 0,
];

fn extra_blocks(bytes: &[u8], mut cursor: usize) -> Option<bool> {
    let profile = bytes.get(cursor..)?.starts_with(&USER_FILES_BLOCKS);
    if profile {
        cursor += USER_FILES_BLOCKS.len();
    }
    loop {
        let size = number(bytes, cursor)?;
        if size == 0 {
            return (cursor + 4 == bytes.len()).then_some(profile);
        }
        if size < 8 || !matches!(number(bytes, cursor + 4)?, 0xa0000003 | 0xa0000009) {
            return None;
        }
        cursor += size;
    }
}

// Recreate the UsersFiles namespace path from the registered program,
// never from a path, an ID or a GUID supplied by the shortcut.
fn profile_alias(exe: &Path, local: &Path) -> Option<String> {
    let dir = exe.parent()?;
    let programs = absolute(local.to_str()?)?.join("programs");
    let product = dir.file_name()?.to_str()?;
    let file = exe.file_name()?.to_str()?;
    (dir.parent()? == programs && cleanup::allowed_name(product)).then(|| {
        format!(
            r"::{{59031A47-3F72-44A7-89C5-5595FE6B30EE}}\AppData\Local\Programs\{product}\{file}"
        )
    })
}

fn same_profile_list(expected: &[u8], stored: &[u8]) -> bool {
    // The UsersFiles root (BEEF0026, v1) includes volatile access and
    // modification times. Preserve its identity, creation time and layout.
    expected.len() == stored.len()
        && expected.len() > 60
        && expected.starts_with(&[58, 0, 0x1f, 0x44])
        && expected[20..32] == [38, 0, 1, 0, 0x26, 0, 0xef, 0xbe, 16, 0, 0, 0]
        && expected[56..58] == [20, 0]
        && expected[..40] == stored[..40]
        && expected[56..58] == stored[56..58]
        && same_id_list(&expected[58..], &stored[58..])
}

// Strict subset of simple Unicode links. Check the ID list, local LinkInfo
// and any relative path independently. Never accept arguments or a fallback
// executable, including Darwin, environment and alternate ID-list blocks.
fn simple(bytes: &[u8], path: &Path, exe: &Path) -> Option<()> {
    let flags = number(bytes, 20)?;
    if flags & !0x9f != 0 || flags & 0x83 != 0x83 || target(bytes)? != exe {
        return None;
    }
    let word = |at| Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?) as usize);
    let at = 78 + word(76)?;
    let stored = bytes.get(78..at)?;
    // Require one unambiguous ANSI path. The more permissive display parser
    // can still report paths with two different encodings as non-actionable.
    if number(bytes, at + 4)? != 28 {
        return None;
    }
    let mut cursor = at + number(bytes, at)?;
    for flag in [4, 8, 16] {
        if flags & flag == 0 {
            continue;
        }
        let size = word(cursor)? * 2;
        cursor += 2;
        let units: Vec<_> = bytes
            .get(cursor..cursor + size)?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        cursor += size;
        let value = String::from_utf16(&units).ok()?;
        if value.contains('\0') {
            return None;
        }
        if flag == 8 {
            let mut relative = path.parent()?.to_owned();
            for component in value.split('\\') {
                match component {
                    ".." if relative.pop() => (),
                    "." => (),
                    "" | ".." => return None,
                    name if !name.contains([':', '/', '%']) => relative.push(name),
                    _ => return None,
                }
            }
            if absolute(relative.to_str()?)? != exe {
                return None;
            }
        }
        if flag == 16 && absolute(value.trim_end_matches('\\'))? != exe.parent()? {
            return None;
        }
    }
    let profile = extra_blocks(bytes, cursor)?;
    ((!profile || flags == 0x9b) && canonical_id_list(exe, stored, profile)).then_some(())
}

pub(crate) fn exclusive(app: &App, exe: &Path, apps: &[App]) -> bool {
    exe.parent()
        .is_some_and(|dir| exclusive_directory(app, dir, apps))
}

pub(crate) fn exclusive_directory(app: &App, dir: &Path, apps: &[App]) -> bool {
    !apps.iter().filter(|other| other.id != app.id).any(|other| {
        scope::edition_conflict(&other.name, |name| {
            cleanup::same_windows_name(name, &app.name) != Some(false)
        }) || absolute(other.location.trim_end_matches('\\'))
            .is_some_and(|path| dir.starts_with(&path) || path.starts_with(dir))
            || ReferenceTarget::icon_executable(&other.icon)
                .is_some_and(|icon| icon.starts_with(dir))
            || other
                .plan()
                .ok()
                .and_then(|(file, _)| absolute(&file))
                .is_some_and(|file| file.starts_with(dir))
    })
}

pub(crate) fn capture(app: &App) -> Vec<Proof> {
    if app.kind != "EXE"
        || app.inferred_metadata
        || app.protected
        || app.missing
        || !app.shared.is_empty()
        || app.name.trim() != app.name
        || !cleanup::allowed_name(&app.name)
    {
        return vec![];
    }
    let (Some(exe), Some(identity)) = (
        ReferenceTarget::icon_executable(&app.icon),
        ReferenceTarget::for_shortcut(app),
    ) else {
        return vec![];
    };
    if !identity.matches(&exe)
        || exe.parent() != absolute(app.location.trim_end_matches('\\')).as_deref()
        || !fingerprint::valid_path(&exe)
        || !plain(&exe)
        || !exe.is_file()
        || app
            .plan()
            .ok()
            .and_then(|(file, _)| absolute(&file))
            .is_none_or(|file| file == exe)
    {
        return vec![];
    }
    let links: Vec<_> = roots()
        .into_iter()
        .filter_map(|dir| {
            let path = dir.join(format!("{}.lnk", app.name));
            if !user_link(&path) {
                return None;
            }
            let bytes = read_bytes(&path)?;
            simple(&bytes, &path, &exe)?;
            let modified = fs::symlink_metadata(&path).ok()?.last_write_time();
            Some(Proof {
                digest: digest(&path, &bytes),
                path,
                modified,
                exe: exe.clone(),
            })
        })
        .collect();
    if !links.is_empty() && !exclusive(app, &exe, &inventory::desktop()) {
        return vec![];
    }
    links
}

pub(crate) fn absent(exe: &Path) -> bool {
    for parent in exe.ancestors().collect::<Vec<_>>().into_iter().rev() {
        match fs::symlink_metadata(parent) {
            Ok(meta) if safe(&meta) && meta.is_dir() => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return true,
            _ => return false,
        }
    }
    false
}

impl Proof {
    fn valid(&self, app: &App, current: &[App], item: &Item) -> bool {
        Path::new(&item.path) == self.path
            && item.modified == self.modified
            && item.digest == self.digest
            && absent(&self.exe)
            && exclusive(app, &self.exe, current)
            && validate(item, &self.path)
    }
}

pub(crate) fn offer(rows: &mut Vec<Item>, links: &[Proof], app: &App, current: &[App]) {
    for link in links {
        if !plain(&link.path) || !link.path.is_file() {
            continue;
        }
        let Some(mut item) = cleanup::inspect(link.path.clone(), CATEGORY, VERIFIED, true) else {
            continue;
        };
        item.digest.clone_from(&link.digest);
        if !link.valid(app, current, &item) {
            continue;
        }
        if let Some(old) = rows
            .iter_mut()
            .find(|row| row.path.eq_ignore_ascii_case(&item.path))
        {
            if old.category == CATEGORY && !old.partial {
                *old = item;
            }
        } else {
            rows.push(item);
        }
    }
}

pub(crate) fn recheck(chosen: &[&Item], links: &[Proof], app: &App, current: &[App]) -> Res<()> {
    if !reviewed::unique(app, current)
        || chosen
            .iter()
            .filter(|it| it.category == CATEGORY)
            .any(|it| !links.iter().any(|proof| proof.valid(app, current, it)))
    {
        return Err(CHANGED.into());
    }
    Ok(())
}

pub(crate) fn validate(item: &Item, content: &Path) -> bool {
    read_bytes(content).is_some_and(|bytes| verified_bytes(item, &bytes))
}

fn verified_bytes(item: &Item, bytes: &[u8]) -> bool {
    let origin = Path::new(&item.path);
    user_link(origin)
        && item.category == CATEGORY
        && item.note == VERIFIED
        && item.movable
        && !item.partial
        && !item.system_bin
        && !item.reviewed
        && bytes.len() as u64 == item.bytes
        && digest(origin, bytes) == item.digest
        && target(bytes).is_some()
}

// The scan and the dialog never hold files open. At the final move, lock the
// source against writes and replacements, then rename that very same handle.
// No overwrite, copy/delete fallback, or change of volume in either direction.
pub(crate) fn move_verified(item: &Item, src: &Path, dest: &Path) -> Res<()> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::*;

    if src.components().next() != dest.components().next()
        || !plain(src)
        || !fingerprint::valid_path(dest)
        || !dest.parent().is_some_and(plain)
    {
        return Err(CHANGED.into());
    }
    let file = fs::File::options()
        .access_mode(FILE_GENERIC_READ | DELETE)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_NO_RECALL | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(src)
        .map_err(|e| e.to_string())?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the live file and stack buffer belong to this function.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0
        || info.nNumberOfLinks != 1
        || file
            .metadata()
            .map_err(|e| e.to_string())?
            .last_write_time()
            != item.modified
        || !super::read_handle(&file).is_some_and(|bytes| verified_bytes(item, &bytes))
    {
        return Err("Le contenu a changé. Relancez l’analyse.".into());
    }
    rename_handle(&file, dest)
}

pub(crate) fn rename_handle(file: &fs::File, dest: &Path) -> Res<()> {
    use std::{
        mem::offset_of,
        os::windows::{ffi::OsStrExt, io::AsRawHandle},
    };
    use windows_sys::Win32::Storage::FileSystem::*;
    let name: Vec<u16> = dest.as_os_str().encode_wide().collect();
    if name.is_empty() || name.len() > 32767 {
        return Err(CHANGED.into());
    }
    let bytes = name.len() * size_of::<u16>();
    let len = size_of::<FILE_RENAME_INFO>() + bytes;
    // The zeroed, pointer-aligned buffer leaves RootDirectory null and
    // ReplaceIfExists false. FileNameLength excludes the trailing zero.
    let mut storage = vec![0usize; len.div_ceil(size_of::<usize>())];
    let base = storage.as_mut_ptr().cast::<u8>();
    // SAFETY: len includes the entire header and the variable-length UTF-16
    // name. Both buffers are live and disjoint for this synchronous call.
    let ok = unsafe {
        (*base.cast::<FILE_RENAME_INFO>()).FileNameLength = bytes as u32;
        std::ptr::copy_nonoverlapping(
            name.as_ptr(),
            base.add(offset_of!(FILE_RENAME_INFO, FileName)).cast(),
            name.len(),
        );
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileRenameInfo,
            base.cast(),
            len as u32,
        )
    };
    if ok == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alias_uses_only_the_registered_program_below_local_programs() {
        let local = Path::new(r"C:\Users\Tester\AppData\Local");
        let alias = |path: &str| profile_alias(&absolute(path).unwrap(), local);
        assert_eq!(
            alias(r"C:\Users\Tester\AppData\Local\Programs\Sample Test\Demo.exe").as_deref(),
            Some(
                r"::{59031A47-3F72-44A7-89C5-5595FE6B30EE}\AppData\Local\Programs\sample test\demo.exe"
            )
        );
        for path in [
            r"C:\Users\Other\AppData\Local\Programs\Sample Test\Demo.exe",
            r"C:\Users\Tester\AppData\Local\Programs\Demo.exe",
            r"C:\Users\Tester\AppData\Local\Programs\Sample Test\Child\Demo.exe",
            r"C:\Users\Tester\AppData\Local\Programs\Common\Demo.exe",
            r"C:\Users\Tester\AppData\Roaming\Programs\Sample Test\Demo.exe",
        ] {
            assert!(alias(path).is_none());
        }
    }

    #[test]
    fn profile_link_rejects_another_namespace_or_target() {
        let mut reference = vec![0; 58];
        reference[..4].copy_from_slice(&[58, 0, 0x1f, 0x44]);
        reference[20..32].copy_from_slice(&[38, 0, 1, 0, 0x26, 0, 0xef, 0xbe, 16, 0, 0, 0]);
        reference[56] = 20;
        reference.extend([7, 0, 0x32, b'D', b'e', b'm', b'o', 0, 0]);
        let mut other = reference.clone();
        other[40..56].fill(42);
        assert!(same_profile_list(&reference, &other));
        for i in 0..reference.len() {
            assert!(!same_profile_list(&reference, &other[..i]));
            if !(40..56).contains(&i) {
                let mut changed = other.clone();
                changed[i] ^= 1;
                assert!(!same_profile_list(&reference, &changed));
            }
        }
    }

    #[test]
    fn profile_link_requires_both_exact_blocks_and_a_terminal() {
        let mut blocks = USER_FILES_BLOCKS.to_vec();
        blocks.extend([0; 4]);
        assert_eq!(extra_blocks(&blocks, 0), Some(true));
        assert_eq!(extra_blocks(&blocks, 44), Some(false));
        for i in 0..blocks.len() {
            assert_eq!(extra_blocks(&blocks[..i], 0), None);
            let mut changed = blocks.clone();
            changed[i] ^= 1;
            assert_ne!(extra_blocks(&changed, 0), Some(true));
        }
        assert_eq!(extra_blocks(&blocks, 16), None);
        let mut twice = USER_FILES_BLOCKS.to_vec();
        twice.extend(blocks);
        assert_eq!(extra_blocks(&twice, 0), None);
    }

    #[test]
    fn file_item_cannot_change_identity_type_or_either_name() {
        let mut item = [0u8; 82];
        item[0] = 80;
        item[2] = 0x32;
        item[14..19].copy_from_slice(b"A.exe");
        let ext = 20;
        item[78] = ext as u8;
        item[ext + 2..ext + 8].copy_from_slice(&[9, 0, 4, 0, 0xef, 0xbe]);
        item[ext + 16] = 46;
        item[ext + 20] = 1;
        item[ext + 46] = b'A';
        let mut other = item;
        other[8] = 1; // different timestamp
        assert!(same_id_list(&item, &other));
        for i in [0, 2, 14, ext + 20, ext + 46, 78, 80] {
            let mut changed = other;
            changed[i] ^= 1;
            assert!(!same_id_list(&item, &changed));
        }
    }
}
