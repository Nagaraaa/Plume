//! Same-directory portable upgrade. No installer, shell, elevation or deletion.
//! Files are moved only to unoccupied names, including during recovery.
use super::{verify_file, Manifest, Result, VERSION};
use crate::{
    cleanup::{move_once, plain},
    stamp,
};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    path::{Path, PathBuf},
    process::Command,
    sync::{
        atomic::{AtomicBool, Ordering},
        OnceLock,
    },
};
use windows_sys::Win32::{
    Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, FILE_SHARE_DELETE, FILE_SHARE_READ,
    },
    UI::Shell::IsUserAnAdmin,
};

static SWAPPING: AtomicBool = AtomicBool::new(false);
static AT_START: OnceLock<Identity> = OnceLock::new();

pub(crate) fn remember_executable() {
    if let Some(id) = std::env::current_exe()
        .ok()
        .and_then(|path| open(&path, true).and_then(|file| identity(&file)).ok())
    {
        let _ = AT_START.set(id);
    }
}
pub(crate) fn swapping() -> bool {
    SWAPPING.load(Ordering::Acquire)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Identity(u32, u32, u32);

fn identity(file: &File) -> Result<Identity> {
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: the File owns the live handle and info is fully allocated.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0
        || info.nNumberOfLinks != 1
    {
        return Err("location");
    }
    Ok(Identity(
        info.dwVolumeSerialNumber,
        info.nFileIndexHigh,
        info.nFileIndexLow,
    ))
}

pub(super) struct Target {
    path: PathBuf,
    original: File,
}
fn open(path: &Path, movable: bool) -> Result<File> {
    if !plain(path) || !path.is_file() {
        return Err("location");
    }
    let sharing = if movable {
        FILE_SHARE_READ | FILE_SHARE_DELETE
    } else {
        FILE_SHARE_READ
    };
    OpenOptions::new()
        .read(true)
        .share_mode(sharing)
        .open(path)
        .map_err(|_| "location")
}
#[cfg(not(test))]
pub(crate) fn locked_self() -> Option<(PathBuf, File)> {
    if swapping() || unsafe { IsUserAnAdmin() } != 0 {
        return None;
    }
    let path = std::env::current_exe().ok()?;
    let file = open(&path, false).ok()?;
    (AT_START.get() == Some(&identity(&file).ok()?)).then_some((path, file))
}

fn target(path: PathBuf) -> Result<Target> {
    if !path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("exe"))
    {
        return Err("location");
    }
    let original = open(&path, true)?;
    identity(&original)?;
    Ok(Target { path, original })
}
pub(super) fn location() -> Result<Target> {
    // Never launch the downloaded program with an elevated token.
    if unsafe { IsUserAnAdmin() } != 0 {
        return Err("admin");
    }
    let exe = target(std::env::current_exe().map_err(|_| "location")?)?;
    if AT_START.get() != Some(&identity(&exe.original)?) {
        return Err("changed");
    }
    Ok(exe)
}

fn check_file(file: &File, m: &Manifest) -> Result<()> {
    let mut data = Vec::new();
    file.take(m.size as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|_| "integrity")?;
    verify_file(&data, m)
}

fn swap(
    current: &Target,
    staged: &Path,
    backup: &Path,
    m: &Manifest,
    launch: impl FnOnce(&Path) -> bool,
) -> Result<()> {
    let exe = &current.path;
    let original_id = identity(&current.original)?;
    if identity(&open(exe, true)?)? != original_id {
        return Err("changed");
    }
    let prepared = open(staged, true)?;
    let new_id = identity(&prepared)?;
    check_file(&prepared, m)?;
    move_once(exe, backup).map_err(|_| "location")?;
    // The .previous file remains available even if a third party takes the name.
    let intact = || open(backup, true).and_then(|file| identity(&file)) == Ok(original_id);
    let restore = || {
        if !intact() {
            return Err("recovery");
        }
        move_once(backup, exe).map_err(|_| "recovery")
    };
    if !intact() {
        return Err("recovery");
    }
    if move_once(staged, exe).is_err() {
        restore()?;
        return Err("install");
    }
    // Hold a non-writable, non-deletable handle through CreateProcess.
    let result = (|| {
        let final_file = open(exe, false)?;
        if identity(&final_file)? != new_id {
            return Err("integrity");
        }
        check_file(&final_file, m)?;
        if launch(exe) {
            Ok(())
        } else {
            Err("launch")
        }
    })();
    if let Err(problem) = result {
        // Never displace an unexpected file or clobber another process's output.
        if open(exe, true).and_then(|f| identity(&f)) != Ok(new_id) {
            return Err("recovery");
        }
        move_once(exe, staged).map_err(|_| "recovery")?;
        restore()?;
        return Err(problem);
    }
    Ok(())
}

