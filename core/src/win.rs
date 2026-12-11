//! Small Windows helpers: strings, the high-resolution clock, process facts, display refresh.

use std::sync::OnceLock;
use windows_sys::Win32::Foundation::LPARAM;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND, POINT};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{
    DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplayMonitors, EnumDisplaySettingsW, GetMonitorInfoW,
    HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFOEXW, MonitorFromPoint, ScreenToClient,
};
use windows_sys::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL,
    TOKEN_QUERY, TokenIntegrityLevel,
};
use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CWP_SKIPINVISIBLE, CWP_SKIPTRANSPARENT, ChildWindowFromPointEx, GW_HWNDNEXT, GWL_EXSTYLE,
    GWL_STYLE, GetClassNameW, GetLayeredWindowAttributes, GetTopWindow, GetWindow,
    GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    LWA_ALPHA, WS_EX_LAYERED, WS_EX_TRANSPARENT, WS_HSCROLL,
};
use windows_sys::core::BOOL;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn from_wide(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

fn qpc_freq() -> f64 {
    static F: OnceLock<f64> = OnceLock::new();
    *F.get_or_init(|| {
        let mut f = 0i64;
        unsafe { QueryPerformanceFrequency(&mut f) };
        f.max(1) as f64
    })
}

/// Seconds on the high-resolution clock.
pub fn now() -> f64 {
    let mut c = 0i64;
    unsafe { QueryPerformanceCounter(&mut c) };
    c as f64 / qpc_freq()
}

pub fn now_ms() -> u64 {
    (now() * 1000.0) as u64
}

/// Top-level window under a screen point, and its process id.
///
/// `WindowFromPoint` is not used on purpose: it sends WM_NCHITTEST to the app under the
/// cursor, so a busy or hung app would stall the mouse hook (and Windows then removes the
/// hook). This walks the z-order instead, using only calls that never message other apps.
pub fn root_window_at(pt: POINT) -> (HWND, u32) {
    unsafe {
        let mut h = GetTopWindow(std::ptr::null_mut());
        let mut guard = 0;
        while !h.is_null() && guard < 4096 {
            guard += 1;
            if hit(h, pt) {
                let mut pid = 0u32;
                GetWindowThreadProcessId(h, &mut pid);
                return (h, pid);
            }
            h = GetWindow(h, GW_HWNDNEXT);
        }
        (std::ptr::null_mut(), 0)
    }
}

/// Window class name ("" if it can't be read). Never messages the app.
pub(crate) fn class_name(h: HWND) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { GetClassNameW(h, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// The innermost window under `pt` inside `root` that has a standard horizontal scroll bar.
/// Like `root_window_at`, uses only calls that never message the app.
pub(crate) fn hscroll_window_at(root: HWND, pt: POINT) -> Option<HWND> {
    let mut found = None;
    let mut h = root;
    unsafe {
        for _ in 0..64 {
            if GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_HSCROLL != 0 {
                found = Some(h);
            }
            let mut p = pt;
            if ScreenToClient(h, &mut p) == 0 {
                break;
            }
            let child = ChildWindowFromPointEx(h, p, CWP_SKIPINVISIBLE | CWP_SKIPTRANSPARENT);
            if child.is_null() || child == h {
                break;
            }
            h = child;
        }
    }
    found
}

unsafe fn hit(h: HWND, pt: POINT) -> bool {
    unsafe {
        if IsWindowVisible(h) == 0 || IsIconic(h) != 0 {
            return false;
        }
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        if ex & WS_EX_TRANSPARENT != 0 {
            return false; // click-through overlays
        }
        if ex & WS_EX_LAYERED != 0 {
            let (mut key, mut alpha, mut flags) = (0u32, 0u8, 0u32);
            if GetLayeredWindowAttributes(h, &mut key, &mut alpha, &mut flags) != 0
                && flags & LWA_ALPHA != 0
                && alpha == 0
            {
                return false;
            }
        }
        let mut cloaked = 0u32;
        if DwmGetWindowAttribute(
            h,
            DWMWA_CLOAKED as u32,
            (&mut cloaked as *mut u32).cast(),
            4,
        ) == 0
            && cloaked != 0
        {
            return false; // other virtual desktops, suspended UWP apps
        }
        // The visible frame (GetWindowRect also counts the invisible resize borders).
        let mut r = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        let size = std::mem::size_of::<RECT>() as u32;
        if DwmGetWindowAttribute(
            h,
            DWMWA_EXTENDED_FRAME_BOUNDS as u32,
            (&mut r as *mut RECT).cast(),
            size,
        ) != 0
            && GetWindowRect(h, &mut r) == 0
        {
            return false;
        }
        pt.x >= r.left && pt.x < r.right && pt.y >= r.top && pt.y < r.bottom
    }
}

pub struct ProcessFacts {
    /// Full exe path, lower case ("" if it couldn't be read).
    pub path: String,
    /// UIPI would block input into it (higher integrity than Makhon), or it can't be inspected.
    pub blocked: bool,
}

fn integrity_of(process: HANDLE) -> Option<u32> {
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let mut buf = [0u8; 128];
        let mut len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenIntegrityLevel,
            buf.as_mut_ptr().cast(),
            buf.len() as u32,
            &mut len,
        );
        CloseHandle(token);
        if ok == 0 {
            return None;
        }
        let label = &*(buf.as_ptr() as *const TOKEN_MANDATORY_LABEL);
        let sid = label.Label.Sid;
        let count = *GetSidSubAuthorityCount(sid);
        if count == 0 {
            return None;
        }
        Some(*GetSidSubAuthority(sid, (count - 1) as u32))
    }
}

pub fn own_integrity() -> u32 {
    static IL: OnceLock<u32> = OnceLock::new();
    *IL.get_or_init(|| integrity_of(unsafe { GetCurrentProcess() }).unwrap_or(0x2000))
}

pub fn process_facts(pid: u32) -> ProcessFacts {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return ProcessFacts {
                path: String::new(),
                blocked: true,
            };
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let path =
            if QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len) != 0 {
                String::from_utf16_lossy(&buf[..len as usize]).to_lowercase()
            } else {
                String::new()
            };
        let blocked = match integrity_of(h) {
            Some(il) => il > own_integrity(),
            // Can't read its token: it's protected or elevated above us.
            None => true,
        };
        CloseHandle(h);
        ProcessFacts { path, blocked }
    }
}

