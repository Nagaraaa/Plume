//! The WebView supplies only its resolved theme. The native action owns the text,
//! window lifetime and decision, including for every item in a batch.
use crate::i18n::Lang;
use std::{
    mem::size_of,
    ptr::null_mut,
    sync::atomic::{AtomicBool, AtomicPtr, Ordering},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::{HWND, LPARAM, RECT, WPARAM},
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, SystemServices::SS_NOPREFIX},
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            Controls::{
                SetWindowTheme, DRAWITEMSTRUCT, EM_GETLINECOUNT, ODS_FOCUS, ODS_SELECTED,
                WC_BUTTONW, WC_EDITW, WC_STATICW,
            },
            HiDpi::{GetDpiForSystem, GetDpiForWindow},
            Input::KeyboardAndMouse::SetFocus,
            WindowsAndMessaging::*,
        },
    },
};

#[cfg(test)]
mod tests;

static OWNER: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(null_mut());
static DARK: AtomicBool = AtomicBool::new(true);

pub fn set_owner(owner: HWND) {
    OWNER.store(owner, Ordering::Release);
}

#[cfg(not(test))]
pub(crate) fn main_window() -> Option<HWND> {
    let owner = OWNER.load(Ordering::Acquire);
    valid_owner(owner, std::process::id()).then_some(owner)
}

// An elevated prompt may only be owned by the authenticated requesting
// process's live, visible top-level window. Never fall back to another app.
#[cfg(not(test))]
pub(crate) fn valid_owner(window: HWND, pid: u32) -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
    let mut actual = 0;
    // SAFETY: query only. The HWND comes from another process and may expire.
    unsafe {
        !window.is_null()
            && GetWindowThreadProcessId(window, &mut actual) != 0
            && actual == pid
            && GetAncestor(window, GA_ROOTOWNER) == window
            && IsWindowVisible(window) != 0
            && IsIconic(window) == 0
            && IsWindowEnabled(window) != 0
    }
}

#[tauri::command]
pub fn set_dialog_theme(dark: bool) {
    DARK.store(dark, Ordering::Relaxed);
}

#[cfg(not(test))]
pub(crate) fn theme_code() -> &'static str {
    if DARK.load(Ordering::Relaxed) {
        "dark"
    } else {
        "light"
    }
}

pub fn ask(lang: Lang, title: &str, description: &str) -> Option<bool> {
    let owner = OWNER.load(Ordering::Acquire);
    if owner.is_null() || unsafe { IsWindow(owner) } == 0 {
        return Some(false);
    }
    if high_contrast() {
        return None;
    }
    show(
        owner,
        DARK.load(Ordering::Relaxed),
        lang,
        title,
        description,
    )
}

fn high_contrast() -> bool {
    let size = size_of::<HIGHCONTRASTW>() as u32;
    let mut contrast = HIGHCONTRASTW {
        cbSize: size,
        ..Default::default()
    };
    (unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            size,
            (&mut contrast as *mut HIGHCONTRASTW).cast(),
            0,
        )
    }) == 0
        || contrast.dwFlags & HCF_HIGHCONTRASTON != 0
}

// Build the complete confirmation inside the privileged helper. Only the
// validated registry path and fixed language/theme codes cross this boundary.
fn key_prompt(lang: Lang, restore: bool) -> (&'static str, &'static str, &'static str) {
    if restore {
        (
            lang.text("Restaurer ce réglage ?", "Restore this setting?"),
            lang.text(
                "Le réglage sera rétabli pour tous les comptes Windows.",
                "This setting will be restored for all Windows accounts.",
            ),
            lang.text("Restaurer", "Restore"),
        )
    } else {
        (
            lang.text("Retirer ce réglage ?", "Remove this setting?"),
            lang.text(
                "Le retrait concerne tous les comptes Windows. Plume conserve une sauvegarde dans le registre.",
                "This affects all Windows accounts. Plume keeps a backup in the registry.",
            ),
            lang.text("Retirer", "Remove"),
        )
    }
}

