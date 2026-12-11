//! State shared between the hook thread, the engine thread and the tray (main) thread.
//! Everything the hook touches is lock-free: atomics, `ArcSwap` snapshots and the SPSC ring.

use arc_swap::ArcSwap;
use std::collections::HashMap;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use crate::physics::Motion;
use crate::ring::Ring;
use crate::settings::{Compiled, LeavePolicy, Settings};

/// `dwExtraInfo` on every wheel event Makhon sends, so its own hook lets them through.
/// ("MKN" in ASCII plus a version byte.) Must fit in 32 bits: Windows truncates
/// `dwExtraInfo` to 32 bits before low-level hooks see it, even on 64-bit.
pub const MAKHON_TAG: usize = 0x4D4B_4E01;

/// Tag the end-to-end probe puts on its synthetic notches. With `--accept-injected` the core
/// smooths injected input carrying this tag, and still ignores every other injector.
pub const TEST_TAG: usize = 0x5052_4F01;

/// Class name of the core's hidden window; the settings app posts messages to it.
pub const CORE_WINDOW_CLASS: &str = "Makhon.Core";

/// Messages the settings app (or a second launch) can post to the core window.
pub mod msg {
    use windows_sys::Win32::UI::WindowsAndMessaging::WM_APP;
    pub const RELOAD_SETTINGS: u32 = WM_APP + 0x100;
    pub const OPEN_SETTINGS: u32 = WM_APP + 0x101;
    pub const QUIT: u32 = WM_APP + 0x102;
    pub const TOGGLE_PAUSE: u32 = WM_APP + 0x103;
    pub const WRITE_STATE: u32 = WM_APP + 0x104;
}

/// How a sideways glide reaches the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// Horizontal wheel events.
    Horizontal,
    /// Normal wheel events, while the user holds Shift.
    ShiftWheel,
    /// WM_HSCROLL messages to this window (HWND as isize).
    ScrollBar(isize),
}

#[derive(Clone, Copy, Debug)]
pub enum Event {
    Wheel {
        horizontal: bool,
        /// For horizontal events.
        route: Route,
        notches: f64,
        t: f64,
        motion: Motion,
        window: isize,
        leave: LeavePolicy,
    },
    /// Click or Ctrl: drop any glide.
    Stop,
}

pub static QUEUE: Ring<Event, 512> = Ring::new();

/// Auto-reset event the hook sets after pushing (HANDLE as isize).
pub static WAKE: AtomicIsize = AtomicIsize::new(0);
pub static SHUTDOWN: AtomicBool = AtomicBool::new(false);
/// Drop all glides (settings changed, paused, resumed from sleep).
pub static RESET: AtomicBool = AtomicBool::new(false);
/// True while a glide is running (the hook only sends Stop on clicks when it is).
pub static ENGINE_ACTIVE: AtomicBool = AtomicBool::new(false);
/// Treat injected wheel events like real ones (for the end-to-end probe only).
pub static ACCEPT_INJECTED: AtomicBool = AtomicBool::new(false);
/// The hook took a wheel notch while Alt or Win was held: the engine sends a masking key
/// press so releasing Alt doesn't open the app's menu (or Win the Start menu).
pub static MASK_MENU_KEY: AtomicBool = AtomicBool::new(false);

/// Windows "lines per notch" (SPI_GETWHEELSCROLLLINES).
pub static WHEEL_LINES: AtomicU32 = AtomicU32::new(3);
/// Process id of the app currently running fullscreen (0 = none).
pub static FULLSCREEN_PID: AtomicU32 = AtomicU32::new(0);

/// Raw Input: the mouse that sent the latest wheel input and when (ms on the QPC clock).
pub static LAST_RAW_WHEEL_DEVICE: AtomicIsize = AtomicIsize::new(0);
pub static LAST_RAW_WHEEL_MS: AtomicU64 = AtomicU64::new(0);

/// Process id of the app scrolled last (for "Turn off for this app").
pub static LAST_PID: AtomicU32 = AtomicU32::new(0);
/// Thread id of the hook thread (to ask it to reinstall the hook).
pub static HOOK_THREAD_ID: AtomicU32 = AtomicU32::new(0);

#[derive(Default)]
pub struct Stats {
    pub hook_wheel: AtomicU64,
    pub raw_wheel: AtomicU64,
    pub smoothed: AtomicU64,
    pub passed: AtomicU64,
    pub frames: AtomicU64,
    pub late_frames: AtomicU64,
    pub queue_full: AtomicU64,
    pub hook_reinstalls: AtomicU64,
    /// Worst frame lateness in the last second, µs.
    pub worst_late_us: AtomicU64,
}

pub static STATS: Stats = Stats {
    hook_wheel: AtomicU64::new(0),
    raw_wheel: AtomicU64::new(0),
    smoothed: AtomicU64::new(0),
    passed: AtomicU64::new(0),
    frames: AtomicU64::new(0),
    late_frames: AtomicU64::new(0),
    queue_full: AtomicU64::new(0),
    hook_reinstalls: AtomicU64::new(0),
    worst_late_us: AtomicU64::new(0),
};

pub fn bump(c: &AtomicU64) {
    c.fetch_add(1, Ordering::Relaxed);
}

static SETTINGS: OnceLock<ArcSwap<Compiled>> = OnceLock::new();
pub static SETTINGS_GEN: AtomicU64 = AtomicU64::new(1);

pub fn settings() -> &'static ArcSwap<Compiled> {
    SETTINGS.get_or_init(|| ArcSwap::from_pointee(Compiled::new(Settings::default())))
}

pub fn publish_settings(s: Settings) {
    settings().store(Arc::new(Compiled::new(s)));
    SETTINGS_GEN.fetch_add(1, Ordering::Release);
}

/// Device handle -> (enabled, distance factor), rebuilt by the tray thread.
static DEVICE_RULES: OnceLock<ArcSwap<HashMap<isize, (bool, f64)>>> = OnceLock::new();

pub fn device_rules() -> &'static ArcSwap<HashMap<isize, (bool, f64)>> {
    DEVICE_RULES.get_or_init(|| ArcSwap::from_pointee(HashMap::new()))
}

/// Apps seen by the hook, newest first (the hook only ever `try_lock`s this).
pub static RECENT_APPS: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());

/// Monitor handle -> refresh period (s), measured by the main thread.
static MONITORS: OnceLock<ArcSwap<Vec<(isize, f64)>>> = OnceLock::new();

pub fn monitors() -> &'static ArcSwap<Vec<(isize, f64)>> {
    MONITORS.get_or_init(|| ArcSwap::from_pointee(Vec::new()))
}
