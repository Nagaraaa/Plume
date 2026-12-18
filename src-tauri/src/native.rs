//! Small, bounded Win32 adapters. Registry strings never go through a command shell.
#[path = "logi.rs"]
pub(crate) mod logi;
#[path = "signature.rs"]
mod signature;

use crate::Res;
use std::{
    ffi::OsStr,
    mem::size_of,
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::CloseHandle,
    System::{
        Environment::ExpandEnvironmentStringsW, SystemInformation::GetSystemDirectoryW,
        Threading::*,
    },
    UI::{Shell::*, WindowsAndMessaging::*},
};

fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain([0]).collect()
}
pub fn system() -> PathBuf {
    let mut buf = [0u16; 512];
    let len = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), 512) } as usize;
    assert!((1..512).contains(&len));
    String::from_utf16_lossy(&buf[..len]).into()
}
pub fn expand(s: &str) -> String {
    let raw = wide(OsStr::new(s));
    let mut buf = vec![0u16; 32768];
    let n = unsafe { ExpandEnvironmentStringsW(raw.as_ptr(), buf.as_mut_ptr(), 32768) } as usize;
    if n == 0 || n > buf.len() {
        return s.to_owned();
    }
    String::from_utf16_lossy(&buf[..n - 1])
}
pub fn local(p: &Path) -> bool {
    let s = p.as_os_str().to_string_lossy();
    let b = s.as_bytes();
    if b.len() < 3
        || !b[0].is_ascii_alphabetic()
        || b[1] != b':'
        || b[2] != b'\\'
        || s[2..].contains(':')
        || s.contains(['\0', '\n', '\r', '"'])
    {
        return false;
    }
    let root = [b[0] as u16, 58, 92, 0];
    unsafe { windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(root.as_ptr()) == 3 }
}

fn unelevated_process() -> bool {
    use windows_sys::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    let mut raw = null_mut();
    let mut elevation = TOKEN_ELEVATION::default();
    let mut used = 0;
    // SAFETY: query the primary token inherited by a child. Own the handle for
    // this call only and require a complete reply, even for a non-admin caller.
    unsafe {
        if IsUserAnAdmin() != 0 || OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw) == 0
        {
            return false;
        }
        let token = OwnedHandle::from_raw_handle(raw);
        GetTokenInformation(
            token.as_raw_handle(),
            TokenElevation,
            std::ptr::from_mut(&mut elevation).cast(),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut used,
        ) != 0
            && used == size_of::<TOKEN_ELEVATION>() as u32
            && elevation.TokenIsElevated == 0
    }
}

fn battle_net_executable(
    folder: &Path,
    unelevated: bool,
    known_folder: impl Fn(u32) -> Option<PathBuf>,
) -> Option<PathBuf> {
    if !unelevated {
        return None;
    }
    let declared = folder.to_str()?;
    let declared = declared.strip_suffix('\\').unwrap_or(declared);
    // Compare the original spelling, not normalized components. Build the actual
    // command solely from a Windows known folder, never from the registered path.
    [CSIDL_PROGRAM_FILESX86, CSIDL_PROGRAM_FILES]
        .into_iter()
        .filter_map(known_folder)
        .map(|root| root.join("Battle.net"))
        .find(|dir| {
            dir.to_str()
                .is_some_and(|s| declared.eq_ignore_ascii_case(s))
        })
        .map(|dir| dir.join("Battle.net.exe"))
}

pub(crate) fn open_battle_net(folder: &Path) -> Res<()> {
    const ERROR: &str = "Impossible d’ouvrir Battle.net en toute sécurité.";
    let path = battle_net_executable(folder, unelevated_process(), crate::reviewed::known_folder)
        .ok_or(ERROR)?;
    crate::fingerprint::with_pinned_file(&path, |file| {
        if !signature::Vendor::Blizzard.verified(&path, file) {
            return Err(ERROR.into());
        }
        // CreateProcess with an absolute executable and no parameters. Never
        // delegate to the shell or retry with elevation if Windows refuses.
        std::process::Command::new(&path)
            .current_dir(system())
            .spawn()
            .map(|_| ())
            .map_err(|_| ERROR.to_owned())
    })
    .map_err(|_| ERROR.to_owned())
}