#[cfg(not(test))]
pub(crate) fn confirm_key(
    owner: HWND,
    pid: u32,
    dark: bool,
    lang: Lang,
    path: &str,
    restore: bool,
) -> Option<bool> {
    let (title, warning, action) = if path.starts_with(r"HKLM\") {
        key_prompt(lang, restore)
    } else if restore {
        (
            lang.text("Restaurer ce dossier ?", "Restore this folder?"),
            lang.text(
                "Ce dossier sera rétabli pour tous les comptes Windows.",
                "This folder will be restored for all Windows accounts.",
            ),
            lang.text("Restaurer", "Restore"),
        )
    } else {
        (lang.text("Retirer ce dossier ?", "Remove this folder?"),
        lang.text("Ce dossier concerne tous les comptes Windows. Vous pourrez le restaurer dans Plume.", "This folder affects all Windows accounts. You can restore it in Plume."),
        lang.text("Retirer", "Remove"))
    };
    let colors = if high_contrast() {
        Palette::system()
    } else {
        Palette::new(dark)
    };
    if !valid_owner(owner, pid) {
        return None;
    }
    let approved = show_prompt(
        owner,
        colors,
        lang,
        title,
        &format!("{warning}\n\n{path}"),
        action,
    )?;
    valid_owner(owner, pid).then_some(approved)
}

const ACCEPT: i32 = 100;
const MESSAGE: i32 = 101;
const DISMISS: i32 = 102;
const FAILED: isize = -2;

// Convert the CSS palette in style.css to the COLORREF byte order.
const fn rgb(hex: u32) -> u32 {
    hex.swap_bytes() >> 8
}
struct Palette {
    card: u32,
    text: u32,
    secondary: u32,
    border: u32,
    primary: u32,
    primary_text: u32,
    primary_pressed: u32,
    focus: u32,
    pressed: u32,
}
impl Palette {
    fn new(dark: bool) -> Self {
        let color = |night, day| rgb(if dark { night } else { day });
        Self {
            card: color(0x1d2024, 0xffffff),
            text: color(0xeef0f2, 0x172127),
            secondary: color(0xb3b8c0, 0x47525c),
            border: color(0x30343a, 0xd9dfe4),
            primary: color(0x66e4bf, 0x53e0b6),
            primary_text: rgb(0x102b23),
            primary_pressed: rgb(0x43c9a3),
            focus: color(0x6ae4c2, 0x006c55),
            pressed: color(0x33383e, 0xe8f7f3),
        }
    }
    // Retain the localized controls and the verified owner even when
    // Windows high contrast takes precedence over the app palette.
    #[cfg(not(test))]
    fn system() -> Self {
        // SAFETY: reads only the current Windows system colors.
        unsafe {
            Self {
                card: GetSysColor(COLOR_WINDOW),
                text: GetSysColor(COLOR_WINDOWTEXT),
                secondary: GetSysColor(COLOR_WINDOWTEXT),
                border: GetSysColor(COLOR_WINDOWTEXT),
                primary: GetSysColor(COLOR_HIGHLIGHT),
                primary_text: GetSysColor(COLOR_HIGHLIGHTTEXT),
                primary_pressed: GetSysColor(COLOR_HIGHLIGHT),
                focus: GetSysColor(COLOR_WINDOWTEXT),
                pressed: GetSysColor(COLOR_WINDOW),
            }
        }
    }
}

struct Object(HGDIOBJ);
impl Object {
    fn new(raw: HGDIOBJ) -> Option<Self> {
        (!raw.is_null()).then_some(Self(raw))
    }
}
impl Drop for Object {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.0);
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
fn scale(points: i32, dpi: u32) -> i32 {
    (points * dpi as i32 + 48) / 96
}

struct Prompt {
    dpi: u32,
    colors: Palette,
    brush: Object,
    heading: Object,
    regular: Object,
    medium: Object,
    title: Vec<u16>,
    caption: Vec<u16>,
    message: Vec<u16>,
    action: &'static str,
    lang: Lang,
    owner: HWND,
}

// The dialog manager expects three zero WORDs (menu, class and title) after
// the packed DLGTEMPLATE. Controls are created after measuring at the owner's DPI.
#[repr(C, align(4))]
struct Template {
    header: DLGTEMPLATE,
    empty: [u16; 3],
}

