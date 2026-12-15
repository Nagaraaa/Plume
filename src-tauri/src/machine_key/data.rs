//! Only machine data explicitly declared by a verified machine installation.
//! The elevated worker derives both names locally. No path crosses UAC.
use super::{App, Item, Leaf, Res};
use crate::{cleanup, empty_install, fingerprint, reviewed, scope, shortcuts};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::Read,
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    path::{Path, PathBuf},
};
use windows_sys::Win32::{Security::*, Storage::FileSystem::*, UI::Shell::CSIDL_COMMON_APPDATA};

const TAG: &str = "machine-data-v1:";
const NOTE: &str = "Dossier de l’application · autorisation Windows";
pub(super) const CHANGED: &str = "Dossier modifié ou indisponible.";
pub(super) const DENIED: &str = "Windows a refusé la modification. Le dossier reste en place.";
const RESTORE_KEY: &str = "Restaurez d’abord la clé de l’application.";
const LIMIT: u64 = 16 * 1024 * 1024;

pub(crate) struct Proof {
    dir: PathBuf,
    hash: String,
}

pub(crate) fn matches(item: &Item) -> bool {
    item.category == "Dossier" && item.digest.starts_with(TAG)
}

fn expected(leaf: &Leaf) -> Option<PathBuf> {
    let base = reviewed::known_folder(CSIDL_COMMON_APPDATA)?;
    let dir = base.join(leaf.product);
    // Deliberately exclude relocated, nested, reserved and publisher-wide folders.
    (base.parent()?.parent().is_none()
        && base.file_name()? == "ProgramData"
        && base.components().next() == empty_install::program_files(false)?.components().next()
        && empty_install::distinctive(leaf.product, leaf.vendor)
        && !leaf
            .product
            .to_ascii_lowercase()
            .starts_with("plume-saved-")
        && scope::retained_folder(&dir).is_none()
        && fingerprint::valid_path(&dir)
        && dir.as_os_str().len() < 200
        && cleanup::plain(&base))
    .then_some(dir)
}

fn saved(dir: &Path, id: &str) -> Option<PathBuf> {
    let name = format!("{}-Data", super::saved_name(id)?);
    Some(dir.with_file_name(name))
}

fn cache(name: &str) -> bool {
    matches!(name, "index.dat" | "cache.dat" | "cache.bin")
}

// No extra files (even hidden ones), directories, or alternate streams.
fn only_file(dir: &Path) -> Option<PathBuf> {
    let mut list = fs::read_dir(dir).ok()?;
    let entry = list.next()?.ok()?;
    (cache(entry.file_name().to_str()?) && list.next().is_none()).then(|| entry.path())
}

fn pin(path: &Path, folder: bool, write: bool) -> Option<File> {
    if !cleanup::plain(path) {
        return None;
    }
    File::options()
        .access_mode(FILE_GENERIC_READ | if write { DELETE } else { 0 })
        .share_mode(FILE_SHARE_READ | if folder { FILE_SHARE_WRITE } else { 0 })
        .custom_flags(
            FILE_FLAG_OPEN_NO_RECALL
                | FILE_FLAG_OPEN_REPARSE_POINT
                | if folder {
                    FILE_FLAG_BACKUP_SEMANTICS
                } else {
                    0
                },
        )
        .open(path)
        .ok()
}

