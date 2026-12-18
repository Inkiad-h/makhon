//! Updates from GitHub releases.
//!
//! **The engine itself never goes online.** Only `makhon.exe --update <what>`, a separate
//! short-lived process, does: started by the settings window, or by the engine's `Ticker` when
//! the user turned updates on (`settings.updates`; off by default).
//!
//! * `check`: is there a newer version?
//! * `fetch`: check, then download and verify its installer.
//! * `install`: fetch, then hand over to a copy of this exe outside the app folder, because
//!   the installer replaces this one. The copy runs `apply`.
//! * `apply`: keep a copy of the app and of the user's files, run the installer silently, start
//!   the new version and check that it works. If anything is wrong, put everything back.
//! * `recover`: after a power cut during `apply`, put everything back (from RunOnce).
//!
//! Each release carries `makhon-update.txt`: an ECDSA P-256 signature in hex on the first line,
//! then JSON with the version and each installer's size and SHA-256. Nothing is run unless the
//! signature matches the key in `core/update-key.txt` and the installer matches the JSON. The
//! version is part of what is signed, so an old installer can't be passed off as a new one.
//!
//! Progress is written to `%LOCALAPPDATA%\Makhon\update.json` for the settings window.

use std::io::Read;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use windows_sys::Win32::Foundation::{
    CloseHandle, HWND, INVALID_HANDLE_VALUE, LPARAM, WAIT_ABANDONED, WAIT_OBJECT_0,
};
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::Security::Cryptography::*;
use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::System::Threading::{
    CreateMutexW, OpenProcess, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowW, GetWindowThreadProcessId, PostMessageW, WM_CLOSE,
};
use windows_sys::core::BOOL;

use crate::settings::{config_dir, state_dir};
use crate::shared::{CORE_WINDOW_CLASS, msg};
use crate::win::{from_wide, process_path, wide};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

// Only a build made for testing sets these two; they can't be changed at run time.
const BASE: &str = match option_env!("MAKHON_TEST_UPDATE_BASE") {
    Some(url) => url,
    None => "https://github.com/Inkiad-h/makhon/releases",
};
const PUBLIC_KEY: &str = match option_env!("MAKHON_TEST_UPDATE_KEY") {
    Some(key) => key,
    None => include_str!("../update-key.txt"),
};
/// What installer/makhon.iss registers itself as.
const UNINSTALL_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{6F0C2E7A-8B9B-4C5E-9E2B-4D61A3B7C0F1}_is1";
const RUN_ONCE_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce";
const RUN_ONCE_VALUE: &str = "Makhon.Update";
const MUTEX: &str = "Local\\Makhon.Update";
const SETTINGS_EXE: &str = "settings\\Makhon.Settings.exe";

const HOUR: u64 = 3600;
const MAX_INSTALLER: u64 = 300 << 20;

// ---- what the settings window sees --------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Status {
    /// "", "checking", "current", "available", "downloading", "ready", "installing",
    /// "updated" or "failed".
    pub status: String,
    /// The version on offer, or the one just installed.
    pub version: String,
    /// The version a finished update came from.
    pub from: String,
    /// Download progress, %.
    pub progress: u32,
    /// Why the last check or update failed, in words for the user.
    pub error: String,
    /// Unix seconds.
    pub checked_at: u64,
    pub next_check: u64,
    /// This version was tried and didn't work: don't try it again without being asked.
    pub failed_version: String,
}

fn status_path() -> PathBuf {
    state_dir().join("update.json")
}

pub fn read_status() -> Status {
    std::fs::read_to_string(status_path())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn write_status(s: &Status) {
    let _ = std::fs::create_dir_all(state_dir());
    let tmp = state_dir().join("update.json.tmp");
    if let Ok(text) = serde_json::to_string_pretty(s)
        && std::fs::write(&tmp, text).is_ok()
    {
        let _ = std::fs::rename(&tmp, status_path());
    }
}

pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

// ---- how this copy was installed ----------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// By the installer: can update itself.
    Installed,
    /// Unzipped somewhere: only told about updates.
    Portable,
    /// From the Microsoft Store, which updates it.
    Store,
}

fn same_dir(a: &str, b: &str) -> bool {
    let tidy = |s: &str| s.trim_end_matches('\\').to_lowercase();
    !a.is_empty() && tidy(a) == tidy(b)
}

fn own_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
        .unwrap_or_default()
}

pub fn origin() -> Origin {
    if crate::package::is_packaged() {
        return Origin::Store;
    }
    match reg_read(UNINSTALL_KEY, "InstallLocation") {
        Some(at) if same_dir(&at, &own_dir().to_string_lossy()) => Origin::Installed,
        _ => Origin::Portable,
    }
}

fn reg_read(key: &str, value: &str) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut size = std::mem::size_of_val(&buf) as u32;
    let err = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            wide(value).as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        )
    };
    (err == 0).then(|| from_wide(&buf))
}

fn reg_write(key: &str, value: &str, text: &str) -> bool {
    let data = wide(text);
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            wide(value).as_ptr(),
            REG_SZ,
            data.as_ptr().cast(),
            (data.len() * 2) as u32,
        ) == 0
    }
}

fn reg_delete(key: &str, value: &str) {
    unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(value).as_ptr()) };
}

// ---- the signed release file --------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Installer {
    pub name: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Release {
    pub app: String,
    pub version: String,
    pub x64: Installer,
    pub arm64: Installer,
}