fn show(owner: HWND, dark: bool, lang: Lang, title: &str, description: &str) -> Option<bool> {
    show_prompt(
        owner,
        Palette::new(dark),
        lang,
        title,
        description,
        lang.text("Confirmer", "Confirm"),
    )
}

fn show_prompt(
    owner: HWND,
    colors: Palette,
    lang: Lang,
    title: &str,
    description: &str,
    action: &'static str,
) -> Option<bool> {
    if title.contains('\0') || description.contains('\0') || description.is_empty() {
        return Some(false);
    }
    // SAFETY: the template and prompt, including their fonts, brushes and strings,
    // outlive the synchronous Win32 dialog and every child control.
    unsafe {
        let dpi = if owner.is_null() {
            GetDpiForSystem()
        } else {
            GetDpiForWindow(owner)
        };
        if !(72..=768).contains(&dpi) {
            return None;
        }
        let font = |points, weight| {
            Object::new(CreateFontW(
                -scale(points, dpi),
                0,
                0,
                0,
                weight as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                CLEARTYPE_QUALITY as u32,
                0,
                w!("Segoe UI"),
            ))
        };
        let prompt = Prompt {
            dpi,
            brush: Object::new(CreateSolidBrush(colors.card))?,
            colors,
            heading: font(18, FW_SEMIBOLD)?,
            regular: font(14, FW_NORMAL)?,
            medium: font(14, FW_SEMIBOLD)?,
            title: wide(title),
            caption: wide(title.strip_prefix("Plume · ").unwrap_or(title)),
            message: wide(&description.replace("\r\n", "\n").replace('\n', "\r\n")),
            lang,
            action,
            owner,
        };
        let template = Template {
            header: DLGTEMPLATE {
                style: WS_POPUP | DS_NOIDLEMSG as u32,
                ..Default::default()
            },
            empty: [0; 3],
        };
        let result = DialogBoxIndirectParamW(
            GetModuleHandleW(null_mut()),
            &template.header,
            owner,
            Some(procedure),
            (&prompt as *const Prompt) as isize,
        );
        match result {
            code if code == ACCEPT as isize => Some(true),
            code if code == IDCANCEL as isize => Some(false),
            _ => None,
        }
    }
}