#[test]
fn battle_net_requires_an_unelevated_process_and_an_exact_program_files_folder() {
    let known = |id| match id {
        CSIDL_PROGRAM_FILESX86 => Some(PathBuf::from(r"D:\Apps (x86)")),
        CSIDL_PROGRAM_FILES => Some(PathBuf::from(r"D:\Apps")),
        _ => None,
    };
    for (folder, exe) in [
        (r"D:\Apps\Battle.net", r"D:\Apps\Battle.net\Battle.net.exe"),
        (
            r"d:\apps (x86)\battle.NET\",
            r"D:\Apps (x86)\Battle.net\Battle.net.exe",
        ),
    ] {
        let p = Path::new(folder);
        assert_eq!(
            battle_net_executable(p, true, known),
            Some(PathBuf::from(exe))
        );
        assert!(battle_net_executable(p, false, known).is_none());
        assert!(battle_net_executable(p, true, |_| None).is_none());
    }
    for bad in [
        r"C:\Program Files\Battle.net",
        r"D:\Apps\Battle.net.exe",
        r"D:\Apps\Battle.net\Agent",
        r"D:\Apps\World of Warcraft",
        r"D:\Apps\Battle.net Beta",
        r"D:\Apps\.\Battle.net",
        r"D:\Apps\Other\..\Battle.net",
        r"D:\Apps\\Battle.net",
        r"D:\Apps\Battle.net.",
        r"D:\Apps\Battle.net:stream",
        r"\\server\Apps\Battle.net",
        "D:\\Apps\\Battle.net\0other",
    ] {
        assert!(
            battle_net_executable(Path::new(bad), true, known).is_none(),
            "{bad:?}"
        );
    }
}

pub fn shell(target: &str, args: &str, wait: bool) -> Res<u32> {
    execute(target, args, wait, "open")
}
fn execute(target: &str, args: &str, wait: bool, action: &str) -> Res<u32> {
    process_status(start(target, args, wait, action, None)?)
}
fn start(
    target: &str,
    args: &str,
    wait: bool,
    action: &str,
    directory: Option<&Path>,
) -> Res<Option<OwnedHandle>> {
    start_with_owner(target, args, wait, action, directory, null_mut()).map_err(|e| e.to_string())
}
fn start_with_owner(
    target: &str,
    args: &str,
    wait: bool,
    action: &str,
    directory: Option<&Path>,
    owner: windows_sys::Win32::Foundation::HWND,
) -> std::io::Result<Option<OwnedHandle>> {
    if target.contains('\0') || args.contains('\0') {
        return Err(std::io::Error::other("Commande incorrecte."));
    }
    let file = wide(OsStr::new(target));
    let params = wide(OsStr::new(args));
    let verb = wide(OsStr::new(action));
    let working_dir = directory.map(|dir| wide(dir.as_os_str()));
    // Buffers live until the call returns. Only request a process handle when waiting.
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.hwnd = owner;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        if !args.is_empty() {
            info.lpParameters = params.as_ptr()
        }
        if let Some(dir) = &working_dir {
            info.lpDirectory = dir.as_ptr();
        }
        info.fMask = SEE_MASK_NOASYNC | if wait { SEE_MASK_NOCLOSEPROCESS } else { 0 };
        info.nShow = SW_SHOWNORMAL;
        if ShellExecuteExW(&mut info) == 0 {
            return Err(std::io::Error::last_os_error());
        }
        let handle = info.hProcess;
        if handle.is_null() {
            if wait {
                return Err(std::io::Error::other(
                    "Windows n’a pas renvoyé de processus à suivre.",
                ));
            }
            return Ok(None);
        }
        let process = OwnedHandle::from_raw_handle(handle);
        Ok(wait.then_some(process))
    }
}
fn uac_cancelled(error: &std::io::Error) -> bool {
    error.raw_os_error() == Some(windows_sys::Win32::Foundation::ERROR_CANCELLED as i32)
}