pub fn process_path(pid: u32) -> Option<String> {
    let f = process_facts(pid);
    (!f.path.is_empty()).then_some(f.path)
}

/// Monitor containing `pt` (fast; no driver query).
pub fn monitor_at(pt: POINT) -> isize {
    unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) as isize }
}

/// Every monitor with its refresh period (s). Slow (asks the display driver): call it
/// from the main thread at startup and when displays change, never per frame.
pub fn measure_monitors() -> Vec<(isize, f64)> {
    unsafe extern "system" fn collect(mon: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        let list = unsafe { &mut *(data as *mut Vec<(isize, f64)>) };
        list.push((mon as isize, refresh_period_of(mon)));
        1
    }
    let mut list: Vec<(isize, f64)> = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(collect),
            &mut list as *mut _ as LPARAM,
        );
    }
    list
}

fn refresh_period_of(mon: HMONITOR) -> f64 {
    unsafe {
        let mut info: MONITORINFOEXW = std::mem::zeroed();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(mon, &mut info as *mut MONITORINFOEXW as *mut _) == 0 {
            return 1.0 / 60.0;
        }
        let mut dm: DEVMODEW = std::mem::zeroed();
        dm.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
        if EnumDisplaySettingsW(info.szDevice.as_ptr(), ENUM_CURRENT_SETTINGS, &mut dm) == 0 {
            return 1.0 / 60.0;
        }
        let hz = dm.dmDisplayFrequency;
        if hz <= 1 {
            1.0 / 60.0
        } else {
            1.0 / (hz as f64).clamp(24.0, 1000.0)
        }
    }
}