impl Release {
    /// The installer for this build of Makhon.
    pub fn installer(&self) -> &Installer {
        if cfg!(target_arch = "aarch64") {
            &self.arm64
        } else {
            &self.x64
        }
    }
}

/// "0.1.2" -> (0, 1, 2). Nothing else is a version.
pub fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let number = |p: &str| -> Option<u32> {
        let digits = !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
        digits.then(|| p.parse().ok()).flatten()
    };
    let mut parts = s.split('.');
    let v = (
        number(parts.next()?)?,
        number(parts.next()?)?,
        number(parts.next()?)?,
    );
    parts.next().is_none().then_some(v)
}

pub fn is_newer(version: &str, than: &str) -> bool {
    matches!((parse_version(version), parse_version(than)), (Some(a), Some(b)) if a > b)
}

fn from_hex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim().as_bytes();
    if !s.len().is_multiple_of(2) {
        return None;
    }
    s.chunks(2)
        .map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok())
        .collect()
}

fn sha256(data: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    let ok = unsafe {
        BCryptHash(
            BCRYPT_SHA256_ALG_HANDLE,
            std::ptr::null(),
            0,
            data.as_ptr(),
            data.len() as u32,
            out.as_mut_ptr(),
            32,
        )
    };
    assert!(ok == 0, "SHA-256 is not available");
    out
}

/// ECDSA P-256 over SHA-256, with Windows' own implementation.
fn signed_by(key: &[u8], data: &[u8], signature: &[u8]) -> bool {
    if key.len() != 64 || signature.len() != 64 {
        return false;
    }
    // BCRYPT_ECCKEY_BLOB: "ECS1", the size of one coordinate, then X and Y.
    let mut blob = b"ECS1".to_vec();
    blob.extend(32u32.to_le_bytes());
    blob.extend(key);
    let hash = sha256(data);
    unsafe {
        let mut alg = std::ptr::null_mut();
        if BCryptOpenAlgorithmProvider(&mut alg, BCRYPT_ECDSA_P256_ALGORITHM, std::ptr::null(), 0)
            != 0
        {
            return false;
        }
        let mut handle = std::ptr::null_mut();
        let mut ok = false;
        if BCryptImportKeyPair(
            alg,
            std::ptr::null_mut(),
            BCRYPT_ECCPUBLIC_BLOB,
            &mut handle,
            blob.as_ptr(),
            blob.len() as u32,
            0,
        ) == 0
        {
            ok = BCryptVerifySignature(
                handle,
                std::ptr::null(),
                hash.as_ptr(),
                32,
                signature.as_ptr(),
                64,
                0,
            ) == 0;
            BCryptDestroyKey(handle);
        }
        BCryptCloseAlgorithmProvider(alg, 0);
        ok
    }
}

/// The release in a `makhon-update.txt`, if `key` (hex) signed it and it makes sense.
fn read_release(text: &str, key: &str) -> Option<Release> {
    let (signature, json) = text.split_once('\n')?;
    if !signed_by(&from_hex(key)?, json.as_bytes(), &from_hex(signature)?) {
        return None;
    }
    let r: Release = serde_json::from_str(json).ok()?;
    let sane = |i: &Installer| {
        i.size <= MAX_INSTALLER
            && i.name.ends_with(".exe")
            && i.name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
    };
    (r.app == "makhon" && parse_version(&r.version).is_some() && sane(&r.x64) && sane(&r.arm64))
        .then_some(r)
}

fn matches(data: &[u8], want: &Installer) -> bool {
    data.len() as u64 == want.size
        && from_hex(&want.sha256).is_some_and(|h| h == sha256(data).as_slice())
}

// ---- going online -------------------------------------------------------------------------

#[derive(Debug, PartialEq)]
enum NetError {
    /// The server answered with this code.
    Http(u32),
    Offline,
    TooBig,
}

