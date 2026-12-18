//! The main thread: a hidden window that owns the tray icon, Raw Input (device attribution
//! and the hook watchdog), the global shortcuts, settings reloads, start-with-Windows and the
//! state file the settings app reads.

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::SystemTime;

use serde::Serialize;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW,
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey, UnregisterHotKey,
};
use windows_sys::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT,
    RIDEV_DEVNOTIFY, RIDEV_INPUTSINK, RIM_TYPEMOUSE, RegisterRawInputDevices,
};
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_RESPECT_QUIET_TIME, NIIF_USER,
    NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NIN_BALLOONUSERCLICK, NIN_SELECT,
    NOTIFYICON_VERSION_4, NOTIFYICONDATAW, QUERY_USER_NOTIFICATION_STATE,
    SHQueryUserNotificationState, Shell_NotifyIconW, ShellExecuteW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::devices::{self, Device};
use crate::hook::WM_REHOOK;
use crate::osd;
use crate::settings::{self, AppRule, Settings};
use crate::shared::{self, CORE_WINDOW_CLASS, STATS, msg};
use crate::update;
use crate::win::{self, wide};

const WM_TRAY: u32 = WM_APP + 1;
const TIMER_POLL: usize = 1; // settings file + fullscreen, 500 ms
const TIMER_WATCHDOG: usize = 2; // hook health, 2 s
const TIMER_STATE: usize = 3; // state.json, 1 s
const TIMER_UPDATE: usize = 4; // updates (update.rs), 1 min
/// Global shortcuts: (id, name in state.json).
const HOTKEY_PAUSE: i32 = 1;
const HOTKEY_APP: i32 = 2;
const HOTKEY_FEEL: i32 = 3;
const HOTKEYS: [(i32, &str); 3] = [
    (HOTKEY_PAUSE, "pause"),
    (HOTKEY_APP, "app"),
    (HOTKEY_FEEL, "feel"),
];

const CMD_SETTINGS: usize = 10;
const CMD_PAUSE: usize = 11;
const CMD_APP_OFF: usize = 12;
const CMD_QUIT: usize = 13;
const CMD_UPDATE: usize = 14;

const RI_MOUSE_WHEEL: u16 = 0x0400;
const RI_MOUSE_HWHEEL: u16 = 0x0800;

struct App {
    hwnd: HWND,
    taskbar_created: u32,
    icon_shown: bool,
    settings_mtime: Option<SystemTime>,
    devices: Vec<Device>,
    /// Registered shortcuts, in `HOTKEYS` order, and the ones another app already has.
    hotkeys: [String; 3],
    hotkeys_taken: Vec<&'static str>,
    last_hook_count: u64,
    last_raw_count: u64,
    state_dirty: bool,
    last_state: String,
    updates: update::Ticker,
    /// Just updated: say so once the user is back.
    updated: bool,
}

static mut APP: Option<App> = None;

#[allow(static_mut_refs)]
fn app() -> &'static mut App {
    // Only touched from the main thread's window procedure.
    unsafe { APP.as_mut().expect("app state") }
}

fn settings_mtime() -> Option<SystemTime> {
    std::fs::metadata(settings::settings_path())
        .and_then(|m| m.modified())
        .ok()
}

// ---- settings ---------------------------------------------------------------------------

fn apply_settings(s: Settings) {
    let launch = s.launch_at_login;
    let show_icon = s.show_tray_icon;
    let hotkeys = [
        s.pause_hotkey.clone(),
        s.toggle_app_hotkey.clone(),
        s.next_feel_hotkey.clone(),
    ];
    if !s.enabled {
        shared::RESET.store(true, Ordering::Release); // paused: stop any glide now
    }
    shared::publish_settings(s);
    set_autostart(launch);
    rebuild_device_rules();
    let a = app();
    if hotkeys != a.hotkeys {
        a.hotkeys_taken = register_hotkeys(a.hwnd, &hotkeys);
        a.hotkeys = hotkeys;
    }
    sync_icon(show_icon);
    a.state_dirty = true;
}

/// Re-read the file. If it's mid-write or broken, keep the current settings; the next poll
/// (the modification time still differs) tries again.
fn reload_settings() {
    let mtime = settings_mtime();
    let Some(s) = settings::try_read() else {
        crate::log::write("settings file unreadable; keeping current settings");
        return;
    };
    app().settings_mtime = mtime;
    apply_settings(s);
    crate::log::write("settings reloaded");
}

