//! The small note that shows for a moment after a shortcut: "Glide", "Off in Chrome".
//! A click-through, never-focused popup near the bottom of the screen the pointer is on,
//! drawn with GDI in the Windows light or dark colours, fading in and out. Main thread only.

use std::cell::RefCell;

use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, CreateSolidBrush,
    DEFAULT_CHARSET, DEFAULT_PITCH, DeleteObject, EndPaint, FW_NORMAL, FillRect, GetDC,
    GetMonitorInfoW, GetTextExtentPoint32W, HFONT, HGDIOBJ, InvalidateRect,
    MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, OUT_DEFAULT_PRECIS, PAINTSTRUCT,
    ReleaseDC, SelectObject, SetBkMode, SetTextColor, TRANSPARENT, TextOutW,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Shell::{QUERY_USER_NOTIFICATION_STATE, SHQueryUserNotificationState};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::win::wide;

const CLASS: &str = "Makhon.Note";
const TIMER_FADE: usize = 1;
const FRAME_MS: u32 = 16;
const FADE_IN: f64 = 0.10;
const HOLD: f64 = 1.20;
const FADE_OUT: f64 = 0.30;
/// Makhon butter, the accent bar on the left.
const BUTTER: COLORREF = rgb(0xF6, 0xB6, 0x38);

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    r as u32 | (g as u32) << 8 | (b as u32) << 16
}

struct Note {
    hwnd: HWND,
    title: Vec<u16>,
    detail: Vec<u16>,
    title_font: HFONT,
    detail_font: HFONT,
    scale: f64,
    dark: bool,
    shown_at: f64,
}

thread_local! {
    static NOTE: RefCell<Option<Note>> = const { RefCell::new(None) };
}

/// Show `title` (large) over `detail` (small) for a moment. Replaces a note already showing.
pub fn show(title: &str, detail: &str) {
    // Over an exclusive-fullscreen game a topmost window can knock it out of fullscreen.
    let mut state: QUERY_USER_NOTIFICATION_STATE = 0;
    if unsafe { SHQueryUserNotificationState(&mut state) } == 0 && state == 3 {
        return;
    }
    let Some(hwnd) = window() else { return };
    let mut pt = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut pt) };
    let (work, scale) = monitor_at(pt);
    let px = |dip: f64| (dip * scale).round() as i32;

    // Update the note, then move the window once the state isn't borrowed (window calls can
    // paint synchronously, and painting reads the state).
    let placed = NOTE.with(|n| {
        let mut n = n.borrow_mut();
        let note = n.get_or_insert_with(|| Note {
            hwnd,
            title: Vec::new(),
            detail: Vec::new(),
            title_font: std::ptr::null_mut(),
            detail_font: std::ptr::null_mut(),
            scale: 0.0,
            dark: false,
            shown_at: 0.0,
        });
        note.title = title.encode_utf16().collect();
        note.detail = detail.encode_utf16().collect();
        note.dark = apps_use_dark_mode();
        if note.scale != scale {
            unsafe {
                DeleteObject(note.title_font as HGDIOBJ);
                DeleteObject(note.detail_font as HGDIOBJ);
            }
            note.title_font = font(px(14.0), FW_NORMAL as i32, "Segoe UI Variable Text");
            note.detail_font = font(px(12.0), FW_NORMAL as i32, "Segoe UI Variable Text");
            note.scale = scale;
        }

        // Size to the text.
        let (tw, _) = text_size(hwnd, note.title_font, &note.title);
        let (dw, _) = text_size(hwnd, note.detail_font, &note.detail);
        let w = (tw.max(dw) + px(24.0 + 16.0)).max(px(120.0));
        let h = if note.detail.is_empty() {
            px(34.0)
        } else {
            px(48.0)
        };
        let x = (work.left + work.right - w) / 2;
        let y = work.bottom - h - px(48.0);
        let first = note.shown_at == 0.0;
        // Already showing: restart the hold without fading in again.
        note.shown_at = crate::win::now() - if first { 0.0 } else { FADE_IN };
        let border = if note.dark {
            rgb(0x45, 0x45, 0x45)
        } else {
            rgb(0xDE, 0xDE, 0xDE)
        };
        (x, y, w, h, border, first)
    });
    let (x, y, w, h, border, first) = placed;
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR as u32,
            (&border as *const COLORREF).cast(),
            4,
        );
        if first {
            SetLayeredWindowAttributes(hwnd, 0, 0, LWA_ALPHA);
        }
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            x,
            y,
            w,
            h,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        InvalidateRect(hwnd, std::ptr::null(), 1);
        SetTimer(hwnd, TIMER_FADE, FRAME_MS, None);
    }
}

fn window() -> Option<HWND> {
    if let Some(h) = NOTE.with(|n| n.borrow().as_ref().map(|n| n.hwnd)) {
        return Some(h);
    }
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        let class = wide(CLASS);
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: module,
            lpszClassName: class.as_ptr(),
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            ..std::mem::zeroed()
        };
        RegisterClassExW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class.as_ptr(),
            wide("Makhon").as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            module,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return None;
        }
        let round: i32 = 2; // DWMWCP_ROUND (Windows 11; ignored before)
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&round as *const i32).cast(),
            4,
        );
        Some(hwnd)
    }
}

