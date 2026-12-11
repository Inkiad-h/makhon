//! makhon-probe: end-to-end measurement of the real core.
//!
//! 1. Installs its own low-level mouse hook *before* starting the core, so the core's hook
//!    runs first and the probe sees everything the core lets through or sends. The probe
//!    swallows all of it, so nothing on screen actually scrolls.
//! 2. Opens a small no-activate window under the cursor so the "app under the cursor" is
//!    always the probe itself (deterministic settings, never an elevated window).
//! 3. Starts `makhon.exe --background --accept-injected` with an isolated settings folder,
//!    injects wheel notches, and checks distance, latency, frame pacing and reversals.
//!
//! Usage: cargo run --release -p makhon-probe   (exit code 1 if a check fails)
//!
//! `--lenient-timing`: report missed timing targets without failing. For shared CI machines,
//! whose scheduling says nothing about Makhon.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_WHEEL, MOUSEINPUT, SendInput,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const MAKHON_TAG: usize = 0x4D4B_4E01;
const PROBE_TAG: usize = 0x5052_4F01;

#[derive(Clone, Copy, Debug)]
struct Seen {
    t: f64,
    delta: i32,
    from_core: bool,
}

static SEEN: Mutex<Vec<Seen>> = Mutex::new(Vec::new());
static HOOK_TID: AtomicU32 = AtomicU32::new(0);

fn now() -> f64 {
    let (mut c, mut f) = (0i64, 0i64);
    unsafe {
        QueryPerformanceCounter(&mut c);
        QueryPerformanceFrequency(&mut f);
    }
    c as f64 / f as f64
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe extern "system" fn probe_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if std::env::var_os("PROBE_TRACE").is_some() {
        let info = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
        eprintln!(
            "hook: code {code} msg {:#x} extra {:#x} flags {:#x}",
            wparam, info.dwExtraInfo, info.flags
        );
    }
    if code == HC_ACTION as i32
        && (wparam as u32 == WM_MOUSEWHEEL || wparam as u32 == WM_MOUSEHWHEEL)
    {
        let info = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
        let delta = (info.mouseData >> 16) as u16 as i16 as i32;
        let from_core = info.dwExtraInfo == MAKHON_TAG;
        if from_core || info.dwExtraInfo == PROBE_TAG {
            if let Ok(mut s) = SEEN.lock() {
                s.push(Seen {
                    t: now(),
                    delta,
                    from_core,
                });
            }
            return 1; // never let test scrolling reach a real app
        }
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

fn hook_thread() {
    unsafe {
        HOOK_TID.store(GetCurrentThreadId(), Ordering::SeqCst);
        let h = SetWindowsHookExW(WH_MOUSE_LL, Some(probe_hook), std::ptr::null_mut(), 0);
        if h.is_null() {
            eprintln!(
                "probe: SetWindowsHookExW failed (error {})",
                windows_sys::Win32::Foundation::GetLastError()
            );
        }
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            DispatchMessageW(&msg);
        }
        UnhookWindowsHookEx(h);
    }
}

fn notch(delta: i32) {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: delta as _,
                dwFlags: MOUSEEVENTF_WHEEL,
                time: 0,
                dwExtraInfo: PROBE_TAG,
            },
        },
    };
    let n = unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) };
    if n != 1 {
        eprintln!("SendInput failed (error {})", unsafe {
            windows_sys::Win32::Foundation::GetLastError()
        });
    }
}

/// Sleep while keeping this thread's window responsive.
fn pump(d: Duration) {
    let end = now() + d.as_secs_f64();
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while now() < end {
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&msg);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

unsafe extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}

fn target_window() -> HWND {
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        let class = wide("MakhonProbeTarget");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: module,
            lpszClassName: class.as_ptr(),
            hbrBackground: (5 + 1) as _, // COLOR_WINDOW + 1
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc);
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED,
            class.as_ptr(),
            wide("Makhon probe").as_ptr(),
            WS_POPUP | WS_VISIBLE,
            pt.x - 40,
            pt.y - 40,
            80,
            80,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            module,
            std::ptr::null(),
        );
        // 1/255 opacity: invisible to you, but still the window under the cursor for hit tests.
        SetLayeredWindowAttributes(hwnd, 0, 1, LWA_ALPHA);
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        hwnd
    }
}

fn take() -> Vec<Seen> {
    std::mem::take(&mut *SEEN.lock().unwrap())
}

struct Report {
    failures: Vec<String>,
    lenient_timing: bool,
}

impl Report {
    fn check(&mut self, ok: bool, what: String) {
        println!("  {} {what}", if ok { "PASS" } else { "FAIL" });
        if !ok {
            self.failures.push(what);
        }
    }

    /// A check that depends on how promptly the machine schedules threads.
    fn timing(&mut self, ok: bool, what: String) {
        if !ok && self.lenient_timing {
            println!("  SLOW {what}");
        } else {
            self.check(ok, what);
        }
    }
}

fn stats(xs: &[f64]) -> (f64, f64, f64) {
    if xs.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    let mean = xs.iter().sum::<f64>() / xs.len() as f64;
    let var = xs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / xs.len() as f64;
    let max = xs.iter().cloned().fold(f64::MIN, f64::max);
    (mean, var.sqrt(), max)
}

