//! The low-level mouse hook. Windows calls `hook_proc` synchronously for every mouse event in
//! the system and silently removes the hook if it is slow, so the callback only does cheap,
//! lock-free work: read atomics and a settings snapshot, look the app up in a thread-local
//! cache, push one event into the ring and set an event. No allocation on the hot path
//! except the first time an app is seen.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::Ordering;

use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Threading::{GetCurrentThreadId, SetEvent};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MBUTTON, VK_MENU, VK_RBUTTON, VK_RWIN, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, HC_ACTION, HHOOK, LLMHF_INJECTED, MSG,
    MSLLHOOKSTRUCT, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, WH_MOUSE_LL, WM_APP,
    WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_MOUSEHWHEEL, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_XBUTTONDOWN,
};

use crate::settings::{AppPolicy, KeyMode, Output, SidewaysOutput, file_name, mods, sideways_auto};

/// Which `keys` combination is held.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Binding {
    None,
    Precise,
    Fast,
    Sideways,
}
use crate::shared::{self, Event, MAKHON_TAG, Route, STATS, TEST_TAG, bump};
use crate::win;

/// Posted to the hook thread to reinstall the hook (watchdog, resume from sleep).
pub const WM_REHOOK: u32 = WM_APP + 0x200;

/// How long a high-resolution wheel stream counts as "from a mouse" after its last event.
const HIRES_SESSION: f64 = 0.5;
/// Raw Input attribution is trusted for this long.
const RAW_RECENT_MS: u64 = 600;
/// Cached app facts are re-checked after this long (process ids get reused).
const APP_TTL: f64 = 30.0;

struct AppEntry {
    path: String,
    blocked: bool,
    policy: AppPolicy,
    generation: u64,
    checked: f64,
}

#[derive(Default)]
struct HookLocal {
    apps: HashMap<u32, AppEntry>,
    hires_until: f64,
}

thread_local! {
    static LOCAL: RefCell<HookLocal> = RefCell::new(HookLocal::default());
}

fn key_down(vk: u16) -> bool {
    unsafe { GetAsyncKeyState(vk as i32) as u16 & 0x8000 != 0 }
}

fn wake_engine() {
    let h = shared::WAKE.load(Ordering::Relaxed);
    if h != 0 {
        unsafe { SetEvent(h as _) };
    }
}

fn push(ev: Event) -> bool {
    if shared::QUEUE.push(ev) {
        wake_engine();
        true
    } else {
        bump(&STATS.queue_full);
        false
    }
}

/// Raw Input device of the latest wheel input, if recent.
fn recent_device(window_ms: u64) -> Option<isize> {
    let t = shared::LAST_RAW_WHEEL_MS.load(Ordering::Relaxed);
    let dev = shared::LAST_RAW_WHEEL_DEVICE.load(Ordering::Relaxed);
    (dev != 0 && win::now_ms().saturating_sub(t) <= window_ms).then_some(dev)
}

fn remember_recent(path: &str) {
    if let Ok(mut r) = shared::RECENT_APPS.try_lock() {
        if r.front().is_some_and(|p| p == path) {
            return;
        }
        r.retain(|p| p != path);
        r.push_front(path.to_string());
        r.truncate(24);
    }
}

/// How to deliver a sideways notch from the sideways keys to the window under the cursor.
fn sideways_route(
    wanted: SidewaysOutput,
    keys: u8,
    path: &str,
    root: windows_sys::Win32::Foundation::HWND,
    pt: windows_sys::Win32::Foundation::POINT,
) -> Route {
    let bar = match wanted {
        SidewaysOutput::Auto | SidewaysOutput::Scrollbar => win::hscroll_window_at(root, pt),
        _ => None,
    };
    let how = match wanted {
        SidewaysOutput::Auto => {
            sideways_auto(&file_name(path), &win::class_name(root), bar.is_some())
        }
        how => how,
    };
    match (how, bar) {
        (SidewaysOutput::Scrollbar, Some(h)) => Route::ScrollBar(h as isize),
        // Only when the keys really are Shift: the app has to see it held.
        (SidewaysOutput::Shift, _) if keys == mods::SHIFT => Route::ShiftWheel,
        _ => Route::Horizontal,
    }
}