/// Change the settings file from the tray (pause, turn an app off).
fn edit_settings(f: impl FnOnce(&mut Settings)) {
    let mut s = shared::settings().load().settings.clone();
    f(&mut s);
    settings::save(&s);
    app().settings_mtime = settings_mtime();
    apply_settings(s);
}

fn toggle_pause() {
    edit_settings(|s| s.enabled = !s.enabled);
}

/// The pause shortcut: toggle, and say so on screen.
fn toggle_pause_with_note() {
    toggle_pause();
    if shared::settings().load().settings.enabled {
        osd::show("Smoothing on", "");
    } else {
        osd::show("Smoothing paused", "");
    }
}

/// Exe path of the app that owns the foreground window. When that's Makhon's own settings
/// window (or nothing), the app scrolled last.
fn app_in_front() -> Option<String> {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut pid) };
    let path = (pid != 0).then(|| win::process_path(pid)).flatten();
    match path {
        Some(p) if !settings::file_name(&p).eq_ignore_ascii_case("Makhon.Settings.exe") => Some(p),
        _ => {
            let last = shared::LAST_PID.load(Ordering::Relaxed);
            (last != 0).then(|| win::process_path(last)).flatten()
        }
    }
}

/// Turn Makhon off for an app, or back on if it's off there. Returns true if now on.
fn toggle_app(path: &str) -> bool {
    let exe = settings::file_name(path);
    let mut now_on = false;
    edit_settings(|s| {
        let rule = s.apps.iter().position(|r| {
            r.exe.eq_ignore_ascii_case(&exe) || r.exe.replace('/', "\\").eq_ignore_ascii_case(path)
        });
        match rule {
            Some(i) if s.apps[i].enabled => s.apps[i].enabled = false,
            Some(i) => {
                now_on = true;
                // A rule that only turned the app off goes away; one with its own feel stays.
                if s.apps[i].overrides.is_empty() {
                    s.apps.remove(i);
                } else {
                    s.apps[i].enabled = true;
                }
            }
            None => s.apps.push(AppRule {
                exe: exe.clone(),
                name: win::app_display_name(path),
                enabled: false,
                ..Default::default()
            }),
        }
    });
    now_on
}

/// The "turn off for the app in front" shortcut.
fn toggle_app_in_front() {
    let Some(path) = app_in_front() else {
        osd::show("No app to turn off", "Click an app first");
        return;
    };
    let name = win::app_display_name(&path);
    if toggle_app(&path) {
        osd::show(&format!("On in {name}"), "");
    } else {
        osd::show(&format!("Off in {name}"), "");
    }
}

/// Tray: "Turn off for <the app scrolled last>".
fn turn_off_last_app() {
    let pid = shared::LAST_PID.load(Ordering::Relaxed);
    let Some(path) = (pid != 0).then(|| win::process_path(pid)).flatten() else {
        return;
    };
    let on = settings::Compiled::new(shared::settings().load().settings.clone())
        .policy_for(&path)
        .enabled;
    if on {
        toggle_app(&path);
    }
}

/// The feel shortcut: Snappy -> Balanced -> Glide (-> custom).
fn next_feel() {
    let mut label = "";
    edit_settings(|s| label = s.next_feel());
    osd::show(label, "Scroll feel");
}

// ---- start with Windows -----------------------------------------------------------------

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE: &str = "Makhon";

fn set_autostart(on: bool) {
    // Test runs must never touch the real login entry. In the Store package the settings app
    // owns the startup task instead (see package.rs).
    if crate::package::is_packaged()
        || shared::ACCEPT_INJECTED.load(Ordering::Relaxed)
        || std::env::var_os("MAKHON_CONFIG_DIR").is_some()
    {
        return;
    }
    unsafe {
        let mut key: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            wide(RUN_KEY).as_ptr(),
            0,
            KEY_SET_VALUE | KEY_READ,
            &mut key,
        ) != 0
        {
            return;
        }
        let name = wide(RUN_VALUE);
        if on {
            if let Ok(exe) = std::env::current_exe() {
                let value = wide(&format!("\"{}\" --background", exe.display()));
                RegSetValueExW(
                    key,
                    name.as_ptr(),
                    0,
                    REG_SZ,
                    value.as_ptr().cast(),
                    (value.len() * 2) as u32,
                );
            }
        } else if RegQueryValueExW(
            key,
            name.as_ptr(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        ) == 0
        {
            RegDeleteValueW(key, name.as_ptr());
        }
        RegCloseKey(key);
    }
}