struct Net(*mut core::ffi::c_void);
impl Drop for Net {
    fn drop(&mut self) {
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// An answered request. The fields close in this order.
struct Answer {
    request: Net,
    _connection: Net,
    _session: Net,
    code: u32,
}

/// GET with Windows' own HTTP client (system proxy and certificates). It follows redirects, if
/// asked to, but never from https to http. Sends nothing but the address and "Makhon" as the
/// program name.
fn request(url: &str, follow: bool) -> Result<Answer, NetError> {
    let (secure, rest) = match (url.strip_prefix("https://"), url.strip_prefix("http://")) {
        (Some(r), _) => (true, r),
        // Only a test build can have such an address.
        (_, Some(r)) => (false, r),
        _ => return Err(NetError::Offline),
    };
    let (host, path) = rest.split_once('/').ok_or(NetError::Offline)?;
    let (host, port) = match host.split_once(':') {
        Some((h, p)) => (h, p.parse().unwrap_or(443)),
        None => (host, if secure { 443 } else { 80 }),
    };
    let handle = |h: *mut core::ffi::c_void| {
        if h.is_null() {
            Err(NetError::Offline)
        } else {
            Ok(Net(h))
        }
    };
    unsafe {
        let session = handle(WinHttpOpen(
            wide("Makhon").as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        ))?;
        WinHttpSetTimeouts(session.0, 15_000, 15_000, 30_000, 30_000);
        let connection = handle(WinHttpConnect(session.0, wide(host).as_ptr(), port, 0))?;
        let request = handle(WinHttpOpenRequest(
            connection.0,
            wide("GET").as_ptr(),
            wide(&format!("/{path}")).as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            if secure { WINHTTP_FLAG_SECURE } else { 0 },
        ))?;
        if !follow {
            let off = WINHTTP_DISABLE_REDIRECTS;
            WinHttpSetOption(
                request.0,
                WINHTTP_OPTION_DISABLE_FEATURE,
                (&off as *const u32).cast(),
                4,
            );
        }
        if WinHttpSendRequest(request.0, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(request.0, std::ptr::null_mut()) == 0
        {
            return Err(NetError::Offline);
        }
        let mut code = 0u32;
        let mut size = 4u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            (&mut code as *mut u32).cast(),
            &mut size,
            std::ptr::null_mut(),
        );
        Ok(Answer {
            request,
            _connection: connection,
            _session: session,
            code,
        })
    }
}

fn download(url: &str, limit: u64, mut progress: impl FnMut(u64)) -> Result<Vec<u8>, NetError> {
    let Answer { request, code, .. } = &request(url, true)?;
    if *code != 200 {
        return Err(NetError::Http(*code));
    }
    unsafe {
        let mut out = Vec::new();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let mut n = 0u32;
            if WinHttpReadData(request.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n) == 0 {
                return Err(NetError::Offline);
            }
            if n == 0 {
                return Ok(out);
            }
            if out.len() as u64 + n as u64 > limit {
                return Err(NetError::TooBig);
            }
            out.extend_from_slice(&buf[..n as usize]);
            progress(out.len() as u64);
        }
    }
}

/// The version of the newest release, from where GitHub sends `releases/latest`:
/// `.../releases/tag/v0.1.1`. Not signed, so only good for saying there is nothing newer.
fn newest_release() -> Option<String> {
    let answer = request(&format!("{BASE}/latest"), false).ok()?;
    let mut buf = [0u16; 1024];
    let mut size = std::mem::size_of_val(&buf) as u32;
    let found = unsafe {
        WinHttpQueryHeaders(
            answer.request.0,
            WINHTTP_QUERY_LOCATION,
            std::ptr::null(),
            buf.as_mut_ptr().cast(),
            &mut size,
            std::ptr::null_mut(),
        )
    };
    if found == 0 {
        return None;
    }
    version_in_tag_url(&from_wide(&buf))
}

fn version_in_tag_url(url: &str) -> Option<String> {
    let (_, version) = url.rsplit_once("/tag/v")?;
    parse_version(version).map(|_| version.to_string())
}

// ---- check and fetch ----------------------------------------------------------------------

fn updates_dir() -> PathBuf {
    state_dir().join("updates")
}
fn release_path() -> PathBuf {
    updates_dir().join("makhon-update.txt")
}
fn installer_path() -> PathBuf {
    updates_dir().join("Makhon-Setup.exe")
}
fn updater_path() -> PathBuf {
    updates_dir().join("makhon-updater.exe")
}
fn previous_dir() -> PathBuf {
    updates_dir().join("previous")
}
fn journal_path() -> PathBuf {
    updates_dir().join("in-progress.json")
}

/// The newer release, if there is one. Saves what it learned in `status`.
fn check(status: &mut Status) -> Result<Option<Release>, String> {
    status.status = "checking".into();
    status.error.clear();
    status.checked_at = unix_now();
    status.next_check = status.checked_at + HOUR; // until this one has worked
    write_status(status);

    let url = format!("{BASE}/latest/download/makhon-update.txt");
    let text = match download(&url, 64 * 1024, |_| {}) {
        Ok(t) => String::from_utf8(t).unwrap_or_default(),
        // The newest release has no update file: it is from before there were any, or its files
        // are still being built.
        Err(NetError::Http(404)) => {
            return match newest_release() {
                Some(v) if is_newer(&v, VERSION) => Err(format!(
                    "Makhon {v} is out, but isn't ready to install from here yet. Try again later."
                )),
                Some(_) => Ok(up_to_date(status)),
                None => Err(
                    "There's no update information on GitHub right now. Try again later.".into(),
                ),
            };
        }
        Err(NetError::Http(code)) => {
            return Err(format!(
                "GitHub answered with error {code}. Try again later."
            ));
        }
        Err(_) => return Err("Couldn't reach GitHub. Check your internet connection.".into()),
    };
    let Some(release) = read_release(&text, PUBLIC_KEY) else {
        return Err(
            "The update information isn't signed by Makhon's developer, so it was ignored.".into(),
        );
    };
    if !is_newer(&release.version, VERSION) {
        return Ok(up_to_date(status));
    }
    status.next_check = status.checked_at + 24 * HOUR;
    status.version = release.version.clone();
    status.status = "available".into();
    let _ = std::fs::create_dir_all(updates_dir());
    std::fs::write(release_path(), text).map_err(|e| format!("Couldn't save the update. {e}"))?;
    Ok(Some(release))
}

fn up_to_date(status: &mut Status) -> Option<Release> {
    status.next_check = status.checked_at + 24 * HOUR;
    status.status = "current".into();
    status.version.clear();
    let _ = std::fs::remove_file(installer_path());
    None
}

/// Download the installer for `release`, unless it's here already.
fn fetch(status: &mut Status, release: &Release) -> Result<(), String> {
    let want = release.installer();
    if !std::fs::read(installer_path()).is_ok_and(|d| matches(&d, want)) {
        status.status = "downloading".into();
        status.progress = 0;
        write_status(status);
        let url = format!("{BASE}/download/v{}/{}", release.version, want.name);
        let data = download(&url, want.size, |n| {
            let percent = (n * 100 / want.size.max(1)) as u32;
            if percent >= status.progress + 2 {
                status.progress = percent;
                write_status(status);
            }
        })
        .map_err(|e| match e {
            NetError::Http(code) => format!("The download failed (error {code}). Try again later."),
            NetError::TooBig => "The download isn't the file that was signed.".into(),
            NetError::Offline => "The download was interrupted. Try again.".to_string(),
        })?;
        if !matches(&data, want) {
            return Err("The download is damaged, so it was thrown away. Try again.".into());
        }
        let part = installer_path().with_extension("part");
        std::fs::write(&part, data)
            .and_then(|()| std::fs::rename(&part, installer_path()))
            .map_err(|e| format!("Couldn't save the update. {e}"))?;
    }
    status.status = "ready".into();
    status.progress = 100;
    Ok(())
}

// ---- running as --update --------------------------------------------------------------------

/// Only one `--update` at a time. Windows lets go of it when the process ends.
fn take_lock(wait: Duration) -> bool {
    unsafe {
        let m = CreateMutexW(std::ptr::null(), 0, wide(MUTEX).as_ptr());
        !m.is_null()
            && matches!(
                WaitForSingleObject(m, wait.as_millis() as u32),
                WAIT_OBJECT_0 | WAIT_ABANDONED
            )
    }
}

/// `makhon.exe --update <what> [--auto] [--reopen]`. Returns the exit code.
pub fn run(args: &[String]) -> i32 {
    let what = args.first().map(String::as_str).unwrap_or_default();
    let has = |f: &str| args.iter().any(|a| a == f);
    if crate::package::is_packaged() {
        return 1;
    }
    match what {
        "check" | "fetch" | "install" => {
            if !take_lock(Duration::ZERO) {
                return 2;
            }
            get(what, has("--auto"), has("--reopen"))
        }
        "apply" | "recover" => {
            if !take_lock(Duration::from_secs(30)) {
                return 2;
            }
            if what == "apply" {
                apply(has("--reopen"))
            } else {
                recover()
            }
        }
        _ => 1,
    }
}

/// Continue in the copy of this exe that lives outside the app folder.
fn hand_over(args: &[&str]) -> std::io::Result<()> {
    Command::new(updater_path())
        .arg("--update")
        .args(args)
        .current_dir(updates_dir()) // not the app's folder, which must be free to replace
        .spawn()
        .map(|_| ())
}

fn get(what: &str, auto: bool, reopen: bool) -> i32 {
    if journal_path().exists() {
        // An update was cut short and nothing has undone it yet.
        return i32::from(hand_over(&["recover"]).is_err());
    }
    let mut status = read_status();
    let result = (|| {
        let Some(release) = check(&mut status)? else {
            return Ok(());
        };
        let again = auto && status.failed_version == release.version;
        if what == "check" || again || origin() != Origin::Installed {
            return Ok(());
        }
        fetch(&mut status, &release)?;
        if what == "install" {
            status.status = "installing".into();
            write_status(&status);
            let args: &[&str] = if reopen {
                &["apply", "--reopen"]
            } else {
                &["apply"]
            };
            std::env::current_exe()
                .and_then(|me| std::fs::copy(me, updater_path()))
                .and_then(|_| hand_over(args))
                .map_err(|e| format!("Couldn't start the update. {e}"))?;
        }
        Ok(())
    })();
    if let Err(e) = &result {
        status.status = "failed".into();
        status.error = String::clone(e);
    }
    write_status(&status);
    i32::from(result.is_err())
}

// ---- installing -----------------------------------------------------------------------------

/// Everything needed to undo an update, kept on disk while one is running.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Journal {
    app: PathBuf,
    from: String,
    to: String,
    /// Copies of the user's files.
    user: PathBuf,
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let dest = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &dest)?;
        } else {
            std::fs::copy(entry.path(), dest)?;
        }
    }
    Ok(())
}