/// Decide about one wheel event. Returns true to swallow it (Makhon will animate it).
fn on_wheel(msg: u32, info: &MSLLHOOKSTRUCT) -> bool {
    bump(&STATS.hook_wheel);
    if info.dwExtraInfo == MAKHON_TAG {
        return false;
    }
    let test_mode = shared::ACCEPT_INJECTED.load(Ordering::Relaxed);
    let test_input = info.dwExtraInfo == TEST_TAG && test_mode;
    if test_mode && !test_input {
        return false; // test runs leave real input alone
    }
    if info.flags & LLMHF_INJECTED != 0 && !test_input {
        return false; // other tools' synthetic input: leave it alone
    }
    let delta = (info.mouseData >> 16) as u16 as i16 as i32;
    if delta == 0 {
        return false;
    }
    let cfg = shared::settings().load();
    let s = &cfg.settings;
    if !s.enabled {
        return false;
    }

    // Keys held with the wheel. A held right or middle button is a gesture that belongs to the
    // app. A combination bound in `keys` picks a mode (exact match); any other combination is
    // the app's (Ctrl+wheel is zoom), so it passes through and a running glide stops.
    // (Test runs ignore the live keyboard so someone typing can't disturb them.)
    let key = |vk: u16| !test_mode && key_down(vk);
    if key(VK_RBUTTON) || key(VK_MBUTTON) {
        return false;
    }
    let held = [
        (VK_CONTROL, mods::CTRL),
        (VK_MENU, mods::ALT),
        (VK_SHIFT, mods::SHIFT),
        (VK_LWIN, mods::WIN),
        (VK_RWIN, mods::WIN),
    ]
    .iter()
    .fold(0u8, |m, &(vk, bit)| if key(vk) { m | bit } else { m });
    let keys = cfg.keys;
    let binding = match held {
        0 => Binding::None,
        m if m == keys.precise => Binding::Precise,
        m if m == keys.fast => Binding::Fast,
        m if m == keys.sideways => Binding::Sideways,
        _ => {
            if shared::ENGINE_ACTIVE.load(Ordering::Relaxed) {
                push(Event::Stop);
            }
            return false;
        }
    };

    let now = win::now();
    // Notched wheels send multiples of 120. Anything else is a high-resolution wheel, a
    // touchpad or a pen: smooth it only when Raw Input shows a real mouse behind the stream.
    if delta % 120 != 0 {
        if !s.behavior.smooth_high_res_wheels {
            return false;
        }
        let from_mouse =
            LOCAL.with(|l| now < l.borrow().hires_until) || recent_device(RAW_RECENT_MS).is_some();
        if !from_mouse {
            return false;
        }
        LOCAL.with(|l| l.borrow_mut().hires_until = now + HIRES_SESSION);
    }

    let mut device_factor = 1.0;
    if let Some(dev) = recent_device(2000)
        && let Some(&(enabled, factor)) = shared::device_rules().load().get(&dev)
    {
        if !enabled {
            return false;
        }
        device_factor = factor;
    }

    let (root, pid) = win::root_window_at(info.pt);
    if root.is_null() || pid == 0 {
        return false;
    }
    let generation = shared::SETTINGS_GEN.load(Ordering::Acquire);

    LOCAL.with(|l| {
        let mut l = l.borrow_mut();
        if l.apps.len() > 256 {
            l.apps.clear();
        }
        let entry = l.apps.entry(pid);
        let e = match entry {
            std::collections::hash_map::Entry::Occupied(o) => {
                let e = o.into_mut();
                if now - e.checked > APP_TTL {
                    let f = win::process_facts(pid);
                    e.path = f.path;
                    e.blocked = f.blocked;
                    e.checked = now;
                    e.generation = 0;
                }
                if e.generation != generation {
                    e.policy = cfg.policy_for(&e.path);
                    e.generation = generation;
                }
                e
            }
            std::collections::hash_map::Entry::Vacant(v) => {
                let f = win::process_facts(pid);
                remember_recent(&f.path);
                let policy = cfg.policy_for(&f.path);
                v.insert(AppEntry {
                    path: f.path,
                    blocked: f.blocked,
                    policy,
                    generation,
                    checked: now,
                })
            }
        };

        if e.blocked || e.path.is_empty() || !e.policy.enabled {
            return false;
        }
        if s.behavior.auto_off_fullscreen
            && shared::FULLSCREEN_PID.load(Ordering::Relaxed) == pid
            && !e.policy.fullscreen_ok
            && !e.policy.explicit
        {
            return false;
        }

        let p = &e.policy.profile;
        // A mode that's switched off (here or for this app) leaves the wheel to the app.
        let mode = match binding {
            Binding::Precise if !p.precision_enabled => return false,
            Binding::Fast if !p.fast_enabled => return false,
            Binding::Precise => KeyMode::Precise,
            Binding::Fast => KeyMode::Fast,
            _ => KeyMode::Normal,
        };
        let notches = delta as f64 / 120.0;
        let (horizontal, mut notches) = if msg == WM_MOUSEHWHEEL {
            if !p.horizontal_smoothing {
                return false;
            }
            (true, notches)
        } else if binding == Binding::Sideways {
            if !(p.shift_for_horizontal && p.horizontal_smoothing) {
                return false;
            }
            // Wheel forward scrolls left.
            (true, -notches)
        } else {
            (false, notches)
        };
        if (horizontal && p.reverse_horizontal) || (!horizontal && p.reverse_vertical) {
            notches = -notches;
        }

        let lines = shared::WHEEL_LINES.load(Ordering::Relaxed);
        let line_units = if (1..=120).contains(&lines) {
            120.0 / lines as f64
        } else {
            120.0
        };
        let quantize = match p.output {
            Output::Precise => None,
            Output::Lines => Some(line_units),
            Output::Notches => Some(120.0),
            Output::Auto => e.policy.line_app.then_some(line_units),
        };
        let motion = p.motion(mode, device_factor, quantize);
        let route = if binding == Binding::Sideways && msg != WM_MOUSEHWHEEL {
            sideways_route(p.sideways_output, held, &e.path, root, info.pt)
        } else {
            Route::Horizontal
        };
        let ev = Event::Wheel {
            horizontal,
            route,
            notches,
            t: now,
            motion,
            window: root as isize,
            leave: s.behavior.on_leave_window,
        };
        if !push(ev) {
            return false;
        }
        shared::LAST_PID.store(pid, Ordering::Relaxed);
        if held & (mods::ALT | mods::WIN) != 0 {
            // Letting go of Alt on its own opens the app's menu, and Win opens Start. The
            // engine taps an unassigned key so Windows sees Alt/Win used in a combination.
            shared::MASK_MENU_KEY.store(true, Ordering::Relaxed);
        }
        bump(&STATS.smoothed);
        true
    })
}

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let info = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
        let msg = wparam as u32;
        match msg {
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                crate::log::mark("hook>", info.dwExtraInfo as f64);
                let took = on_wheel(msg, info);
                crate::log::mark("hook<", took as u8 as f64);
                if took {
                    return 1;
                }
                bump(&STATS.passed);
            }
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
                if info.dwExtraInfo != MAKHON_TAG
                    && !shared::ACCEPT_INJECTED.load(Ordering::Relaxed)
                    && shared::ENGINE_ACTIVE.load(Ordering::Relaxed)
                    && shared::settings().load().settings.behavior.stop_on_click =>
            {
                push(Event::Stop);
            }
            _ => {}
        }
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

fn install() -> HHOOK {
    unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(hook_proc), std::ptr::null_mut(), 0) }
}

/// Runs on its own thread: installs the hook and pumps messages (LL hooks are delivered
/// through this thread's message loop).
pub fn run() {
    unsafe {
        use windows_sys::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL,
        };
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        shared::HOOK_THREAD_ID.store(GetCurrentThreadId(), Ordering::SeqCst);
    }
    let mut hook = install();
    if hook.is_null() {
        crate::log::write("could not install the mouse hook");
    }
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    loop {
        let r = unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) };
        if r == 0 || r == -1 {
            break;
        }
        if msg.message == WM_REHOOK {
            unsafe {
                if !hook.is_null() {
                    UnhookWindowsHookEx(hook);
                }
            }
            hook = install();
            bump(&STATS.hook_reinstalls);
            crate::log::write("mouse hook reinstalled");
            continue;
        }
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    if !hook.is_null() {
        unsafe { UnhookWindowsHookEx(hook) };
    }
}