// Bind content to the same objects, owner, group and ACL across the rename.
// Do not elevate a request to move files owned by an arbitrary user.
fn identify(file: &File, folder: bool, hash: &mut Sha256) -> Option<()> {
    let raw = file.as_raw_handle();
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    let mut sd = vec![0u32; 32768];
    let mut used = 0;
    let descriptor = sd.as_mut_ptr().cast();
    let mut owner = std::ptr::null_mut();
    let mut defaulted = 0;
    // SAFETY: descriptor is DWORD aligned, owner is borrowed from it only here.
    unsafe {
        if GetFileInformationByHandle(raw, &mut info) == 0
            || GetKernelObjectSecurity(
                raw,
                OWNER_SECURITY_INFORMATION | GROUP_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                descriptor,
                (sd.len() * 4) as u32,
                &mut used,
            ) == 0
            || IsValidSecurityDescriptor(descriptor) == 0
            || GetSecurityDescriptorOwner(descriptor, &mut owner, &mut defaulted) == 0
            || owner.is_null()
            || (IsWellKnownSid(owner, WinBuiltinAdministratorsSid) == 0
                && IsWellKnownSid(owner, WinLocalSystemSid) == 0)
        {
            return None;
        }
    }
    let flags = info.dwFileAttributes;
    if flags
        & (FILE_ATTRIBUTE_DEVICE
            | FILE_ATTRIBUTE_REPARSE_POINT
            | FILE_ATTRIBUTE_HIDDEN
            | FILE_ATTRIBUTE_SYSTEM
            | FILE_ATTRIBUTE_ENCRYPTED
            | FILE_ATTRIBUTE_OFFLINE
            | FILE_ATTRIBUTE_RECALL_ON_OPEN
            | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS)
        != 0
        || (flags & FILE_ATTRIBUTE_DIRECTORY != 0) != folder
        || (!folder && info.nNumberOfLinks != 1)
    {
        return None;
    }
    for word in [
        flags,
        info.dwVolumeSerialNumber,
        info.nFileIndexHigh,
        info.nFileIndexLow,
        info.ftCreationTime.dwHighDateTime,
        info.ftCreationTime.dwLowDateTime,
        info.ftLastWriteTime.dwHighDateTime,
        info.ftLastWriteTime.dwLowDateTime,
        used,
    ] {
        hash.update(word.to_le_bytes());
    }
    for word in sd.get(..(used as usize).div_ceil(4))? {
        hash.update(word.to_le_bytes());
    }
    Some(())
}

struct Inspected {
    _base: File,
    dir: File,
    digest: String,
}

fn inspect(dir: &Path, write: bool) -> Option<Inspected> {
    let base = pin(dir.parent()?, true, false)?;
    let handle = pin(dir, true, write)?;
    let digest = inspect_handle(dir, &handle)?;
    Some(Inspected {
        _base: base,
        dir: handle,
        digest,
    })
}

