//! Show the on-screen note, for checking how it looks:
//! `cargo run -p makhon-core --example note -- "Glide" "Feel"`
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage,
};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let title = args.first().map_or("Glide", String::as_str);
    let detail = args.get(1).map_or("", String::as_str);
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    makhon_core::osd::show(title, detail);
    let end = std::time::Instant::now() + std::time::Duration::from_millis(2000);
    while std::time::Instant::now() < end {
        unsafe {
            let mut m: MSG = std::mem::zeroed();
            while PeekMessageW(&mut m, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}