// ---- pause hotkey -----------------------------------------------------------------------

/// "Ctrl+Alt+S" -> (modifiers, virtual key)
pub fn parse_hotkey(s: &str) -> Option<(u32, u32)> {
    let mut mods = 0u32;
    let mut key = None;
    for part in s.split('+').map(|p| p.trim().to_ascii_lowercase()) {
        match part.as_str() {
            "ctrl" | "control" => mods |= MOD_CONTROL,
            "alt" => mods |= MOD_ALT,
            "shift" => mods |= MOD_SHIFT,
            "win" | "windows" => mods |= MOD_WIN,
            p if p.len() == 1 && p.chars().all(|c| c.is_ascii_alphanumeric()) => {
                key = Some(p.to_ascii_uppercase().as_bytes()[0] as u32)
            }
            p if p.starts_with('f') && p.len() <= 3 => {
                let n: u32 = p[1..].parse().ok()?;
                if !(1..=24).contains(&n) {
                    return None;
                }
                key = Some(0x70 + n - 1);
            }
            "" => {}
            _ => return None,
        }
    }
    (mods != 0).then_some(())?;
    key.map(|k| (mods, k))
}

/// (Re)register every shortcut together, so swapping two never collides with itself.
/// Returns the names of the ones Windows refused (another app, or Windows, has them).
fn register_hotkeys(hwnd: HWND, keys: &[String; 3]) -> Vec<&'static str> {
    let mut taken = Vec::new();
    unsafe {
        for (id, _) in HOTKEYS {
            UnregisterHotKey(hwnd, id);
        }
        for ((id, name), s) in HOTKEYS.iter().zip(keys) {
            if let Some((mods, vk)) = parse_hotkey(s)
                && RegisterHotKey(hwnd, *id, mods | MOD_NOREPEAT, vk) == 0
            {
                crate::log::write(&format!("shortcut {s} ({name}) is taken"));
                taken.push(*name);
            }
        }
    }
    taken
}

// ---- tray icon --------------------------------------------------------------------------

fn icon_data(hwnd: HWND) -> NOTIFYICONDATAW {
    let enabled = shared::settings().load().settings.enabled;
    let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
    nid.uCallbackMessage = WM_TRAY;
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        let id = if enabled { 1 } else { 2 };
        nid.hIcon = LoadImageW(
            module,
            std::ptr::without_provenance(id),
            IMAGE_ICON,
            0,
            0,
            LR_DEFAULTSIZE | LR_SHARED,
        ) as HICON;
    }
    let tip = if enabled {
        "Makhon \u{00B7} smooth scrolling on"
    } else {
        "Makhon \u{00B7} paused"
    };
    for (i, c) in tip.encode_utf16().take(nid.szTip.len() - 1).enumerate() {
        nid.szTip[i] = c;
    }
    nid
}

fn sync_icon(show: bool) {
    let a = app();
    let mut nid = icon_data(a.hwnd);
    unsafe {
        if show && !a.icon_shown {
            if Shell_NotifyIconW(NIM_ADD, &nid) != 0 {
                nid.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                Shell_NotifyIconW(NIM_SETVERSION, &nid);
                a.icon_shown = true;
            }
        } else if show {
            Shell_NotifyIconW(NIM_MODIFY, &nid);
        } else if a.icon_shown {
            Shell_NotifyIconW(NIM_DELETE, &nid);
            a.icon_shown = false;
        }
    }
}

