//! Small, bounded Win32 adapters. Registry strings never go through a command shell.
#[path = "logi.rs"]
pub(crate) mod logi;

use crate::Res;
use base64::{engine::general_purpose::STANDARD, Engine};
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
    Graphics::Gdi::*,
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

pub fn store_icon(root: &str, relative: &str) -> Option<String> {
    let folder = Path::new(root);
    if relative.is_empty()
        || !local(folder)
        || Path::new(relative)
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return None;
    }
    let base = folder.join(relative);
    let stem = base.file_stem()?.to_str()?.to_lowercase();
    let files = std::fs::read_dir(base.parent()?).ok()?;
    let mut list = files
        .take(1800)
        .flatten()
        .filter_map(|f| {
            let name = f.file_name().to_str()?.to_lowercase();
            if !name.starts_with(&stem)
                || !name.ends_with(".png")
                || f.metadata().ok()?.len() > 300_000
            {
                return None;
            }
            let score = [
                "targetsize-32_altform-unplated",
                "targetsize-32.",
                "targetsize-48",
                "scale-100.",
                "scale-125.",
                "targetsize-24",
                "scale-200.",
            ]
            .iter()
            .position(|k| name.contains(k))
            .unwrap_or(10);
            Some((score, f.path()))
        })
        .collect::<Vec<_>>();
    list.sort();
    let path = &list.first()?.1;
    if !crate::cleanup::plain(path) {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    Some(format!("data:image/png;base64,{}", STANDARD.encode(bytes)))
}
pub fn app_icon(a: &crate::inventory::App) -> Option<String> {
    if a.kind == "Store" {
        return store_icon(&a.location, &a.icon);
    }
    icon(&a.icon).or_else(|| {
        let folder = a.folder()?;
        if folder.components().count() < 3 {
            return None;
        }
        let mut files = std::fs::read_dir(folder)
            .ok()?
            .take(300)
            .flatten()
            .filter_map(|f| {
                let file = f.file_name().to_string_lossy().to_lowercase();
                if !file.ends_with(".exe")
                    || file.contains("unins")
                    || file.contains("setup")
                    || file.contains("update")
                {
                    return None;
                }
                let stem = file.trim_end_matches(".exe");
                let name = a.name.to_lowercase().replace(' ', "");
                if stem.len() < 3 || !name.contains(&stem.replace(' ', "")) {
                    return None;
                }
                Some(f.path())
            });
        icon(files.next()?.to_str()?)
    })
}
pub fn icon(source: &str) -> Option<String> {
    let (path, index) = source
        .rsplit_once(',')
        .and_then(|(p, i)| i.trim().parse::<i32>().ok().map(|n| (p, n)))
        .unwrap_or((source, 0));
    let path = Path::new(path.trim().trim_matches('"'));
    if !local(path)
        || !matches!(
            path.extension()?.to_str()?.to_ascii_lowercase().as_str(),
            "exe" | "dll" | "ico"
        )
        || !path.is_file()
    {
        return None;
    }
    let file = wide(path.as_os_str());
    let mut handle = null_mut();
    // Draw the PE icon resource into a top-down DIB. Never load the program as code.
    let mut data = unsafe {
        let n = ExtractIconExW(file.as_ptr(), index, &mut handle, null_mut(), 1);
        if n != 1 || handle.is_null() {
            return None;
        }
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            DestroyIcon(handle);
            return None;
        }
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = 32;
        bi.bmiHeader.biHeight = -32;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        let mut addr = null_mut();
        let dib = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut addr, null_mut(), 0);
        if dib.is_null() {
            DeleteDC(dc);
            DestroyIcon(handle);
            return None;
        }
        let old = SelectObject(dc, dib);
        std::ptr::write_bytes(addr.cast::<u8>(), 0, 4096);
        DrawIconEx(dc, 0, 0, handle, 32, 32, 0, null_mut(), DI_NORMAL);
        GdiFlush();
        let data = std::slice::from_raw_parts(addr.cast::<u8>(), 4096).to_vec();
        SelectObject(dc, old);
        DeleteObject(dib);
        DeleteDC(dc);
        DestroyIcon(handle);
        data
    };
    if data.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
        return None;
    }
    for p in data.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
        let a = p[3] as u32;
        if a != 0 && a != 255 {
            for c in &mut p[..3] {
                *c = ((*c as u32 * 255 / a).min(255)) as u8
            }
        }
    }
    let mut out = vec![];
    {
        let mut enc = png::Encoder::new(&mut out, 32, 32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().ok()?.write_image_data(&data).ok()?;
    }
    Some(format!("data:image/png;base64,{}", STANDARD.encode(out)))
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