pub(super) fn apply(current: &Target, m: &Manifest, data: &[u8]) -> Result<()> {
    verify_file(data, m)?;
    let dir = current.path.parent().ok_or("location")?;
    if !plain(dir) {
        return Err("location");
    }
    let id = stamp();
    let staged = dir.join(format!("Plume-{id}.part"));
    let backup = dir.join(format!("Plume-{VERSION}-{id}.previous"));
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .share_mode(0)
        .open(&staged)
        .map_err(|_| "location")?;
    file.write_all(data)
        .and_then(|_| file.sync_all())
        .map_err(|_| "install")?;
    drop(file);
    SWAPPING.store(true, Ordering::Release);
    let result = swap(current, &staged, &backup, m, |path| {
        let Ok(mut child) = Command::new(path).current_dir(dir).spawn() else {
            return false;
        };
        // Catch early startup failure. Never kill a running child on a timeout.
        for _ in 0..15 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            if matches!(child.try_wait(), Ok(Some(_))) {
                return false;
            }
        }
        true
    });
    if result.is_err() {
        SWAPPING.store(false, Ordering::Release)
    }
    result
}

#[cfg(test)]
mod tests {
    use super::super::digest;
    use super::*;
    use std::fs;
    fn fixture() -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("qa")
            .join(stamp());
        fs::create_dir_all(&dir).unwrap();
        assert!(plain(&dir));
        dir
    }
    fn manifest(data: &[u8]) -> Manifest {
        Manifest {
            version: VERSION.to_owned(),
            en: vec![],
            fr: vec![],
            size: data.len(),
            sha256: digest(data),
        }
    }
    #[test]
    fn refuses_tampering_and_occupied_backups_and_rolls_back_spawn_failure() {
        let dir = fixture();
        let exe = dir.join("Plume.exe");
        let staged = dir.join("Plume.part");
        let backup = dir.join("Plume.previous");
        let occupied = dir.join("occupied");
        fs::write(&exe, b"old").unwrap();
        fs::write(&occupied, b"untouched").unwrap();
        let app = target(exe.clone()).unwrap();
        let m = manifest(b"MZok");
        fs::write(&staged, b"MZxx").unwrap();
        assert_eq!(
            swap(&app, &staged, &backup, &m, |_| panic!()),
            Err("integrity")
        );
        assert!(!backup.exists());
        fs::write(&staged, b"MZok").unwrap();
        assert_eq!(
            swap(&app, &staged, &occupied, &m, |_| panic!()),
            Err("location")
        );
        assert_eq!(fs::read(&occupied).unwrap(), b"untouched");
        assert_eq!(swap(&app, &staged, &backup, &m, |_| false), Err("launch"));
        assert_eq!(fs::read(&exe).unwrap(), b"old");
        assert_eq!(fs::read(&staged).unwrap(), b"MZok");
        assert!(!backup.exists());
        assert_eq!(
            swap(&app, &staged, &backup, &m, |p| fs::read(p).unwrap()
                == b"MZok"),
            Ok(())
        );
        assert_eq!(fs::read(&backup).unwrap(), b"old");
    }
    #[test]
    fn refuses_stale_targets_and_hard_links() {
        let dir = fixture();
        let exe = dir.join("Plume.exe");
        fs::write(&exe, b"old").unwrap();
        let app = target(exe.clone()).unwrap();
        move_once(&exe, &dir.join("renamed")).unwrap();
        fs::write(&exe, b"different").unwrap();
        assert_eq!(
            swap(
                &app,
                &dir.join("none"),
                &dir.join("prev"),
                &manifest(b"MZok"),
                |_| panic!()
            ),
            Err("changed")
        );
        fs::hard_link(&exe, dir.join("alias")).unwrap();
        assert!(target(exe).is_err());
    }
    // Exercise Windows' in-use executable behavior on a fresh copy of the test
    // harness. The real app, release files and active test runner stay untouched.
    #[test]
    fn running_copy_can_move_and_restart() {
        const TEST: &str = "updates::install::tests::running_copy_can_move_and_restart";
        let parent = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("qa");
        if let Ok(id) = std::env::var("PLUME_SWAP_CASE") {
            assert!(id.len() > 12 && id.bytes().all(|b| b.is_ascii_digit() || b == b'-'));
            let dir = parent.join(id);
            let exe = dir.join("Plume.exe");
            assert_eq!(std::env::current_exe().unwrap(), exe);
            let app = target(exe.clone()).unwrap();
            let bytes = fs::read(&exe).unwrap();
            let staged = dir.join("new.part");
            fs::copy(&exe, &staged).unwrap();
            swap(
                &app,
                &staged,
                &dir.join("old.previous"),
                &manifest(&bytes),
                |path| {
                    Command::new(path)
                        .arg("--list")
                        .output()
                        .is_ok_and(|r| r.status.success())
                },
            )
            .unwrap();
            return;
        }
        let dir = fixture();
        let exe = dir.join("Plume.exe");
        fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
        let result = Command::new(&exe)
            .args(["--exact", TEST, "--nocapture"])
            .env("PLUME_SWAP_CASE", dir.file_name().unwrap())
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(dir.join("old.previous").is_file() && exe.is_file());
    }
}