fn show_menu(hwnd: HWND, x: i32, y: i32) {
    let s = shared::settings().load();
    let last_app = {
        let pid = shared::LAST_PID.load(Ordering::Relaxed);
        (pid != 0)
            .then(|| win::process_path(pid))
            .flatten()
            .map(|p| win::app_display_name(&p))
    };
    unsafe {
        let menu = CreatePopupMenu();
        AppendMenuW(
            menu,
            MF_STRING,
            CMD_SETTINGS,
            wide("Open Makhon settings").as_ptr(),
        );
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        let pause_flags = if s.settings.enabled {
            MF_STRING
        } else {
            MF_STRING | MF_CHECKED
        };
        AppendMenuW(
            menu,
            pause_flags,
            CMD_PAUSE,
            wide("Pause smoothing").as_ptr(),
        );
        if let Some(name) = last_app {
            AppendMenuW(
                menu,
                MF_STRING,
                CMD_APP_OFF,
                wide(&format!("Turn off for {name}")).as_ptr(),
            );
        }
        if let Some(version) = &app().updates.offer {
            AppendMenuW(
                menu,
                MF_STRING,
                CMD_UPDATE,
                wide(&format!("Update to {version}\u{2026}")).as_ptr(),
            );
        }
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(menu, MF_STRING, CMD_QUIT, wide("Quit Makhon").as_ptr());
        SetMenuDefaultItem(menu, CMD_SETTINGS as u32, 0);
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenuEx(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
            x,
            y,
            hwnd,
            std::ptr::null(),
        );
        DestroyMenu(menu);
        match cmd as usize {
            CMD_SETTINGS => open_settings(),
            CMD_PAUSE => toggle_pause(),
            CMD_APP_OFF => turn_off_last_app(),
            CMD_UPDATE => open_settings_at("settings"),
            CMD_QUIT => {
                DestroyWindow(hwnd);
            }
            _ => {}
        }
    }
}

// ---- settings app -----------------------------------------------------------------------

fn settings_exe() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    [
        dir.join("Makhon.Settings.exe"),
        dir.join("settings").join("Makhon.Settings.exe"),
    ]
    .into_iter()
    .find(|p| p.exists())
}

pub fn open_settings() {
    open_settings_at("");
}

/// Open the settings window on one of its pages ("" = wherever it opens by itself).
fn open_settings_at(page: &str) {
    let args = if page.is_empty() {
        String::new()
    } else {
        format!("--page {page}")
    };
    match settings_exe() {
        Some(exe) => unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                wide("open").as_ptr(),
                wide(&exe.to_string_lossy()).as_ptr(),
                wide(&args).as_ptr(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            );
        },
        None => unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                wide("Makhon's settings app (Makhon.Settings.exe) wasn't found next to makhon.exe. Reinstall Makhon to get it back.").as_ptr(),
                wide("Makhon").as_ptr(),
                MB_ICONWARNING,
            );
        },
    }
}

// ---- Raw Input --------------------------------------------------------------------------

fn register_raw_input(hwnd: HWND) {
    let rid = RAWINPUTDEVICE {
        usUsagePage: 0x01,
        usUsage: 0x02,
        dwFlags: RIDEV_INPUTSINK | RIDEV_DEVNOTIFY,
        hwndTarget: hwnd,
    };
    unsafe {
        if RegisterRawInputDevices(&rid, 1, std::mem::size_of::<RAWINPUTDEVICE>() as u32) == 0 {
            crate::log::write("raw input registration failed");
        }
    }
}

fn on_raw_input(lparam: LPARAM) {
    unsafe {
        let mut raw: RAWINPUT = std::mem::zeroed();
        let mut size = std::mem::size_of::<RAWINPUT>() as u32;
        let n = GetRawInputData(
            lparam as HRAWINPUT,
            RID_INPUT,
            (&mut raw as *mut RAWINPUT).cast(),
            &mut size,
            std::mem::size_of::<RAWINPUTHEADER>() as u32,
        );
        if n == u32::MAX || raw.header.dwType != RIM_TYPEMOUSE {
            return;
        }
        let flags = raw.data.mouse.Anonymous.Anonymous.usButtonFlags;
        if flags & (RI_MOUSE_WHEEL | RI_MOUSE_HWHEEL) == 0 {
            return;
        }
        let dev = raw.header.hDevice as isize;
        shared::LAST_RAW_WHEEL_DEVICE.store(dev, Ordering::Relaxed);
        shared::LAST_RAW_WHEEL_MS.store(win::now_ms(), Ordering::Relaxed);
        STATS.raw_wheel.fetch_add(1, Ordering::Relaxed);
        if dev != 0 {
            let a = app();
            if let Some(d) = a.devices.iter_mut().find(|d| d.handle == dev)
                && !d.wheel_seen
            {
                d.wheel_seen = true;
                a.state_dirty = true;
            }
        }
    }
}

