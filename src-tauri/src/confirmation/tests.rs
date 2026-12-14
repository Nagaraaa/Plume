//! Opt-in visual QA. Every prompt runs on its own GUI thread with a test owner.
//! No application commands, global input, screen captures or desktop searches.
use super::show;
use crate::i18n::Lang;
use std::{
    cell::Cell, fs, mem::size_of, path::Path, path::PathBuf, ptr::null_mut, sync::mpsc,
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::*,
    Storage::Xps::PrintWindow,
    System::Threading::GetCurrentThreadId,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    Close,
    Escape,
    Enter,
    Confirm,
}

struct Probe {
    owner: HWND,
    dark: bool,
    title: String,
    lang: Lang,
    action: Action,
    capture: Option<PathBuf>,
}

thread_local! {
    static PENDING: Cell<Option<Probe>> = const { Cell::new(None) };
    static CHECKED: Cell<bool> = const { Cell::new(false) };
}

// Render only this HWND into an off-screen, top-down DIB. Never copy pixels
// from the desktop, even when the dialog is covered by another window.
unsafe fn capture(dialog: HWND, path: &Path, dark: bool) {
    let mut rect = RECT::default();
    assert_ne!(GetWindowRect(dialog, &mut rect), 0);
    let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
    assert!((1..=4096).contains(&w) && (1..=4096).contains(&h));
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let dc = CreateCompatibleDC(null_mut());
    assert!(!dc.is_null());
    let mut bits = null_mut();
    let dib = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    let mut image = None;
    if !dib.is_null() && !bits.is_null() {
        let old = SelectObject(dc, dib);
        if !old.is_null() {
            let len = w as usize * h as usize * 4;
            std::ptr::write_bytes(bits.cast::<u8>(), 0, len);
            if PrintWindow(dialog, dc, PW_RENDERFULLCONTENT) != 0 && GdiFlush() != 0 {
                image = Some(std::slice::from_raw_parts(bits.cast::<u8>(), len).to_vec());
            }
            SelectObject(dc, old);
        }
    }
    if !dib.is_null() {
        DeleteObject(dib);
    }
    DeleteDC(dc);
    let mut pixels = image.expect("PrintWindow failed");
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        pixel[3] = 255;
    }
    let rgba = pixels.as_chunks::<4>().0;
    let (card, accent) = if dark {
        ([29, 32, 36, 255], [102, 228, 191, 255])
    } else {
        ([255, 255, 255, 255], [83, 224, 182, 255])
    };
    assert!(rgba.iter().filter(|p| **p == card).count() > rgba.len() / 2);
    assert!(rgba.contains(&accent), "Missing confirmation button");
    let file = fs::File::create_new(path).unwrap();
    let mut encoder = png::Encoder::new(file, w as u32, h as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
}

unsafe fn text(hwnd: HWND) -> String {
    let mut buf = [0; 4096];
    let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
    String::from_utf16_lossy(&buf[..len as usize])
}

unsafe fn ours(hwnd: HWND) -> bool {
    let mut pid = 0;
    !hwnd.is_null()
        && GetWindowThreadProcessId(hwnd, &mut pid) == GetCurrentThreadId()
        && pid == std::process::id()
}

unsafe fn probe(dialog: HWND, test: &Probe) {
    assert_eq!(GetWindow(dialog, GW_OWNER), test.owner);
    assert_eq!(IsWindowEnabled(test.owner), 0);
    let cancel = GetDlgItem(dialog, 2);
    let confirm = GetDlgItem(dialog, 100);
    let details = GetDlgItem(dialog, 101);
    for control in [cancel, confirm, details] {
        assert!(ours(control) && GetParent(control) == dialog && IsWindowVisible(control) != 0);
    }
    assert_eq!(GetFocus(), cancel, "Default focus must be on Cancel");
    assert_eq!(text(cancel), test.lang.text("Annuler", "Cancel"));
    assert_eq!(text(confirm), test.lang.text("Confirmer", "Confirm"));
    let expected = ES_READONLY | ES_MULTILINE;
    assert_eq!(GetWindowLongW(details, GWL_STYLE) & expected, expected);
    if test.lang == Lang::En {
        assert!(
            text(details).contains("Plume-QA-24"),
            "Long text was truncated"
        );
        assert_ne!(GetWindowLongW(details, GWL_STYLE) as u32 & WS_VSCROLL, 0);
    } else {
        assert!(text(details).contains("Boreal Notes"));
        assert_eq!(GetWindowLongW(details, GWL_STYLE) as u32 & WS_VSCROLL, 0);
    }
    if let Some(path) = &test.capture {
        capture(dialog, path, test.dark);
    }
    match test.action {
        Action::Close => assert_ne!(PostMessageW(dialog, WM_CLOSE, 0, 0), 0),
        Action::Escape | Action::Enter => {
            let vk = if test.action == Action::Escape {
                VK_ESCAPE
            } else {
                VK_RETURN
            };
            // Only the dialog manager's own queue processes the synthetic key.
            assert_eq!(GetFocus(), cancel);
            assert_ne!(PostMessageW(cancel, WM_KEYDOWN, vk as usize, 1), 0);
        }
        Action::Confirm => {
            SetFocus(confirm);
            assert_eq!(GetFocus(), confirm);
            SendMessageW(confirm, BM_CLICK, 0, 0);
        }
    }
}