fn wait_for(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + limit;
    loop {
        if done() {
            return true;
        }
        if Instant::now() > end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Running programs called `exe`, from `dir` or below.
fn processes(exe: &str, dir: &Path) -> Vec<u32> {
    let mut found = Vec::new();
    let dir = format!("{}\\", dir.to_string_lossy().trim_end_matches('\\')).to_lowercase();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return found;
        }
        let mut p: PROCESSENTRY32W = std::mem::zeroed();
        p.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snap, &mut p) != 0;
        while more {
            if from_wide(&p.szExeFile).eq_ignore_ascii_case(exe)
                && process_path(p.th32ProcessID)
                    .is_some_and(|path| path.to_lowercase().starts_with(&dir))
            {
                found.push(p.th32ProcessID);
            }
            more = Process32NextW(snap, &mut p) != 0;
        }
        CloseHandle(snap);
    }
    found
}

fn settings_window_open(app: &Path) -> bool {
    !processes("Makhon.Settings.exe", app).is_empty()
}

/// Close the settings window the way its X button does, so it saves first.
fn close_settings(app: &Path) -> bool {
    unsafe extern "system" fn close(hwnd: HWND, pids: LPARAM) -> BOOL {
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if (*(pids as *const Vec<u32>)).contains(&pid) {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
        }
        1
    }
    let pids = processes("Makhon.Settings.exe", app);
    if pids.is_empty() {
        return true;
    }
    unsafe { EnumWindows(Some(close), &raw const pids as LPARAM) };
    wait_for(Duration::from_secs(15), || !settings_window_open(app))
}