fn refresh_devices() {
    let a = app();
    let seen: Vec<String> = a
        .devices
        .iter()
        .filter(|d| d.wheel_seen)
        .map(|d| d.id.clone())
        .collect();
    a.devices = devices::enumerate();
    for d in &mut a.devices {
        d.wheel_seen = seen.contains(&d.id);
    }
    a.state_dirty = true;
    rebuild_device_rules();
}

fn rebuild_device_rules() {
    let cfg = shared::settings().load();
    let map = app()
        .devices
        .iter()
        .filter_map(|d| cfg.devices.get(&d.id).map(|&rule| (d.handle, rule)))
        .collect();
    shared::device_rules().store(std::sync::Arc::new(map));
}

// ---- periodic work ----------------------------------------------------------------------

fn poll() {
    let a = app();
    let m = settings_mtime();
    if m.is_some() && m != a.settings_mtime {
        reload_settings();
    }
    // Fullscreen games / presentations (QUNS_BUSY = 2, D3D fullscreen = 3, presentation = 4).
    let mut state: QUERY_USER_NOTIFICATION_STATE = 0;
    let busy = unsafe { SHQueryUserNotificationState(&mut state) } == 0 && (2..=4).contains(&state);
    let pid = if busy {
        unsafe {
            let fg = GetForegroundWindow();
            let mut pid = 0u32;
            GetWindowThreadProcessId(fg, &mut pid);
            pid
        }
    } else {
        0
    };
    shared::FULLSCREEN_PID.store(pid, Ordering::Relaxed);
    if a.updated && update::idle_seconds() < 3 && !busy {
        a.updated = false;
        osd::show(
            "Makhon was updated",
            &format!("Now version {}", update::VERSION),
        );
    }
}

/// Once a minute. With updates off (the default) this only reads one setting. The engine never
/// goes online itself: it starts `makhon.exe --update` (update.rs) when there's something to do.
fn update_tick() {
    let a = app();
    update::clean_up();
    let cfg = shared::settings().load();
    let mode = cfg.settings.updates.as_str();
    if !update::is_on(mode) {
        a.updates.offer = None;
        return;
    }
    let status = update::read_status();
    let todo = a.updates.minute(&update::Now {
        mode,
        origin: update::origin(),
        status: &status,
        unix: update::unix_now(),
        away: update::idle_seconds() >= 60 && shared::FULLSCREEN_PID.load(Ordering::Relaxed) == 0,
        settings_open: status.status == "ready" && update::own_settings_open(),
        told: &update::told(),
    });
    if let Some(args) = todo.run {
        update::spawn(args);
    }
    if let Some(version) = todo.tell {
        update::set_told(&version);
        tell_about_update(&version);
    }
}

/// A Windows notification (it waits in the notification centre); without a tray icon there
/// can't be one, so the on-screen note instead.
fn tell_about_update(version: &str) {
    let title = format!("Makhon {version} is available");
    let a = app();
    if !a.icon_shown {
        osd::show(&title, "Open Makhon's settings to get it");
        return;
    }
    let mut nid = icon_data(a.hwnd);
    nid.uFlags |= NIF_INFO;
    nid.dwInfoFlags = NIIF_USER | NIIF_RESPECT_QUIET_TIME;
    let put = |to: &mut [u16], text: &str| {
        let last = to.len() - 1;
        for (slot, c) in to[..last].iter_mut().zip(text.encode_utf16()) {
            *slot = c;
        }
    };
    let (mut head, mut body) = (nid.szInfoTitle, nid.szInfo);
    put(&mut head, &title);
    put(&mut body, "Click to open Makhon's settings and get it.");
    nid.szInfoTitle = head;
    nid.szInfo = body;
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) };
}

/// Windows silently removes a low-level hook that stalls. If Raw Input keeps seeing wheel
/// input while the hook sees none, reinstall it.
fn watchdog() {
    let a = app();
    let hook = STATS.hook_wheel.load(Ordering::Relaxed);
    let raw = STATS.raw_wheel.load(Ordering::Relaxed);
    let (dh, dr) = (hook - a.last_hook_count, raw - a.last_raw_count);
    a.last_hook_count = hook;
    a.last_raw_count = raw;
    if dr >= 3 && dh == 0 {
        rehook();
    }
}

