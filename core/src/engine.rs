//! The engine thread: drains wheel events from the hook, runs the physics once per display
//! frame on a high-resolution timer, and sends the result with `SendInput`.
//! It sleeps on a kernel event when idle, so Makhon uses no CPU when you're not scrolling.

use std::sync::atomic::Ordering;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, POINT, WAIT_FAILED};
use windows_sys::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW,
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW, GetCurrentThread, INFINITE,
    SetThreadPriority, SetWaitableTimer, THREAD_PRIORITY_HIGHEST, TIMER_ALL_ACCESS,
    WaitForMultipleObjects,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP,
    MOUSEEVENTF_HWHEEL, MOUSEEVENTF_WHEEL, MOUSEINPUT, SendInput, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, PostMessageW, SB_LINELEFT, SB_LINERIGHT, WM_HSCROLL,
};

use crate::physics::Axis;
use crate::settings::LeavePolicy;
use crate::shared::{self, Event, MAKHON_TAG, Route, STATS, bump};
use crate::win;

fn wheel_input(amount: i32, horizontal: bool) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: amount as _,
                dwFlags: if horizontal {
                    MOUSEEVENTF_HWHEEL
                } else {
                    MOUSEEVENTF_WHEEL
                },
                time: 0,
                dwExtraInfo: MAKHON_TAG,
            },
        },
    }
}

fn send(v: i32, h: i32) {
    let mut inputs: [INPUT; 2] = unsafe { std::mem::zeroed() };
    let mut n = 0;
    if v != 0 {
        inputs[n] = wheel_input(v, false);
        n += 1;
    }
    if h != 0 {
        inputs[n] = wheel_input(h, true);
        n += 1;
    }
    if n > 0 {
        unsafe {
            SendInput(
                n as u32,
                inputs.as_ptr(),
                std::mem::size_of::<INPUT>() as i32,
            )
        };
    }
}

/// Wheel units per scroll-bar step: three per notch, Windows' default.
const UNITS_PER_STEP: i32 = 40;

fn shift_down() -> bool {
    unsafe { GetAsyncKeyState(VK_SHIFT as i32) as u16 & 0x8000 != 0 }
}

/// Split this frame's (vertical, horizontal) movement into wheel amounts to inject and
/// scroll-bar steps to post (positive = right). `bar` carries units short of a whole step.
fn deliver(v: i32, h: i32, route: Route, shift: bool, bar: &mut i32) -> (i32, i32, i32) {
    match route {
        // Wheel forward (positive) with Shift scrolls left. If Shift was let go mid-glide
        // the rest goes out as horizontal wheel, or it would turn into vertical scrolling.
        Route::ShiftWheel if shift => (v - h, 0, 0),
        Route::ShiftWheel | Route::Horizontal => (v, h, 0),
        Route::ScrollBar(_) => {
            *bar += h;
            let steps = *bar / UNITS_PER_STEP;
            *bar -= steps * UNITS_PER_STEP;
            (v, 0, steps)
        }
    }
}

/// Click the arrow of a window's horizontal scroll bar `steps` times. Posted, so a busy app
/// can't hold up the engine.
fn scroll_bar(window: isize, steps: i32) {
    let dir = if steps > 0 { SB_LINERIGHT } else { SB_LINELEFT };
    for _ in 0..steps.abs() {
        unsafe { PostMessageW(window as _, WM_HSCROLL, dir as usize, 0) };
    }
}

/// Tap virtual key 0xE8, which no keyboard layout or app uses. Windows opens an app's menu
/// when Alt is released (and Start when Win is) only if no other key was pressed while it
/// was held; this counts as one, and as it has no character it causes no beep or typing.
/// (AutoHotkey masks Alt and Win the same way.)
fn mask_menu_key() {
    const VK_MASK: u16 = 0xE8;
    let key = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VK_MASK,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: MAKHON_TAG,
            },
        },
    };
    let inputs = [key(0), key(KEYEVENTF_KEYUP)];
    unsafe { SendInput(2, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
}

fn cursor() -> POINT {
    let mut pt = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut pt) };
    pt
}

/// Refresh period of the monitor under `pt`, from the table the main thread keeps
/// (asking the display driver here could stall the first frame for tens of ms).
fn period_at(pt: POINT) -> f64 {
    let mon = win::monitor_at(pt);
    shared::monitors()
        .load()
        .iter()
        .find(|m| m.0 == mon)
        .map_or(1.0 / 60.0, |m| m.1)
}