fn monitor_at(pt: POINT) -> (RECT, f64) {
    unsafe {
        let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(mon, &mut mi);
        let (mut dx, mut dy) = (96u32, 96u32);
        GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        (mi.rcWork, dx.max(96) as f64 / 96.0)
    }
}

/// Windows "Choose your app mode": dark unless AppsUseLightTheme is 1.
/// The "App theme" chosen in settings (`appearance.txt`), else the Windows app theme.
fn apps_use_dark_mode() -> bool {
    match std::fs::read_to_string(crate::settings::config_dir().join("appearance.txt")) {
        Ok(s) if s.trim().eq_ignore_ascii_case("dark") => return true,
        Ok(s) if s.trim().eq_ignore_ascii_case("light") => return false,
        _ => {}
    }
    let mut value: u32 = 1;
    let mut size = 4u32;
    let ok = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").as_ptr(),
            wide("AppsUseLightTheme").as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut value as *mut u32).cast(),
            &mut size,
        )
    } == 0;
    ok && value == 0
}

fn font(px: i32, weight: i32, face: &str) -> HFONT {
    let face = wide(face);
    unsafe {
        CreateFontW(
            -px,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            CLEARTYPE_QUALITY as u32,
            DEFAULT_PITCH as u32,
            face.as_ptr(),
        )
    }
}

fn text_size(hwnd: HWND, font: HFONT, text: &[u16]) -> (i32, i32) {
    if text.is_empty() {
        return (0, 0);
    }
    unsafe {
        let dc = GetDC(hwnd);
        let old = SelectObject(dc, font as HGDIOBJ);
        let mut size = SIZE { cx: 0, cy: 0 };
        GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32, &mut size);
        SelectObject(dc, old);
        ReleaseDC(hwnd, dc);
        (size.cx, size.cy)
    }
}

fn paint(hwnd: HWND) {
    NOTE.with(|n| {
        let n = n.borrow();
        let Some(note) = n.as_ref() else { return };
        let px = |dip: f64| (dip * note.scale).round() as i32;
        unsafe {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(hwnd, &mut ps);
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            let (bg, fg, sub) = if note.dark {
                (
                    rgb(0x2C, 0x2C, 0x2C),
                    rgb(0xFF, 0xFF, 0xFF),
                    rgb(0xC5, 0xC5, 0xC5),
                )
            } else {
                (
                    rgb(0xF9, 0xF9, 0xF9),
                    rgb(0x1A, 0x1A, 0x1A),
                    rgb(0x5F, 0x5F, 0x5F),
                )
            };
            let brush = CreateSolidBrush(bg);
            FillRect(dc, &rc, brush);
            DeleteObject(brush as HGDIOBJ);

            // Butter accent bar.
            let bar_h = rc.bottom - px(22.0);
            let bar = RECT {
                left: px(12.0),
                top: (rc.bottom - bar_h) / 2,
                right: px(15.0),
                bottom: (rc.bottom + bar_h) / 2,
            };
            let brush = CreateSolidBrush(BUTTER);
            FillRect(dc, &bar, brush);
            DeleteObject(brush as HGDIOBJ);

            SetBkMode(dc, TRANSPARENT as i32);
            let left = px(24.0);
            let old = SelectObject(dc, note.title_font as HGDIOBJ);
            let (_, th) = text_size(hwnd, note.title_font, &note.title);
            let (_, dh) = text_size(hwnd, note.detail_font, &note.detail);
            let gap = px(1.0);
            let total = th + if note.detail.is_empty() { 0 } else { gap + dh };
            let top = (rc.bottom - total) / 2;
            SetTextColor(dc, fg);
            TextOutW(dc, left, top, note.title.as_ptr(), note.title.len() as i32);
            if !note.detail.is_empty() {
                SelectObject(dc, note.detail_font as HGDIOBJ);
                SetTextColor(dc, sub);
                TextOutW(
                    dc,
                    left,
                    top + th + gap,
                    note.detail.as_ptr(),
                    note.detail.len() as i32,
                );
            }
            SelectObject(dc, old);
            EndPaint(hwnd, &ps);
        }
    });
}

fn fade(hwnd: HWND) {
    NOTE.with(|n| {
        let mut n = n.borrow_mut();
        let Some(note) = n.as_mut() else { return };
        let t = crate::win::now() - note.shown_at;
        let alpha = if t < FADE_IN {
            t / FADE_IN
        } else if t < FADE_IN + HOLD {
            1.0
        } else {
            1.0 - (t - FADE_IN - HOLD) / FADE_OUT
        };
        unsafe {
            if alpha <= 0.0 {
                KillTimer(hwnd, TIMER_FADE);
                ShowWindow(hwnd, SW_HIDE);
                note.shown_at = 0.0;
            } else {
                SetLayeredWindowAttributes(hwnd, 0, (alpha.min(1.0) * 255.0) as u8, LWA_ALPHA);
            }
        }
    });
}

unsafe extern "system" fn wndproc(hwnd: HWND, m: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match m {
        WM_PAINT => {
            paint(hwnd);
            0
        }
        WM_TIMER if wparam == TIMER_FADE => {
            fade(hwnd);
            0
        }
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        _ => unsafe { DefWindowProcW(hwnd, m, wparam, lparam) },
    }
}