fn rehook() {
    let tid = shared::HOOK_THREAD_ID.load(Ordering::SeqCst);
    if tid != 0 {
        unsafe { PostThreadMessageW(tid, WM_REHOOK, 0, 0) };
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StateDevice<'a> {
    id: &'a str,
    name: &'a str,
    wheel_seen: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StateApp {
    exe: String,
    path: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StateFile<'a> {
    version: u32,
    core_version: &'static str,
    pid: u32,
    enabled: bool,
    devices: Vec<StateDevice<'a>>,
    recent_apps: Vec<StateApp>,
    /// Shortcuts that couldn't be registered: "pause", "app", "feel".
    hotkeys_taken: &'a [&'static str],
    stats: serde_json::Value,
}

fn write_state(force: bool) {
    let a = app();
    let recent: Vec<StateApp> = shared::RECENT_APPS
        .lock()
        .map(|r| {
            r.iter()
                .filter(|p| !p.is_empty())
                .map(|p| StateApp {
                    exe: settings::file_name(p),
                    path: p.clone(),
                })
                .collect()
        })
        .unwrap_or_default();
    let st = |c: &std::sync::atomic::AtomicU64| c.load(Ordering::Relaxed);
    let state = StateFile {
        version: 1,
        core_version: env!("CARGO_PKG_VERSION"),
        pid: std::process::id(),
        enabled: shared::settings().load().settings.enabled,
        devices: a
            .devices
            .iter()
            .map(|d| StateDevice {
                id: &d.id,
                name: &d.name,
                wheel_seen: d.wheel_seen,
            })
            .collect(),
        recent_apps: recent,
        hotkeys_taken: &a.hotkeys_taken,
        stats: serde_json::json!({
            "smoothed": st(&STATS.smoothed),
            "passedThrough": st(&STATS.passed),
            "frames": st(&STATS.frames),
            "lateFrames": st(&STATS.late_frames),
            "worstLateUs": st(&STATS.worst_late_us),
            "queueFull": st(&STATS.queue_full),
            "hookReinstalls": st(&STATS.hook_reinstalls),
        }),
    };
    let Ok(text) = serde_json::to_string_pretty(&state) else {
        return;
    };
    if !force && !a.state_dirty && text == a.last_state {
        return;
    }
    let dir = settings::state_dir();
    let _ = std::fs::create_dir_all(&dir);
    let tmp = dir.join("state.json.tmp");
    if std::fs::write(&tmp, &text).is_ok() && std::fs::rename(&tmp, dir.join("state.json")).is_ok()
    {
        a.last_state = text;
        a.state_dirty = false;
    }
}

// ---- window procedure -------------------------------------------------------------------

unsafe extern "system" fn wndproc(hwnd: HWND, m: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_INPUT => {
                on_raw_input(lparam);
                return DefWindowProcW(hwnd, m, wparam, lparam);
            }
            WM_INPUT_DEVICE_CHANGE => refresh_devices(),
            WM_TIMER => match wparam {
                TIMER_POLL => poll(),
                TIMER_WATCHDOG => watchdog(),
                TIMER_STATE => write_state(false),
                TIMER_UPDATE => update_tick(),
                _ => {}
            },
            WM_TRAY => {
                let event = (lparam & 0xFFFF) as u32;
                let x = (wparam & 0xFFFF) as i16 as i32;
                let y = ((wparam >> 16) & 0xFFFF) as i16 as i32;
                match event {
                    NIN_SELECT | WM_LBUTTONUP => open_settings(),
                    WM_CONTEXTMENU => show_menu(hwnd, x, y),
                    NIN_BALLOONUSERCLICK => open_settings_at("settings"),
                    _ => {}
                }
            }
            WM_HOTKEY => match wparam as i32 {
                HOTKEY_PAUSE => toggle_pause_with_note(),
                HOTKEY_APP => toggle_app_in_front(),
                HOTKEY_FEEL => next_feel(),
                _ => {}
            },
            WM_SETTINGCHANGE => {
                read_wheel_lines();
                crate::win::refresh_menu_theme();
            }
            WM_DISPLAYCHANGE => {
                measure_monitors();
            }
            WM_POWERBROADCAST if wparam == PBT_APMRESUMEAUTOMATIC as usize => {
                app().updates.woke();
                shared::RESET.store(true, Ordering::Release);
                rehook();
            }
            msg::RELOAD_SETTINGS => reload_settings(),
            msg::OPEN_SETTINGS => open_settings(),
            msg::TOGGLE_PAUSE => toggle_pause(),
            msg::WRITE_STATE => write_state(true),
            msg::QUIT | WM_CLOSE => {
                DestroyWindow(hwnd);
            }
            WM_DESTROY => {
                let a = app();
                if a.icon_shown {
                    let nid = icon_data(hwnd);
                    Shell_NotifyIconW(NIM_DELETE, &nid);
                    a.icon_shown = false;
                }
                PostQuitMessage(0);
            }
            _ if m == app_taskbar_created() && m != 0 => {
                // Explorer restarted: put the icon back.
                app().icon_shown = false;
                sync_icon(shared::settings().load().settings.show_tray_icon);
            }
            _ => return DefWindowProcW(hwnd, m, wparam, lparam),
        }
        0
    }
}