pub fn run() {
    let mut task_index = 0u32;
    let mmcss =
        unsafe { AvSetMmThreadCharacteristicsW(win::wide("Games").as_ptr(), &mut task_index) };
    if mmcss.is_null() {
        unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
    }
    let timer: HANDLE = unsafe {
        CreateWaitableTimerExW(
            std::ptr::null(),
            std::ptr::null(),
            CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
            TIMER_ALL_ACCESS,
        )
    };
    let wake = shared::WAKE.load(Ordering::SeqCst) as HANDLE;

    let mut v = Axis::new(0.008);
    let mut h = Axis::new(0.008);
    let mut period = 1.0 / 60.0;
    let mut next_frame = 0.0f64;
    let mut window: isize = 0;
    let mut leave = LeavePolicy::Stop;
    let mut route = Route::Horizontal;
    let mut bar = 0i32;
    let mut worst_late = 0.0f64;
    let mut worst_since = win::now();

    while !shared::SHUTDOWN.load(Ordering::Relaxed) {
        let active = v.is_active() || h.is_active();
        shared::ENGINE_ACTIVE.store(active, Ordering::Relaxed);

        if active && !timer.is_null() {
            let wait = (next_frame - win::now()).max(0.0);
            let due: i64 = -((wait * 1e7) as i64).max(1); // relative, 100 ns units
            unsafe { SetWaitableTimer(timer, &due, 0, None, std::ptr::null(), 0) };
            let handles = [wake, timer];
            let r = unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, INFINITE) };
            crate::log::mark("woke", r as f64);
            if r == WAIT_FAILED {
                std::thread::sleep(std::time::Duration::from_millis(4));
            }
        } else if active {
            std::thread::sleep(std::time::Duration::from_secs_f64(period));
        } else {
            let handles = [wake];
            unsafe { WaitForMultipleObjects(1, handles.as_ptr(), 0, INFINITE) };
        }
        if shared::SHUTDOWN.load(Ordering::Relaxed) {
            break;
        }
        if shared::RESET.swap(false, Ordering::AcqRel) {
            v.stop();
            h.stop();
        }

        while let Some(ev) = shared::QUEUE.pop() {
            match ev {
                Event::Wheel {
                    horizontal,
                    route: r,
                    notches,
                    t,
                    motion,
                    window: w,
                    leave: l,
                } => {
                    if !(v.is_active() || h.is_active()) {
                        crate::log::mark("refresh>", 0.0);
                        period = period_at(cursor());
                        crate::log::mark("refresh<", period);
                        let lead = (period * 0.6).clamp(0.002, 0.012);
                        v.set_lead(lead);
                        h.set_lead(lead);
                        next_frame = win::now();
                    }
                    crate::log::mark("notch", notches);
                    window = w;
                    leave = l;
                    if horizontal {
                        if r != route {
                            h.stop();
                            bar = 0;
                            route = r;
                        }
                        // The rest of a vertical glide would go sideways too, as Shift is held.
                        if r != Route::Horizontal {
                            v.stop();
                        }
                        h.notch(notches, t, motion)
                    } else {
                        v.notch(notches, t, motion)
                    }
                }
                Event::Stop => {
                    v.stop();
                    h.stop();
                }
            }
        }
        if shared::MASK_MENU_KEY.swap(false, Ordering::Relaxed) {
            mask_menu_key();
        }

        if !(v.is_active() || h.is_active()) {
            continue;
        }

        // The cursor moved to another window: don't let the rest of the glide land there.
        crate::log::mark("hit>", 0.0);
        let (root, _) = win::root_window_at(cursor());
        crate::log::mark("hit<", 0.0);
        if window != 0 && root as isize != window && leave == LeavePolicy::Stop {
            v.stop();
            h.stop();
            continue;
        }

        let now = win::now();
        let late = now - next_frame;
        if late > 0.002 {
            bump(&STATS.late_frames);
        }
        worst_late = worst_late.max(late);
        if now - worst_since > 1.0 {
            STATS
                .worst_late_us
                .store((worst_late.max(0.0) * 1e6) as u64, Ordering::Relaxed);
            worst_late = 0.0;
            worst_since = now;
        }

        let (dv, dh) = (v.step(now), h.step(now));
        crate::log::mark("send>", dv as f64);
        let (wheel, hwheel, steps) = deliver(dv, dh, route, shift_down(), &mut bar);
        send(wheel, hwheel);
        if let Route::ScrollBar(w) = route {
            scroll_bar(w, steps);
        }
        crate::log::mark("send<", late * 1e3);
        bump(&STATS.frames);

        next_frame += period;
        if next_frame <= now {
            next_frame = now + period;
        }
    }

    shared::ENGINE_ACTIVE.store(false, Ordering::Relaxed);
    unsafe {
        if !timer.is_null() {
            CloseHandle(timer);
        }
        if !mmcss.is_null() {
            AvRevertMmThreadCharacteristics(mmcss);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sideways_glides_go_out_the_way_the_app_understands() {
        let mut bar = 0;
        // Horizontal wheel: right is positive, Shift doesn't matter.
        assert_eq!(
            deliver(0, 30, Route::Horizontal, true, &mut bar),
            (0, 30, 0)
        );
        // Shift + wheel: right is wheel backward (negative).
        assert_eq!(
            deliver(0, 30, Route::ShiftWheel, true, &mut bar),
            (-30, 0, 0)
        );
        // Shift released mid-glide: the tail must not become vertical scrolling.
        assert_eq!(
            deliver(0, 30, Route::ShiftWheel, false, &mut bar),
            (0, 30, 0)
        );
    }

    #[test]
    fn scroll_bar_steps_add_up() {
        let mut bar = 0;
        for (sign, want) in [(1, 3), (-1, -3)] {
            let total: i32 = (0..12)
                .map(|_| deliver(0, sign * 10, Route::ScrollBar(1), true, &mut bar).2)
                .sum();
            assert_eq!(total, want);
        }
    }
}
