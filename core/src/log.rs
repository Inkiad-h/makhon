//! Opt-in diagnostics, written to `%LOCALAPPDATA%\Makhon\makhon.log`:
//! * `MAKHON_LOG=1`: occasional events (hook reinstalled, settings reloaded, ...).
//! * `MAKHON_LOG=trace`: also a per-frame timeline, kept in memory (no I/O on the hot path)
//!   and written out when Makhon exits.

use std::io::Write;
use std::sync::Mutex;
use std::sync::OnceLock;

fn level() -> u8 {
    static L: OnceLock<u8> = OnceLock::new();
    *L.get_or_init(|| match std::env::var("MAKHON_LOG").as_deref() {
        Ok("trace") => 2,
        Ok(_) => 1,
        Err(_) => 0,
    })
}

fn file() -> Option<std::fs::File> {
    let dir = crate::settings::state_dir();
    let _ = std::fs::create_dir_all(&dir);
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("makhon.log"))
        .ok()
}

pub fn write(msg: &str) {
    if level() == 0 {
        return;
    }
    if let Some(mut f) = file() {
        let _ = writeln!(f, "[{:.4}] {msg}", crate::win::now());
    }
}

static TRACE: Mutex<Vec<(f64, &'static str, f64)>> = Mutex::new(Vec::new());

/// Record a timeline mark (only with MAKHON_LOG=trace). Cheap: no formatting, no I/O.
pub fn mark(what: &'static str, value: f64) {
    if level() < 2 {
        return;
    }
    let t = crate::win::now();
    if let Ok(mut v) = TRACE.lock()
        && v.len() < 200_000
    {
        v.push((t, what, value));
    }
}

/// Write the timeline out (called at exit).
pub fn flush_trace() {
    if level() < 2 {
        return;
    }
    let Some(mut f) = file() else { return };
    if let Ok(v) = TRACE.lock() {
        let mut out = String::with_capacity(v.len() * 32);
        for (t, what, value) in v.iter() {
            out.push_str(&format!("{t:.5} {what} {value}\n"));
        }
        let _ = f.write_all(out.as_bytes());
    }
}