fn inspect_handle(dir: &Path, handle: &File) -> Option<String> {
    let mut hash = Sha256::new();
    hash.update(b"Plume/machine-data/v1\0");
    identify(handle, true, &mut hash)?;
    if !empty_install::no_streams(dir) {
        return None;
    }
    let path = only_file(dir)?;
    let file = pin(&path, false, false)?;
    identify(&file, false, &mut hash)?;
    let len = file.metadata().ok()?.len();
    if !(1..=LIMIT).contains(&len) || !fingerprint::unnamed_only(&path) {
        return None;
    }
    hash.update(path.file_name()?.to_str()?.as_bytes());
    hash.update(len.to_le_bytes());
    let mut reader = (&file).take(len + 1);
    let mut buffer = [0u8; 65536];
    loop {
        let n = reader.read(&mut buffer).ok()?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    if reader.limit() != 1 || only_file(dir)? != path {
        return None;
    }
    identify(&file, false, &mut hash)?;
    identify(handle, true, &mut hash)?;
    use std::fmt::Write;
    let mut digest = String::with_capacity(64);
    for byte in hash.finalize() {
        write!(digest, "{byte:02x}").ok()?;
    }
    Some(digest)
}

pub(crate) fn capture(key: &super::Proof, app: &App) -> Option<Proof> {
    let dir = expected(&Leaf::new(&app.publisher, &app.name)?)?;
    if super::data_dir(key, app, true)?.as_os_str() != dir.as_os_str() {
        return None;
    }
    let hash = inspect(&dir, false)?.digest;
    Some(Proof { dir, hash })
}

fn digest(key: &super::Proof, proof: &Proof, app: &App) -> String {
    format!("{TAG}{}:{}:{}", proof.hash, key.digest, app.publisher)
}

pub(crate) fn offer(rows: &mut [Item], app: &App, snapshot: &crate::trace::Snapshot) -> Option<()> {
    let proof = snapshot.machine_data.as_ref()?;
    let key = snapshot.machine.as_ref()?;
    let reg = rows
        .iter()
        .find(|it| it.path == key.path && it.movable && super::is_machine(it))?;
    if super::checked_data(reg)?.as_os_str() != proof.dir.as_os_str()
        || inspect(&proof.dir, false)?.digest != proof.hash
    {
        return None;
    }
    let row = rows.iter_mut().find(|it| {
        it.path == proof.dir.to_str().unwrap_or_default()
            && it.category == "Dossier"
            && !it.movable
            && !it.reviewed
            && !it.system_bin
            && !it.partial
    })?;
    row.digest = digest(key, proof, app);
    row.note = NOTE.into();
    row.modified = key.modified;
    row.movable = true;
    Some(())
}

pub(crate) fn recheck(item: &Item, app: &App, snapshot: &crate::trace::Snapshot) -> Res<()> {
    let proof = snapshot.machine_data.as_ref().ok_or(CHANGED)?;
    let key = snapshot.machine.as_ref().ok_or(CHANGED)?;
    if item.digest != digest(key, proof, app)
        || item.modified != key.modified
        || Path::new(&item.path).as_os_str() != proof.dir.as_os_str()
        || super::data_dir(key, app, false).ok_or(CHANGED)?.as_os_str() != proof.dir.as_os_str()
        || inspect(&proof.dir, false).ok_or(CHANGED)?.digest != proof.hash
    {
        return Err(CHANGED.into());
    }
    Ok(())
}

fn fields(item: &Item) -> Option<(Leaf<'_>, &str, &str, PathBuf)> {
    let mut parts = item.digest.strip_prefix(TAG)?.split(':');
    let hash = parts.next()?;
    let key = parts.next()?;
    let leaf = Leaf::new(parts.next()?, &item.name)?;
    if parts.next().is_some()
        || !matches(item)
        || !item.movable
        || item.partial
        || item.reviewed
        || item.system_bin
        || item.note != NOTE
        || item.modified == 0
        || ![hash, key].iter().all(|s| valid_hash(s))
    {
        return None;
    }
    let dir = expected(&leaf)?;
    if dir.to_str()? != item.path {
        return None;
    }
    Some((leaf, hash, key, dir))
}

pub(super) fn valid_hash(hash: &str) -> bool {
    hash.len() == 64
        && hash
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

pub(crate) fn retained(item: &Item) -> bool {
    fields(item)
        .and_then(|(_, _, _, dir)| saved(&dir, &item.id))
        .is_some_and(|p| cleanup::plain(&p) && p.is_dir())
}

fn missing(p: &Path) -> bool {
    matches!(fs::symlink_metadata(p),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
}

// Keep the directory's identity, not its contents, across the prompt.
// Share deletion so the worker can rename it. The live handle prevents ID reuse.
pub(crate) struct Origin(File);

fn object_id(file: &File) -> Option<(u32, u32, u32)> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the borrowed handle and the stack result outlive the call.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0
        || info.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)
            != FILE_ATTRIBUTE_DIRECTORY
        || (info.nFileIndexHigh == 0 && info.nFileIndexLow == 0)
    {
        return None;
    }
    Some((
        info.dwVolumeSerialNumber,
        info.nFileIndexHigh,
        info.nFileIndexLow,
    ))
}

impl Origin {
    pub(crate) fn open(item: &Item) -> Option<Self> {
        let (_, _, _, dir) = fields(item)?;
        if !cleanup::plain(&dir) || !missing(&saved(&dir, &item.id)?) {
            return None;
        }
        let file = File::options()
            .access_mode(FILE_READ_ATTRIBUTES)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .custom_flags(
                FILE_FLAG_OPEN_NO_RECALL
                    | FILE_FLAG_OPEN_REPARSE_POINT
                    | FILE_FLAG_BACKUP_SEMANTICS,
            )
            .open(&dir)
            .ok()?;
        object_id(&file)?;
        Some(Self(file))
    }

    pub(crate) fn still_at_source(&self, item: &Item) -> bool {
        let Some(current) = Self::open(item) else {
            return false;
        };
        matches!((object_id(&self.0),object_id(&current.0)),(Some(a),Some(b)) if a==b)
    }
}

fn paths(key: &Item, restore: bool) -> Res<(PathBuf, PathBuf, PathBuf)> {
    let dir = expected(&Leaf::from_item(key).ok_or(CHANGED)?).ok_or(CHANGED)?;
    if super::checked_data(key).ok_or(CHANGED)?.as_os_str() != dir.as_os_str() {
        return Err(CHANGED.into());
    }
    let backup = saved(&dir, &key.id).ok_or(CHANGED)?;
    let (from, to) = if restore {
        (backup, dir.clone())
    } else {
        (dir.clone(), backup)
    };
    if !missing(&to) {
        return Err(super::OCCUPIED.into());
    }
    Ok((dir, from, to))
}

pub(super) fn prompt_path(key: &Item, hash: &str, restore: bool) -> Res<String> {
    let (dir, from, _) = paths(key, restore)?;
    if inspect(&from, false).ok_or(CHANGED)?.digest != hash {
        return Err(CHANGED.into());
    }
    Ok(dir.to_str().ok_or(CHANGED)?.to_owned())
}

pub(super) fn rename(key: &Item, hash: &str, restore: bool) -> Res<()> {
    let (_, from, to) = paths(key, restore)?;
    let inspected = inspect(&from, true).ok_or(CHANGED)?;
    if inspected.digest != hash || !missing(&to) {
        return Err(CHANGED.into());
    }
    // Move the inspected directory itself. Never replace, copy or delete.
    shortcuts::rename_handle(&inspected.dir, &to).map_err(|_| DENIED)?;
    if !missing(&from) || inspect_handle(&to, &inspected.dir).as_deref() != Some(hash) {
        // A newly added child or an ACL change must not strand the folder.
        // Roll back only our own handle and never overwrite a replacement.
        if missing(&from) {
            let _ = shortcuts::rename_handle(&inspected.dir, &from);
        }
        return Err(CHANGED.into());
    }
    Ok(())
}

pub(crate) fn exchange(item: &Item, restore: bool) -> crate::ChangeResult {
    let (leaf, hash, digest, _) = fields(item).ok_or(CHANGED)?;
    let mut key = item.clone();
    key.category = "Registre".into();
    key.path = leaf.path();
    key.bytes = 0;
    key.note = super::PERMISSION.into();
    key.digest = digest.into();
    if restore {
        // Restoring the key may change its last-write time. The machine
        // snapshot (including its security descriptor) must still match.
        let parent = leaf.parent(false).map_err(|_| CHANGED)?;
        let live = super::open(&parent, leaf.product, 0).map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                RESTORE_KEY
            } else {
                CHANGED
            }
        })?;
        let state = super::read(&live).ok_or(CHANGED)?;
        if state.digest != digest {
            return Err(CHANGED.into());
        }
        key.modified = state.modified;
    }
    let (_, from, to) = paths(&key, restore)?;
    if inspect(&from, false).ok_or(CHANGED)?.digest != hash {
        return Err(CHANGED.into());
    }
    super::permission::folder(&key, restore, hash)?;
    if !missing(&from) || inspect(&to, false).ok_or(CHANGED)?.digest != hash {
        return Err(CHANGED.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_cache_names_only() {
        for name in ["index.dat", "cache.bin", "cache.dat"] {
            assert!(cache(name));
        }
        for name in [
            "index.dat:notes",
            "cache.bin.lnk",
            "index.dat ",
            "..",
            "bookmarks.dat",
            "cache",
            "Personal.docx",
        ] {
            assert!(!cache(name));
        }
    }
    #[test]
    fn backup_is_a_fixed_sibling_not_a_requested_path() {
        let path = Path::new(r"C:\ProgramData\Cobalt Atlas");
        assert_eq!(
            saved(path, "123456789012-13").unwrap(),
            Path::new(r"C:\ProgramData\Plume-Saved-123456789012-13-Machine64-Data")
        );
        for id in [
            "1234",
            "123456789012-13\\test",
            "../example",
            "123456789012-13:stream",
        ] {
            assert!(saved(path, id).is_none());
        }
    }
}