fn write_settings(dir: &std::path::Path, json: &str) {
    // Atomic, like the settings app: write a temp file, then rename over.
    let tmp = dir.join("settings.json.tmp");
    std::fs::write(&tmp, json).unwrap();
    std::fs::rename(&tmp, dir.join("settings.json")).unwrap();
}

fn reload_core() {
    unsafe {
        let hwnd = FindWindowW(wide("Makhon.Core").as_ptr(), std::ptr::null());
        PostMessageW(hwnd, WM_APP + 0x100, 0, 0);
    }
}

fn main() {
    let exe_dir = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let core = exe_dir.join("makhon.exe");
    if !core.exists() {
        eprintln!("build the core first: cargo build --release -p makhon-core");
        std::process::exit(2);
    }
    if unsafe { !FindWindowW(wide("Makhon.Core").as_ptr(), std::ptr::null()).is_null() } {
        eprintln!(
            "Makhon is already running. Quit it first (tray icon > Quit Makhon, or makhon.exe --quit)."
        );
        std::process::exit(2);
    }

    let dir = std::env::temp_dir().join(format!("makhon-probe-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let base = r#"{ "launchAtLogin": false, "showTrayIcon": false,
                    "behavior": { "onLeaveWindow": "continue", "stopOnClick": false },
                    "profile": { "distance": 100, "glideMs": 220, "curve": "spring", "acceleration": false } }"#;
    write_settings(&dir, base);

    std::thread::spawn(hook_thread);
    std::thread::sleep(Duration::from_millis(200));
    let window = target_window();

    // Sanity: the probe's own hook must see injected input before we test anything else.
    pump(Duration::from_millis(200));
    notch(-120);
    pump(Duration::from_millis(300));
    let own = take().len();
    if own != 1 {
        eprintln!(
            "The probe's hook saw {own} of 1 injected notches; this desktop isn't delivering injected input (locked screen or remote session?)."
        );
        std::process::exit(2);
    }
    println!("0. Probe hook sees injected input: ok");
    if std::env::args().any(|a| a == "--hook-only") {
        return;
    }

    let mut child = std::process::Command::new(&core)
        .args(["--background", "--accept-injected"])
        .env("MAKHON_CONFIG_DIR", &dir)
        .spawn()
        .expect("start makhon.exe");
    pump(Duration::from_millis(1500));
    take();

    let mut r = Report {
        failures: Vec::new(),
        lenient_timing: std::env::args().any(|a| a == "--lenient-timing"),
    };

    // ---- 1. one notch --------------------------------------------------------------------
    println!("1. One notch down (distance 100%, glide 220 ms, spring, no acceleration)");
    let t0 = now();
    notch(-120);
    pump(Duration::from_millis(900));
    let seen = take();
    let out: Vec<&Seen> = seen.iter().filter(|s| s.from_core).collect();
    let leaked = seen.iter().filter(|s| !s.from_core).count();
    let total: i32 = out.iter().map(|s| s.delta).sum();
    let first = out.first().map(|s| (s.t - t0) * 1000.0).unwrap_or(f64::NAN);
    let done95 = {
        let mut acc = 0;
        out.iter()
            .find(|s| {
                acc += s.delta;
                acc <= -114
            })
            .map(|s| (s.t - t0) * 1000.0)
            .unwrap_or(f64::NAN)
    };
    // Frame pacing while moving (the tail sends nothing on some frames, so it is skipped).
    let moving: Vec<&&Seen> = out
        .iter()
        .take_while(|s| s.t - t0 <= done95 / 1000.0)
        .collect();
    let gaps: Vec<f64> = moving
        .windows(2)
        .map(|w| (w[1].t - w[0].t) * 1000.0)
        .collect();
    let (gap_mean, gap_sd, gap_max) = stats(&gaps);
    println!(
        "  {} events, total {total}, first output after {first:.2} ms, 95% after {done95:.0} ms, frame gap {gap_mean:.2} ± {gap_sd:.2} ms (max {gap_max:.2})",
        out.len()
    );
    r.check(
        leaked == 0,
        format!("original notch swallowed ({leaked} leaked)"),
    );
    r.check(
        total == -120,
        format!("delivers exactly one notch ({total} of -120)"),
    );
    r.timing(
        first < 4.0,
        format!("first movement within 4 ms ({first:.2} ms)"),
    );
    r.timing(
        (180.0..=280.0).contains(&done95),
        format!("95% of the distance near the 220 ms glide time ({done95:.0} ms)"),
    );
    r.check(
        out.iter().all(|s| s.delta <= 0),
        "never moves backwards".into(),
    );
    r.timing(
        gap_sd < 2.5,
        format!("frames evenly paced (±{gap_sd:.2} ms)"),
    );

    // ---- 2. steady spin ------------------------------------------------------------------
    println!("2. Steady spin: 12 notches/s for 2 s");
    let t0 = now();
    for _ in 0..24 {
        notch(-120);
        pump(Duration::from_micros(83_333));
    }
    let spin_end = now();
    pump(Duration::from_millis(900));
    let seen = take();
    let out: Vec<&Seen> = seen.iter().filter(|s| s.from_core).collect();
    let total: i32 = out.iter().map(|s| s.delta).sum();
    // Speed per 100 ms window (about 6 frames) once up to speed.
    let mut windows = Vec::new();
    let mut w = t0 + 0.5;
    while w + 0.1 <= spin_end - 0.1 {
        let units: i32 = out
            .iter()
            .filter(|s| s.t >= w && s.t < w + 0.1)
            .map(|s| -s.delta)
            .sum();
        windows.push(units as f64 / 0.1);
        w += 0.1;
    }
    let (v_mean, v_sd, _) = stats(&windows);
    let ripple = if v_mean > 0.0 {
        v_sd / v_mean * 100.0
    } else {
        100.0
    };
    let leaked = seen.iter().filter(|s| !s.from_core).count();
    println!(
        "  total {total}, steady speed {v_mean:.0} units/s, ripple {ripple:.1}%, {leaked} passed through"
    );
    r.check(
        total == -24 * 120,
        format!("all 24 notches delivered ({total})"),
    );
    r.timing(
        ripple < 15.0,
        format!("speed steady while spinning (ripple {ripple:.1}% < 15%)"),
    );

    // ---- 3. reversal ---------------------------------------------------------------------
    println!("3. Reversal: 4 notches down, then 1 up after 60 ms");
    notch(-120);
    pump(Duration::from_millis(20));
    notch(-120);
    pump(Duration::from_millis(20));
    notch(-120);
    pump(Duration::from_millis(20));
    let t_up = now();
    notch(120);
    pump(Duration::from_millis(900));
    let seen = take();
    // The up-notch is handled within a couple of ms; after that nothing may move down.
    let wrong = seen
        .iter()
        .filter(|s| s.from_core && s.t > t_up + 0.003 && s.delta < 0)
        .count();
    let up: i32 = seen
        .iter()
        .filter(|s| s.from_core && s.t > t_up && s.delta > 0)
        .map(|s| s.delta)
        .sum();
    r.timing(
        wrong == 0,
        format!("no downward movement after reversing ({wrong} events)"),
    );
    r.check(
        up == 120,
        format!("reversed notch delivered fully ({up} of 120)"),
    );

    // ---- 4. acceleration -----------------------------------------------------------------
    println!("4. Acceleration on (3x max): fast spin travels further than slow spin");
    write_settings(
        &dir,
        &base.replace(
            r#""acceleration": false"#,
            r#""acceleration": true, "accelMax": 3"#,
        ),
    );
    reload_core();
    pump(Duration::from_millis(300));
    take();
    for _ in 0..10 {
        notch(-120);
        pump(Duration::from_millis(250));
    }
    pump(Duration::from_millis(600));
    let seen = take();
    let slow_leaked = seen.iter().filter(|s| !s.from_core).count();
    let slow: i32 = seen.iter().filter(|s| s.from_core).map(|s| -s.delta).sum();
    for _ in 0..10 {
        notch(-120);
        pump(Duration::from_millis(25));
    }
    pump(Duration::from_millis(900));
    let fast: i32 = take()
        .iter()
        .filter(|s| s.from_core)
        .map(|s| -s.delta)
        .sum();
    println!("  slow 10 notches: {slow} ({slow_leaked} passed through), fast 10 notches: {fast}");
    r.check(
        slow == 1200,
        format!("slow scrolling is not accelerated ({slow})"),
    );
    r.check(
        fast > 1800,
        format!("fast spin is accelerated ({fast} > 1800)"),
    );

    // ---- 5. pass-through when paused -------------------------------------------------------
    println!("5. Paused: wheel passes through untouched");
    write_settings(&dir, &base.replacen("{", r#"{ "enabled": false,"#, 1));
    reload_core();
    pump(Duration::from_millis(300));
    take();
    notch(-120);
    pump(Duration::from_millis(300));
    let seen = take();
    let core_out = seen.iter().filter(|s| s.from_core).count();
    let passed = seen.iter().filter(|s| !s.from_core).count();
    r.check(
        core_out == 0 && passed == 1,
        format!("original passes through ({passed} passed, {core_out} from core)"),
    );

    // ---- done ------------------------------------------------------------------------------
    unsafe {
        let hwnd = FindWindowW(wide("Makhon.Core").as_ptr(), std::ptr::null());
        PostMessageW(hwnd, WM_APP + 0x102, 0, 0);
        DestroyWindow(window);
        PostThreadMessageW(HOOK_TID.load(Ordering::SeqCst), WM_QUIT, 0, 0);
    }
    let _ = child.wait();
    if std::env::var_os("PROBE_KEEP").is_none() {
        let _ = std::fs::remove_dir_all(&dir);
    } else {
        println!("kept {}", dir.display());
    }

    if r.failures.is_empty() {
        println!("\nAll checks passed.");
    } else {
        println!("\n{} check(s) failed.", r.failures.len());
        std::process::exit(1);
    }
}