#[allow(static_mut_refs)]
fn app_taskbar_created() -> u32 {
    unsafe { APP.as_ref().map_or(0, |a| a.taskbar_created) }
}

fn measure_monitors() {
    shared::monitors().store(std::sync::Arc::new(win::measure_monitors()));
}

fn read_wheel_lines() {
    let mut lines = 3u32;
    unsafe {
        SystemParametersInfoW(
            SPI_GETWHEELSCROLLLINES,
            0,
            (&mut lines as *mut u32).cast(),
            0,
        );
    }
    shared::WHEEL_LINES.store(lines, Ordering::Relaxed);
}

/// Create the hidden window and run the message loop until Quit.
pub fn run(open_settings_now: bool, just_updated: bool) {
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        let class = wide(CORE_WINDOW_CLASS);
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: module,
            lpszClassName: class.as_ptr(),
            hIcon: LoadIconW(module, std::ptr::dangling::<u16>()),
            ..std::mem::zeroed()
        };
        RegisterClassExW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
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
            crate::log::write("could not create the core window");
            return;
        }
        APP = Some(App {
            hwnd,
            taskbar_created: RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
            icon_shown: false,
            settings_mtime: settings_mtime(),
            devices: Vec::new(),
            hotkeys: Default::default(),
            hotkeys_taken: Vec::new(),
            last_hook_count: 0,
            last_raw_count: 0,
            state_dirty: true,
            last_state: String::new(),
            updates: update::Ticker::default(),
            updated: just_updated,
        });
        read_wheel_lines();
        measure_monitors();
        register_raw_input(hwnd);
        refresh_devices();
        apply_settings(shared::settings().load().settings.clone());
        SetTimer(hwnd, TIMER_POLL, 500, None);
        SetTimer(hwnd, TIMER_WATCHDOG, 2000, None);
        SetTimer(hwnd, TIMER_STATE, 1000, None);
        SetTimer(hwnd, TIMER_UPDATE, 60_000, None);
        write_state(true);
        if open_settings_now {
            open_settings();
        }

        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        let _ = std::fs::remove_file(settings::state_dir().join("state.json"));
    }
}

/// Post a message to an already-running core. Returns false if none is running.
pub fn post_to_running(message: u32) -> bool {
    unsafe {
        let hwnd = FindWindowW(wide(CORE_WINDOW_CLASS).as_ptr(), std::ptr::null());
        !hwnd.is_null() && PostMessageW(hwnd, message, 0, 0) != 0
    }
}

#[allow(dead_code)]
fn point(x: i32, y: i32) -> POINT {
    POINT { x, y }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkeys_parse() {
        assert_eq!(
            parse_hotkey("Ctrl+Alt+S"),
            Some((MOD_CONTROL | MOD_ALT, b'S' as u32))
        );
        assert_eq!(
            parse_hotkey("win+shift+f9"),
            Some((MOD_WIN | MOD_SHIFT, 0x78))
        );
        assert_eq!(parse_hotkey("S"), None, "needs a modifier");
        assert_eq!(parse_hotkey(""), None);
        assert_eq!(parse_hotkey("Ctrl+Banana"), None);
    }
}