fn engine_running() -> bool {
    !unsafe { FindWindowW(wide(CORE_WINDOW_CLASS).as_ptr(), std::ptr::null()) }.is_null()
}

fn quit_engine(app: &Path) -> bool {
    crate::app::post_to_running(msg::QUIT);
    let gone = || !engine_running() && processes("makhon.exe", app).is_empty();
    if wait_for(Duration::from_secs(10), gone) {
        return true;
    }
    for pid in processes("makhon.exe", app) {
        unsafe {
            let p = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if !p.is_null() {
                TerminateProcess(p, 1);
                CloseHandle(p);
            }
        }
    }
    wait_for(Duration::from_secs(5), gone)
}

fn start_engine(app: &Path, args: &[&str]) {
    let _ = Command::new(app.join("makhon.exe"))
        .args(args)
        .current_dir(app)
        .spawn();
}

/// The files that are the user's, in `%APPDATA%\Makhon`.
const USER_FILES: [&str; 2] = ["settings.json", "appearance.txt"];
const KEEP_BACKUPS: usize = 5;

/// Copy the user's files aside, and check the copies.
fn back_up_user_files(to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for name in USER_FILES {
        let file = config_dir().join(name);
        if !file.exists() {
            continue;
        }
        let data = std::fs::read(&file)?;
        std::fs::write(to.join(name), &data)?;
        if std::fs::read(to.join(name))? != data {
            return Err(std::io::Error::other("the copy differs"));
        }
    }
    Ok(())
}

fn restore_user_files(from: &Path) -> std::io::Result<()> {
    for name in USER_FILES {
        let copy = from.join(name);
        if !copy.exists() {
            continue;
        }
        let data = std::fs::read(copy)?;
        let file = config_dir().join(name);
        if std::fs::read(&file).is_ok_and(|now| now == data) {
            continue;
        }
        let tmp = file.with_extension("restore");
        std::fs::write(&tmp, data)?;
        std::fs::rename(tmp, file)?;
    }
    Ok(())
}

/// After starting the new version: is everything the user had still there?
fn user_files_intact(backup: &Path) -> bool {
    let json = |p: PathBuf| -> Option<serde_json::Value> {
        serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()
    };
    if backup.join("appearance.txt").exists() && !config_dir().join("appearance.txt").exists() {
        return false;
    }
    let Some(before) = json(backup.join("settings.json")) else {
        return true; // there were no readable settings to lose
    };
    let Some(after) = json(config_dir().join("settings.json")) else {
        return false;
    };
    let count = |v: &serde_json::Value, k: &str| v[k].as_array().map_or(0, Vec::len);
    ["apps", "devices"]
        .iter()
        .all(|k| count(&after, k) >= count(&before, k))
}

fn prune_backups(dir: &Path) {
    let mut all: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    all.sort();
    while all.len() > KEEP_BACKUPS {
        let _ = std::fs::remove_dir_all(all.remove(0).1);
    }
}

fn apply(reopen: bool) -> i32 {
    let mut status = read_status();
    let app = PathBuf::from(reg_read(UNINSTALL_KEY, "InstallLocation").unwrap_or_default());
    let result = install(&app, &mut status);
    if let Err(e) = &result {
        status.status = "failed".into();
        status.error = String::clone(e);
    }
    write_status(&status);
    // Whatever happened, leave the user with a running Makhon.
    if !engine_running() && app.join("makhon.exe").exists() {
        start_engine(&app, &["--background"]);
    }
    if reopen {
        let _ = Command::new(app.join(SETTINGS_EXE))
            .args(["--page", "settings"])
            .spawn();
    }
    i32::from(result.is_err())
}