impl Prompt {
    unsafe fn init(&self, hwnd: HWND) -> Option<()> {
        let px = |value| scale(value, self.dpi);
        let mut monitor = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(
            MonitorFromWindow(self.owner, MONITOR_DEFAULTTOPRIMARY),
            &mut monitor,
        ) == 0
        {
            return None;
        }
        let work = monitor.rcWork;
        let mut anchor = RECT::default();
        if self.owner.is_null()
            || GetWindowRect(self.owner, &mut anchor) == 0
            || IsIconic(self.owner) != 0
        {
            anchor = work;
        }
        let width = px(510).min(work.right - work.left - px(16));
        let max_height = px(510).min(work.bottom - work.top - px(16));
        if width < px(400) || max_height < px(240) {
            return None;
        }
        let pad = px(24);
        let content = width - pad * 2;
        let child = |id: i32, class, label: &[u16], style, font: &Object, rect: [i32; 4]| {
            let [x, y, w, h] = rect;
            let control = CreateWindowExW(
                0,
                class,
                label.as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                x,
                y,
                w,
                h,
                hwnd,
                id as usize as HMENU,
                GetModuleHandleW(null_mut()),
                null_mut(),
            );
            if control.is_null() {
                return None;
            }
            SendMessageW(control, WM_SETFONT, font.0 as usize, 0);
            Some(control)
        };
        if SetWindowTextW(hwnd, self.title.as_ptr()) == 0 {
            return None;
        }
        child(
            103,
            WC_STATICW,
            &self.caption,
            SS_NOPREFIX,
            &self.heading,
            [pad, px(21), content - px(38), px(29)],
        )?;
        let body_y = px(64);
        let button_h = px(35);
        let max_body = max_height - body_y - pad * 2 - button_h;
        // A real read-only edit provides selection, assistive technology and
        // line wrapping even for an executable path with no spaces.
        let body = child(
            MESSAGE,
            WC_EDITW,
            &self.message,
            WS_TABSTOP | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32,
            &self.regular,
            [pad, body_y, content, max_body],
        )?;
        if GetWindowTextLengthW(body) as usize + 1 != self.message.len() {
            return None;
        }
        let dc = GetDC(body);
        if dc.is_null() {
            return None;
        }
        let old = SelectObject(dc, self.regular.0);
        let mut metrics = TEXTMETRICW::default();
        GetTextMetricsW(dc, &mut metrics);
        SelectObject(dc, old);
        ReleaseDC(body, dc);
        if metrics.tmHeight <= 0 {
            return None;
        }
        let lines = SendMessageW(body, EM_GETLINECOUNT, 0, 0) as i32;
        let ideal = lines.saturating_mul(metrics.tmHeight).saturating_add(px(5));
        let body_h = ideal.clamp(px(36), max_body);
        if ideal > max_body {
            if self.colors.card == rgb(0x1d2024) {
                SetWindowTheme(body, w!("DarkMode_Explorer"), null_mut());
            }
            SetWindowLongPtrW(
                body,
                GWL_STYLE,
                GetWindowLongPtrW(body, GWL_STYLE) | WS_VSCROLL as isize,
            );
        }
        if SetWindowPos(
            body,
            null_mut(),
            0,
            0,
            content,
            body_h,
            SWP_NOMOVE | SWP_NOZORDER | SWP_FRAMECHANGED,
        ) == 0
        {
            return None;
        }
        let y = body_y + body_h + pad;
        let height = y + button_h + pad;
        let button = |id, label: &str, rect| {
            child(
                id,
                WC_BUTTONW,
                &wide(label),
                WS_TABSTOP | BS_OWNERDRAW as u32,
                &self.medium,
                rect,
            )
        };
        let right = width - pad;
        let cancel = button(
            IDCANCEL,
            self.lang.text("Annuler", "Cancel"),
            [right - px(202), y, px(88), button_h],
        )?;
        button(ACCEPT, self.action, [right - px(104), y, px(104), button_h])?;
        button(
            DISMISS,
            self.lang.text("Fermer", "Close"),
            [right - px(25), px(16), px(32), px(32)],
        )?;

        let x = ((anchor.left + anchor.right - width) / 2).clamp(work.left, work.right - width);
        let top = ((anchor.top + anchor.bottom - height) / 2).clamp(work.top, work.bottom - height);
        let region = CreateRoundRectRgn(0, 0, width + 1, height + 1, px(26), px(26));
        if !region.is_null() && SetWindowRgn(hwnd, region, 0) == 0 {
            DeleteObject(region);
        }
        if SetWindowPos(
            hwnd,
            null_mut(),
            x,
            top,
            width,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        ) == 0
        {
            return None;
        }
        SendMessageW(hwnd, DM_SETDEFID, IDCANCEL as usize, 0);
        SetFocus(cancel);
        Some(())
    }

    unsafe fn button(&self, item: &DRAWITEMSTRUCT) {
        let colors = &self.colors;
        let px = |value| scale(value, self.dpi);
        let dc = item.hDC;
        let mut rect = item.rcItem;
        let close = item.CtlID == DISMISS as u32;
        let primary = item.CtlID == ACCEPT as u32;
        let pressed = item.itemState & ODS_SELECTED != 0;
        let focused = item.itemState & ODS_FOCUS != 0;
        let bg = if primary {
            if pressed {
                colors.primary_pressed
            } else {
                colors.primary
            }
        } else if pressed {
            colors.pressed
        } else {
            colors.card
        };
        let fg = if primary {
            colors.primary_text
        } else if close {
            colors.secondary
        } else {
            colors.text
        };
        let saved = SaveDC(dc);
        FillRect(dc, &rect, self.brush.0);
        SelectObject(dc, GetStockObject(DC_BRUSH));
        SelectObject(dc, GetStockObject(DC_PEN));
        if focused {
            SetDCPenColor(dc, colors.focus);
            SetDCBrushColor(dc, colors.focus);
            RoundRect(dc, 0, 0, rect.right, rect.bottom, px(16), px(16));
            InflateRect(&mut rect, -px(2), -px(2));
        }
        SetDCBrushColor(dc, bg);
        SetDCPenColor(dc, if close || primary { bg } else { colors.border });
        RoundRect(
            dc,
            rect.left,
            rect.top,
            rect.right,
            rect.bottom,
            px(14),
            px(14),
        );
        SelectObject(dc, self.medium.0);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, fg);
        let mut label = [0; 32];
        let text = if close {
            SelectObject(dc, self.heading.0);
            w!("×")
        } else {
            GetWindowTextW(item.hwndItem, label.as_mut_ptr(), label.len() as i32);
            label.as_ptr()
        };
        DrawTextW(
            dc,
            text,
            -1,
            &mut rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        RestoreDC(dc, saved);
    }
}