/// Win32 popup menus (the tray menu) are drawn light even in dark mode unless the process
/// opts in. The switch is uxtheme's SetPreferredAppMode (ordinal 135, Windows 10 1903+;
/// File Explorer and Notepad use it). With "allow dark" the menu follows the Windows app
/// mode. If the export isn't there the menu simply stays light.
pub fn allow_dark_menus() {
    use windows_sys::Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    };
    unsafe {
        let uxtheme = LoadLibraryExW(
            wide("uxtheme.dll").as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        if uxtheme.is_null() {
            return;
        }
        if let Some(f) = GetProcAddress(uxtheme, std::ptr::without_provenance(135)) {
            let set_preferred_app_mode: unsafe extern "system" fn(i32) -> i32 =
                std::mem::transmute(f);
            set_preferred_app_mode(1); // AllowDark: follow the system
        }
        refresh_menu_theme_with(uxtheme);
    }
}

/// Re-read light/dark for menus after the user switches Windows' mode.
pub fn refresh_menu_theme() {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    unsafe {
        let uxtheme = GetModuleHandleW(wide("uxtheme.dll").as_ptr());
        if !uxtheme.is_null() {
            refresh_menu_theme_with(uxtheme);
        }
    }
}

unsafe fn refresh_menu_theme_with(uxtheme: windows_sys::Win32::Foundation::HMODULE) {
    use windows_sys::Win32::System::LibraryLoader::GetProcAddress;
    unsafe {
        if let Some(f) = GetProcAddress(uxtheme, std::ptr::without_provenance(136)) {
            let flush_menu_themes: unsafe extern "system" fn() = std::mem::transmute(f);
            flush_menu_themes();
        }
    }
}

/// An app's own name from its version resource ("Google Chrome" for chrome.exe), or the
/// file name tidied up ("Notepad") if it has none.
pub fn app_display_name(path: &str) -> String {
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
    };
    let fallback = || {
        let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
        let stem = file
            .len()
            .checked_sub(4)
            .filter(|&i| file[i..].eq_ignore_ascii_case(".exe"))
            .map_or(file, |i| &file[..i]);
        let mut c = stem.chars();
        c.next()
            .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
            .unwrap_or_default()
    };
    let wpath = wide(path);
    unsafe {
        let size = GetFileVersionInfoSizeW(wpath.as_ptr(), std::ptr::null_mut());
        if size == 0 {
            return fallback();
        }
        let mut data = vec![0u8; size as usize];
        if GetFileVersionInfoW(wpath.as_ptr(), 0, size, data.as_mut_ptr().cast()) == 0 {
            return fallback();
        }
        // First language/code page listed, then that block's FileDescription.
        let mut ptr: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut len = 0u32;
        let mut block = r"\StringFileInfo\040904B0\FileDescription".to_string();
        if VerQueryValueW(
            data.as_ptr().cast(),
            wide(r"\VarFileInfo\Translation").as_ptr(),
            &mut ptr,
            &mut len,
        ) != 0
            && len >= 4
        {
            let lang = *(ptr as *const u16);
            let cp = *(ptr as *const u16).add(1);
            block = format!(r"\StringFileInfo\{lang:04X}{cp:04X}\FileDescription");
        }
        if VerQueryValueW(
            data.as_ptr().cast(),
            wide(&block).as_ptr(),
            &mut ptr,
            &mut len,
        ) != 0
            && len > 1
        {
            let text = std::slice::from_raw_parts(ptr as *const u16, len as usize);
            let name = from_wide(text).trim().to_string();
            if !name.is_empty() && name.len() <= 60 {
                return name;
            }
        }
        fallback()
    }
}