unsafe extern "system" fn inspect(_: HWND, _: u32, timer: usize, _: u32) {
    let Some(test) = PENDING.take() else { return };
    let dialog = GetActiveWindow();
    if !ours(dialog) || IsWindowVisible(dialog) == 0 || text(dialog) != test.title {
        PENDING.set(Some(test));
        return;
    }
    KillTimer(null_mut(), timer);
    // Never unwind through the user32 callback. A failed assertion must also
    // release the modal loop, without reporting a successful cancellation.
    if std::panic::catch_unwind(|| probe(dialog, &test)).is_ok() {
        CHECKED.set(true);
    } else {
        EndDialog(dialog, 2);
    }
}

unsafe extern "system" fn timeout(_: HWND, _: u32, _: usize, _: u32) {
    CHECKED.set(false);
    PostQuitMessage(1); // Only this disposable GUI thread.
}

#[test]
#[ignore = "Opens four fictitious Win32 prompts on an interactive test desktop"]
fn native_confirmation_dialog() {
    let output = std::env::var_os("PLUME_DIALOG_QA_DIR")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from);
    if let Some(dir) = &output {
        fs::create_dir_all(dir).unwrap();
    }
    for (action, dark, lang) in [
        (Action::Close, false, Lang::Fr),
        (Action::Escape, true, Lang::En),
        (Action::Enter, true, Lang::Fr),
        (Action::Confirm, false, Lang::En),
    ] {
        let pid = std::process::id();
        let theme = if dark { "dark" } else { "light" };
        let locale = lang.text("fr", "en");
        let capture = output
            .as_ref()
            .map(|dir| dir.join(format!("confirmation-{theme}-{locale}-{pid}.png")));
        let title = lang
            .text("Plume · Désinstallation", "Plume · Quarantine · 24 items")
            .to_owned();
        let description = if lang == Lang::Fr {
            crate::uninstall_question(
                lang,
                "Boreal Notes",
                "",
                r"C:\Program Files\Boreal Notes\Uninstall.exe",
                "",
            )
        } else {
            let mut list = String::from("Review this sample selection?\r\n\r\n");
            for n in 1..=24 {
                list.push_str(&format!(
                    "C:\\Demo\\Plume-QA-{n:02}\\Studio\\sample.exe\r\n"
                ));
            }
            list
        };
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || unsafe {
            let owner = CreateWindowExW(
                0,
                windows_sys::core::w!("Static"),
                windows_sys::core::w!("Plume test"),
                WS_POPUP,
                40,
                40,
                930,
                620,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            );
            assert!(ours(owner));
            PENDING.set(Some(Probe {
                owner,
                dark,
                title: title.clone(),
                lang,
                action,
                capture,
            }));
            let check = SetTimer(null_mut(), 0, 200, Some(inspect));
            let limit = SetTimer(null_mut(), 0, 5000, Some(timeout));
            assert_ne!(check, 0);
            assert_ne!(limit, 0);
            let result = show(owner, dark, lang, &title, &description);
            assert_ne!(IsWindowEnabled(owner), 0);
            DestroyWindow(owner);
            KillTimer(null_mut(), check);
            KillTimer(null_mut(), limit);
            let _ = send.send((CHECKED.get(), result));
        });
        // A stuck paint routine can also prevent WM_TIMER from being dispatched.
        let actual = receive.recv_timeout(Duration::from_secs(8));
        assert_eq!(
            actual,
            Ok((true, Some(action == Action::Confirm))),
            "{action:?}"
        );
    }
}