// The only accepting path is a click on this dialog's actual confirmation
// control. Neither IDOK nor a default Enter command authorises an action.
fn decision(id: i32, from_button: bool) -> Option<isize> {
    match id {
        ACCEPT if from_button => Some(ACCEPT as isize),
        IDCANCEL | DISMISS | IDOK => Some(IDCANCEL as isize),
        _ => None,
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    if msg == WM_INITDIALOG {
        if lp == 0 || GetWindowLongPtrW(hwnd, GWLP_USERDATA) != 0 {
            EndDialog(hwnd, FAILED);
            return 0;
        }
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, lp);
        if (*(lp as *const Prompt)).init(hwnd).is_none() {
            EndDialog(hwnd, FAILED);
        }
        // init sets focus explicitly. Never let the manager choose another control.
        return 0;
    }
    let raw = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Prompt;
    if raw.is_null() {
        return 0;
    }
    let prompt = &*raw;
    match msg {
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORDLG | WM_CTLCOLORBTN => {
            let dc = wp as HDC;
            let body = lp != 0 && GetDlgCtrlID(lp as HWND) == MESSAGE;
            SetTextColor(
                dc,
                if body {
                    prompt.colors.secondary
                } else {
                    prompt.colors.text
                },
            );
            SetBkColor(dc, prompt.colors.card);
            return prompt.brush.0 as isize;
        }
        WM_DRAWITEM if lp != 0 && matches!(wp as i32, IDCANCEL | ACCEPT | DISMISS) => {
            prompt.button(&*(lp as *const DRAWITEMSTRUCT));
        }
        WM_COMMAND if (wp >> 16) as u32 == BN_CLICKED => {
            let id = (wp & 0xffff) as i32;
            let button = lp != 0 && lp as HWND == GetDlgItem(hwnd, ACCEPT);
            if let Some(result) = decision(id, button) {
                EndDialog(hwnd, result);
            }
        }
        WM_CLOSE => {
            EndDialog(hwnd, IDCANCEL as isize);
        }
        WM_NCDESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            return 0;
        }
        _ => return 0,
    }
    1
}

#[test]
fn confirmation_requires_its_own_button() {
    assert_eq!(decision(ACCEPT, true), Some(ACCEPT as isize));
    assert_eq!(decision(ACCEPT, false), None);
    for id in [IDOK, IDCANCEL, DISMISS, 0, MESSAGE] {
        assert_ne!(decision(id, false), Some(ACCEPT as isize));
        assert_ne!(decision(id, true), Some(ACCEPT as isize));
    }
    assert_eq!(
        show(null_mut(), true, Lang::Fr, "Title", "A\0B"),
        Some(false)
    );
}

#[test]
fn machine_key_copy_follows_application_language_and_action() {
    for (lang, restore, verb, accounts, backup) in [
        (
            Lang::Fr,
            false,
            "Retirer",
            "tous les comptes Windows",
            "sauvegarde",
        ),
        (
            Lang::Fr,
            true,
            "Restaurer",
            "tous les comptes Windows",
            "sauvegarde",
        ),
        (Lang::En, false, "Remove", "all Windows accounts", "backup"),
        (Lang::En, true, "Restore", "all Windows accounts", "backup"),
    ] {
        let (title, message, label) = key_prompt(lang, restore);
        assert!(title.starts_with(verb));
        assert!(message.contains(accounts));
        assert_eq!(message.contains(backup), !restore);
        assert_eq!(label, verb);
    }
}