fn install(app: &Path, status: &mut Status) -> Result<(), String> {
    const UNCHANGED: &str = "Nothing was changed.";
    if !app.join("makhon.exe").exists() || !app.join(SETTINGS_EXE).exists() {
        return Err(format!("Makhon's folder wasn't found. {UNCHANGED}"));
    }
    let release = std::fs::read_to_string(release_path())
        .ok()
        .and_then(|t| read_release(&t, PUBLIC_KEY))
        .filter(|r| is_newer(&r.version, VERSION))
        .ok_or_else(|| format!("The update information is missing. {UNCHANGED}"))?;

    // Check the installer once more, and keep it open so it can't be changed until it has run.
    let mut setup = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(installer_path())
        .map_err(|e| format!("Couldn't open the update. {e} {UNCHANGED}"))?;
    let mut data = Vec::new();
    let _ = setup.read_to_end(&mut data);
    if !matches(&data, release.installer()) {
        return Err(format!("The downloaded update was changed. {UNCHANGED}"));
    }
    drop(data);

    status.status = "installing".into();
    status.version = release.version.clone();
    status.error.clear();
    write_status(status);

    // While everything still runs: a copy of the app.
    let _ = std::fs::remove_dir_all(previous_dir());
    copy_dir(app, &previous_dir()).map_err(|e| {
        let _ = std::fs::remove_dir_all(previous_dir());
        format!("Couldn't keep a copy of this version. {e} {UNCHANGED}")
    })?;

    if !close_settings(app) {
        return Err(format!("The settings window didn't close. {UNCHANGED}"));
    }
    if !quit_engine(app) {
        return Err(format!("Makhon didn't quit. {UNCHANGED}"));
    }

    // Nothing writes to the user's files now.
    let backups = state_dir().join("backups");
    let journal = Journal {
        app: app.to_path_buf(),
        from: VERSION.into(),
        to: release.version.clone(),
        user: backups.join(format!("{VERSION}-to-{}-{}", release.version, unix_now())),
    };
    back_up_user_files(&journal.user)
        .map_err(|e| format!("Couldn't back up your settings. {e} {UNCHANGED}"))?;
    prune_backups(&backups);

    // From here on a power cut could leave half an app, so write down how to undo it.
    serde_json::to_vec(&journal)
        .map_err(std::io::Error::other)
        .and_then(|j| std::fs::write(journal_path(), j))
        .map_err(|e| format!("Couldn't prepare the update. {e} {UNCHANGED}"))?;
    reg_write(
        RUN_ONCE_KEY,
        RUN_ONCE_VALUE,
        &format!("\"{}\" --update recover", updater_path().display()),
    );

    match run_installer(app).and_then(|()| try_new_version(&journal)) {
        Ok(()) => {
            forget_journal();
            drop(setup);
            let _ = std::fs::remove_dir_all(previous_dir());
            let _ = std::fs::remove_file(installer_path());
            let _ = std::fs::remove_file(release_path());
            status.status = "updated".into();
            status.from = VERSION.into();
            status.failed_version.clear();
            Ok(())
        }
        Err(why) => {
            status.failed_version = release.version;
            Err(match roll_back(&journal, false) {
                Ok(()) => format!("{why} Makhon {VERSION} and your settings were put back."),
                Err(e) => format!(
                    "{why} Putting {VERSION} back failed too ({e}). Please install Makhon again; \
                     your settings are safe."
                ),
            })
        }
    }
}

fn run_installer(app: &Path) -> Result<(), String> {
    let mut setup = Command::new(installer_path())
        .args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"])
        .raw_arg(format!("/DIR=\"{}\"", app.display()))
        .raw_arg(format!(
            "/LOG=\"{}\"",
            updates_dir().join("setup.log").display()
        ))
        .spawn()
        .map_err(|e| format!("The installer didn't start. {e}"))?;
    let mut code = None;
    wait_for(Duration::from_secs(600), || {
        code = setup.try_wait().ok().flatten();
        code.is_some()
    });
    match code {
        Some(c) if c.success() => Ok(()),
        Some(c) => Err(format!(
            "The installer stopped with error {}.",
            c.code().unwrap_or(-1)
        )),
        None => {
            let _ = setup.kill();
            let _ = setup.wait();
            Err("The installer took too long.".into())
        }
    }
}

/// Start what was just installed and make sure it runs, is the right version and has kept the
/// user's settings.
fn try_new_version(j: &Journal) -> Result<(), String> {
    if !j.app.join(SETTINGS_EXE).exists() {
        return Err("The new version is incomplete.".into());
    }
    let set_aside = || {
        std::fs::metadata(config_dir().join("settings.json.broken"))
            .and_then(|m| m.modified())
            .ok()
    };
    let before = set_aside();
    let _ = std::fs::remove_file(state_dir().join("state.json"));
    start_engine(&j.app, &["--background", "--updated"]);
    let up = || {
        let state: serde_json::Value = std::fs::read(state_dir().join("state.json"))
            .ok()
            .and_then(|t| serde_json::from_slice(&t).ok())
            .unwrap_or_default();
        state["coreVersion"] == j.to.as_str() && engine_running()
    };
    if !wait_for(Duration::from_secs(30), up) {
        return Err(format!("Makhon {} didn't start.", j.to));
    }
    std::thread::sleep(Duration::from_secs(3));
    if !wait_for(Duration::from_secs(2), up) {
        return Err(format!("Makhon {} stopped right after starting.", j.to));
    }
    if set_aside() != before || !user_files_intact(&j.user) {
        return Err(format!("Makhon {} couldn't read your settings.", j.to));
    }
    Ok(())
}

fn forget_journal() {
    let _ = std::fs::remove_file(journal_path());
    reg_delete(RUN_ONCE_KEY, RUN_ONCE_VALUE);
}

/// Put the app and the user's files back the way they were. Can be run again if it fails.
/// An installer that was cut off leaves the file it was writing: `is-XXXXX.tmp`.
fn remove_setup_leftovers(dir: &Path) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name.starts_with("is-") && name.ends_with(".tmp") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

fn roll_back(j: &Journal, keep_intact: bool) -> Result<(), String> {
    close_settings(&j.app);
    quit_engine(&j.app);
    // Over what's there; files only the new version has do no harm.
    copy_dir(&previous_dir(), &j.app).map_err(|e| e.to_string())?;
    remove_setup_leftovers(&j.app);
    remove_setup_leftovers(&j.app.join("settings"));
    reg_write(UNINSTALL_KEY, "DisplayVersion", &j.from);
    // After an interruption the user may have changed settings since: those are newer than the
    // backup, so leave them unless something is missing.
    if !(keep_intact && user_files_intact(&j.user)) {
        restore_user_files(&j.user).map_err(|e| e.to_string())?;
    }
    forget_journal();
    let _ = std::fs::remove_dir_all(previous_dir());
    start_engine(&j.app, &["--background"]);
    Ok(())
}

