//! makhon.exe — see lib.rs for the architecture.
//!
//! Flags:
//!   --background        start without opening the settings window (used at login)
//!   --quit              ask a running Makhon to quit
//!   --update <what>   check for, download or install an update, then exit (update.rs)
//!   --updated         just installed by an update: say so once the user is back
//!   --accept-injected   also smooth synthetic wheel input (end-to-end tests only)

#![windows_subsystem = "windows"]

use std::sync::atomic::Ordering;

use makhon_core::{app, engine, hook, log, settings, shared, win};
use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows_sys::Win32::System::Threading::{
    ABOVE_NORMAL_PRIORITY_CLASS, CreateEventW, CreateMutexW, GetCurrentProcess, SetPriorityClass,
};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |f: &str| args.iter().any(|a| a.eq_ignore_ascii_case(f));
    // The Store package's startup task passes no flags, so ask Windows (package.rs).
    let background = || has("--background") || makhon_core::package::started_by_startup_task();

    if has("--quit") {
        app::post_to_running(shared::msg::QUIT);
        return;
    }

    if args.first().is_some_and(|a| a == "--update") {
        std::process::exit(makhon_core::update::run(&args[1..]));
    }

    let mutex_name = makhon_core::win::wide(r"Local\Makhon.Core.SingleInstance");
    let _mutex = unsafe { CreateMutexW(std::ptr::null(), 1, mutex_name.as_ptr()) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        // Already running: a normal launch opens its settings.
        if !background() {
            app::post_to_running(shared::msg::OPEN_SETTINGS);
        }
        return;
    }

    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY_CLASS);
    }
    win::allow_dark_menus();
    shared::ACCEPT_INJECTED.store(has("--accept-injected"), Ordering::Relaxed);
    log::write("starting");

    let first_run = !settings::settings_path().exists();
    shared::publish_settings(settings::load());

    let wake = unsafe { CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) };
    shared::WAKE.store(wake as isize, Ordering::SeqCst);

    let hook_thread = std::thread::Builder::new()
        .name("makhon-hook".into())
        .spawn(hook::run)
        .ok();
    let engine_thread = std::thread::Builder::new()
        .name("makhon-engine".into())
        .spawn(engine::run)
        .ok();

    let testing = has("--accept-injected");
    app::run(!testing && (first_run || !background()), has("--updated"));

    // Shut down: stop the engine, unhook.
    shared::SHUTDOWN.store(true, Ordering::SeqCst);
    unsafe { windows_sys::Win32::System::Threading::SetEvent(wake) };
    let tid = shared::HOOK_THREAD_ID.load(Ordering::SeqCst);
    if tid != 0 {
        unsafe { PostThreadMessageW(tid, WM_QUIT, 0, 0) };
    }
    if let Some(t) = engine_thread {
        let _ = t.join();
    }
    if let Some(t) = hook_thread {
        let _ = t.join();
    }
    log::write("stopped");
    log::flush_trace();
}
