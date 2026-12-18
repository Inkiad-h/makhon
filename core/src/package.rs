//! Running from the Microsoft Store (MSIX) package.
//!
//! Inside the package Windows gives Makhon a package identity, and two things change:
//! * "Start with Windows" is a startup task declared in the package manifest, not the Run
//!   registry key (writes to it are virtualized and never reach Windows). The settings app
//!   switches the task on and off; the core leaves the Run key alone.
//! * The startup task starts makhon.exe with no arguments, so the core asks Windows how it
//!   was started instead of looking for `--background`.

use std::sync::OnceLock;

use windows::ApplicationModel::Activation::ActivationKind;
use windows::ApplicationModel::AppInstance;
use windows_sys::Win32::Foundation::APPMODEL_ERROR_NO_PACKAGE;
use windows_sys::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
use windows_sys::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

/// True when this process runs from an installed MSIX package (the Store build).
pub fn is_packaged() -> bool {
    static PACKAGED: OnceLock<bool> = OnceLock::new();
    *PACKAGED.get_or_init(|| {
        let mut len = 0u32;
        // With no buffer this fails with ERROR_INSUFFICIENT_BUFFER when there is a package.
        let err = unsafe { GetCurrentPackageFullName(&mut len, std::ptr::null_mut()) };
        err != APPMODEL_ERROR_NO_PACKAGE
    })
}

/// True when Windows started this process through the package's startup task (at sign-in).
pub fn started_by_startup_task() -> bool {
    if !is_packaged() {
        return false;
    }
    // WinRT needs COM; use a short-lived MTA thread so the main thread's apartment (it shows
    // the tray icon and calls ShellExecute) is left as it was.
    std::thread::spawn(|| {
        let hr = unsafe { CoInitializeEx(std::ptr::null(), COINIT_MULTITHREADED as u32) };
        let kind = AppInstance::GetActivatedEventArgs().and_then(|args| args.Kind());
        if hr >= 0 {
            unsafe { CoUninitialize() };
        }
        matches!(kind, Ok(ActivationKind::StartupTask))
    })
    .join()
    .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_runs_are_not_packaged() {
        assert!(!is_packaged());
        assert!(!started_by_startup_task());
    }
}