fn recover() -> i32 {
    let journal = std::fs::read(journal_path())
        .ok()
        .and_then(|t| serde_json::from_slice::<Journal>(&t).ok());
    let Some(j) = journal else {
        forget_journal();
        return 0;
    };
    let mut status = read_status();
    status.status = "failed".into();
    status.version = j.to.clone();
    let result = roll_back(&j, true);
    status.error = match &result {
        Ok(()) => format!(
            "The update was interrupted. Makhon {} and your settings were put back.",
            j.from
        ),
        Err(e) => format!(
            "The update was interrupted ({e}). Please install Makhon again; your settings are safe."
        ),
    };
    write_status(&status);
    i32::from(result.is_err())
}

// ---- the engine's side ------------------------------------------------------------------------

/// What the engine should do after a tick.
#[derive(Debug, Default, PartialEq)]
pub struct Todo {
    /// Run `makhon.exe --update <these>`.
    pub run: Option<&'static [&'static str]>,
    /// Tell the user about this version (once).
    pub tell: Option<String>,
}

/// Away this many minutes in a row before an update installs by itself.
const AWAY_MINUTES: u32 = 5;

/// Decides once a minute, on the engine's main thread. Does nothing while updates are off.
#[derive(Default)]
pub struct Ticker {
    minutes: u32,
    away: u32,
    last_run: Option<u32>,
    /// A newer version, for the tray menu.
    pub offer: Option<String>,
}

pub struct Now<'a> {
    pub mode: &'a str,
    pub origin: Origin,
    pub status: &'a Status,
    pub unix: u64,
    /// No input for a minute and nothing fullscreen.
    pub away: bool,
    pub settings_open: bool,
    /// The version the user was last told about.
    pub told: &'a str,
}

/// Anything but these two words means off.
pub fn is_on(mode: &str) -> bool {
    matches!(mode, "auto" | "notify")
}

impl Ticker {
    /// The PC just woke up: whoever did that is here, even if Windows hasn't seen input yet.
    pub fn woke(&mut self) {
        self.away = 0;
    }

    pub fn minute(&mut self, now: &Now) -> Todo {
        self.minutes += 1;
        self.away = if now.away { self.away + 1 } else { 0 };
        self.offer = None;
        let mut todo = Todo::default();
        if now.origin == Origin::Store || !is_on(now.mode) {
            return todo;
        }
        let auto = now.mode == "auto";
        let s = now.status;
        // One process every half hour at most, whatever goes wrong.
        let rested = self.last_run.is_none_or(|m| self.minutes - m >= 30);
        // Give sign-in two minutes of peace. A date far ahead means the clock was wrong.
        let due = s.next_check <= now.unix || s.next_check > now.unix + 48 * HOUR;
        if due && rested && self.minutes >= 2 {
            self.last_run = Some(self.minutes);
            todo.run = Some(if auto {
                &["fetch", "--auto"]
            } else {
                &["check"]
            });
            return todo;
        }
        if !is_newer(&s.version, VERSION) || s.status == "installing" {
            return todo;
        }
        self.offer = Some(s.version.clone());
        let by_itself = auto && now.origin == Origin::Installed && s.failed_version != s.version;
        if !by_itself {
            if now.told != s.version {
                todo.tell = Some(s.version.clone());
            }
        } else if s.status == "ready" && self.away >= AWAY_MINUTES && !now.settings_open {
            // If it doesn't work out, `failed_version` or the next status stops a repeat; after
            // a failure that changed nothing, wait for half a day's worth of patience.
            self.away = 0;
            self.last_run = Some(self.minutes);
            todo.run = Some(&["install", "--auto"]);
        }
        todo
    }
}

/// Seconds since the last key press or mouse movement.
pub fn idle_seconds() -> u32 {
    let mut info = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    unsafe {
        if GetLastInputInfo(&mut info) == 0 {
            return 0;
        }
        GetTickCount().wrapping_sub(info.dwTime) / 1000
    }
}

pub fn own_settings_open() -> bool {
    settings_window_open(&own_dir())
}

/// Start `makhon.exe --update ...` and don't wait for it.
pub fn spawn(args: &[&str]) {
    if let Ok(me) = std::env::current_exe() {
        let _ = Command::new(me).arg("--update").args(args).spawn();
    }
}

fn told_path() -> PathBuf {
    state_dir().join("update-seen.txt")
}

pub fn told() -> String {
    std::fs::read_to_string(told_path()).unwrap_or_default()
}

pub fn set_told(version: &str) {
    let _ = std::fs::write(told_path(), version);
}