#[test]
fn uac_cancellation_is_distinct_from_access_denied() {
    assert!(uac_cancelled(&std::io::Error::from_raw_os_error(1223)));
    assert!(!uac_cancelled(&std::io::Error::from_raw_os_error(5)));
    assert!(!uac_cancelled(&std::io::Error::other("1223")));
}

#[cfg(not(test))]
pub(crate) fn machine_permission(request: &str) -> Res<u32> {
    let (exe, _lock) = crate::updates::locked_self().ok_or("Commande incorrecte.")?;
    let owner = crate::confirmation::main_window().ok_or("Fenêtre indisponible.")?;
    let child = match start_with_owner(
        exe.to_str().ok_or("Commande incorrecte.")?,
        &format!(
            "{} {request} {} {}",
            crate::machine_key::SWITCH,
            crate::confirmation::theme_code(),
            owner as usize
        ),
        true,
        "runas",
        Some(&system()),
        owner,
    ) {
        Ok(child) => child,
        Err(e) if uac_cancelled(&e) => return Ok(crate::machine_key::CANCELLED),
        Err(e) => return Err(e.to_string()),
    };
    if let Some(process) = child.as_ref() {
        // SAFETY: grant only the child returned by ShellExecuteExW the
        // opportunity to activate its prompt. Windows may deny the handoff.
        unsafe {
            let pid = GetProcessId(process.as_raw_handle());
            if pid != 0 && pid != ASFW_ANY {
                AllowSetForegroundWindow(pid);
            }
        }
    }
    process_status(child)
}
fn process_status(process: Option<OwnedHandle>) -> Res<u32> {
    let Some(process) = process else { return Ok(0) };
    let handle = process.as_raw_handle();
    let mut code = 0;
    // SAFETY: process owns this handle until after the exit code is read.
    if unsafe {
        WaitForSingleObject(handle, INFINITE) != 0 || GetExitCodeProcess(handle, &mut code) == 0
    } {
        return Err("Impossible de vérifier le résultat du processus.".into());
    }
    Ok(code)
}
pub fn foreground(pointer: bool) -> Option<String> {
    unsafe {
        let hwnd = if pointer {
            let mut point = std::mem::zeroed();
            if GetCursorPos(&mut point) == 0 {
                return None;
            }
            WindowFromPoint(point)
        } else {
            GetForegroundWindow()
        };
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == std::process::id() || pid == 0 {
            return None;
        }
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut buf = vec![0u16; 32768];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(handle);
        if ok == 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// Elevate this fixed restore-point request without accepting user expressions.
pub fn checkpoint() -> Res<()> {
    let program = system().join(r"WindowsPowerShell\v1.0\powershell.exe");
    let args = r#"-NonInteractive -NoProfile -Command "try { $ErrorActionPreference='Stop'; $d='Plume '+[Guid]::NewGuid().ToString('N'); Checkpoint-Computer -Description $d -RestorePointType APPLICATION_UNINSTALL -WarningAction Stop; if (Get-ComputerRestorePoint | Where-Object Description -eq $d) { exit 0 }; exit 2 } catch {exit 1}""#;
    match execute(&program.display().to_string(),args,true,"runas")?{
        0=>Ok(()),_=>Err("Point non vérifié. Contrôlez la protection du système et la date du dernier point dans Windows.".into())
    }
}
/// Caller has revalidated a directory inside the vault. Keep the system confirmation enabled.
pub fn recycle(path: &Path) -> Res<()> {
    let mut source = wide(path.as_os_str());
    source.push(0);
    unsafe {
        let mut request: SHFILEOPSTRUCTW = std::mem::zeroed();
        request.wFunc = FO_DELETE;
        request.pFrom = source.as_ptr();
        request.fFlags = (FOF_ALLOWUNDO | FOF_WANTNUKEWARNING) as u16;
        let status = SHFileOperationW(&mut request);
        if request.fAnyOperationsAborted != 0 {
            return Err("Déplacement annulé.".into());
        }
        if status != 0 || path.exists() {
            return Err(format!("Windows a refusé le déplacement ({status})."));
        }
    }
    Ok(())
}