/// After an update: remove the copy of makhon.exe that did it (fails while it still runs).
pub fn clean_up() {
    if !journal_path().exists() {
        let _ = std::fs::remove_file(updater_path());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Made by tools\sign-update.ps1 with a throwaway key.
    const KEY: &str = include_str!("../tests/update-test-key.txt");
    const SIGNED: &str = include_str!("../tests/update-test.txt");

    #[test]
    fn versions_compare_as_numbers() {
        assert!(is_newer("0.1.10", "0.1.9"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(!is_newer("0.1.1", "0.1.1"));
        assert!(!is_newer("0.1.0", "0.1.1"));
        for bad in [
            "",
            "1.2",
            "1.2.3.4",
            "v1.2.3",
            "1.2.x",
            "1.2.3-beta",
            "+1.2.3",
        ] {
            assert_eq!(parse_version(bad), None, "{bad}");
            assert!(!is_newer(bad, "0.0.1"));
        }
    }

    #[test]
    fn only_signed_releases_are_read() {
        let r = read_release(SIGNED, KEY).expect("the test file is signed");
        assert_eq!(r.version, "9.9.9");
        assert!(read_release(SIGNED, PUBLIC_KEY).is_none(), "another key");
        assert!(read_release(&SIGNED.replace("9.9.9", "9.9.8"), KEY).is_none());
        assert!(read_release("", KEY).is_none());
        let (signature, json) = SIGNED.split_once('\n').unwrap();
        for bad in [&signature[2..], "", "zz", &"00".repeat(64)] {
            assert!(read_release(&format!("{bad}\n{json}"), KEY).is_none());
        }
    }

    #[test]
    fn the_built_in_key_is_usable() {
        assert_eq!(from_hex(PUBLIC_KEY).map(|k| k.len()), Some(64));
    }

    #[test]
    fn the_newest_release_is_read_from_its_address() {
        let of = |u| version_in_tag_url(u);
        let tag = "https://github.com/Inkiad-h/makhon/releases/tag/v0.1.1";
        assert_eq!(of(tag).as_deref(), Some("0.1.1"));
        assert_eq!(of("https://github.com/Inkiad-h/makhon/releases"), None);
        assert_eq!(of("https://example.com/tag/v<b>"), None);
    }

    #[test]
    fn installers_must_match() {
        let i = Installer {
            name: "a.exe".into(),
            size: 3,
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
        };
        assert!(matches(b"abc", &i));
        assert!(!matches(b"abd", &i));
        assert!(!matches(b"abcd", &i));
    }

    fn status(status: &str, version: &str) -> Status {
        Status {
            status: status.into(),
            version: version.into(),
            next_check: 2000,
            ..Default::default()
        }
    }

    fn now<'a>(mode: &'a str, origin: Origin, status: &'a Status) -> Now<'a> {
        Now {
            mode,
            origin,
            status,
            unix: 1000,
            away: true,
            settings_open: false,
            told: "",
        }
    }

    #[test]
    fn off_and_store_never_do_anything() {
        let due = Status::default();
        for (mode, origin) in [
            ("off", Origin::Installed),
            ("", Origin::Installed),
            ("something new", Origin::Installed),
            ("auto", Origin::Store),
        ] {
            let mut t = Ticker::default();
            for _ in 0..100 {
                assert_eq!(t.minute(&now(mode, origin, &due)), Todo::default());
            }
        }
    }

    #[test]
    fn checks_when_due_but_not_over_and_over() {
        let due = Status::default();
        let mut t = Ticker::default();
        let n = now("auto", Origin::Installed, &due);
        let runs: Vec<u32> = (1..=70).filter(|_| t.minute(&n).run.is_some()).collect();
        assert_eq!(runs, [2, 32, 62]);

        let mut wrong_clock = status("current", "");
        wrong_clock.next_check = 1000 + 500 * HOUR;
        let mut t = Ticker::default();
        let n = now("notify", Origin::Installed, &wrong_clock);
        t.minute(&n);
        assert_eq!(t.minute(&n).run, Some(&["check"][..]));
    }

    #[test]
    fn installs_only_after_five_minutes_away() {
        let ready = status("ready", "99.0.0");
        let away = now("auto", Origin::Installed, &ready);
        let mut t = Ticker::default();
        for _ in 0..4 {
            assert_eq!(t.minute(&away).run, None);
        }
        t.woke();
        for _ in 0..4 {
            assert_eq!(t.minute(&away).run, None);
        }
        let mut open = now("auto", Origin::Installed, &ready);
        open.settings_open = true;
        assert_eq!(t.minute(&open).run, None, "settings window open");
        assert_eq!(t.minute(&away).run, Some(&["install", "--auto"][..]));
        assert_eq!(t.offer.as_deref(), Some("99.0.0"));
    }

    #[test]
    fn tells_instead_of_installing() {
        let offered = status("available", "99.0.0");
        let mut failed = status("ready", "99.0.0");
        failed.failed_version = "99.0.0".into();
        for (mode, origin, s) in [
            ("notify", Origin::Installed, &offered),
            ("auto", Origin::Portable, &offered),
            ("auto", Origin::Installed, &failed),
        ] {
            let mut t = Ticker::default();
            for _ in 0..10 {
                let todo = t.minute(&now(mode, origin, s));
                assert_eq!(todo.run, None);
                assert_eq!(todo.tell.as_deref(), Some("99.0.0"));
            }
            let mut n = now(mode, origin, s);
            n.told = "99.0.0";
            assert_eq!(t.minute(&n).tell, None, "only once");
        }
        // After updating, the old status no longer offers anything.
        let done = status("updated", VERSION);
        let mut t = Ticker::default();
        assert_eq!(
            t.minute(&now("auto", Origin::Installed, &done)),
            Todo::default()
        );
        assert_eq!(t.offer, None);
    }

    #[test]
    fn folders_compare_loosely() {
        assert!(same_dir("C:\\A\\Makhon\\", "c:\\a\\makhon"));
        assert!(!same_dir("", ""));
        assert!(!same_dir("C:\\A\\Makhon2", "C:\\A\\Makhon"));
    }
}
