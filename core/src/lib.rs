//! Makhon core: the always-running scroll engine.
//!
//! Threads:
//! * **hook** (`hook.rs`): low-level mouse hook; decides in microseconds whether to take a
//!   wheel event and hands it to the engine through a lock-free ring.
//! * **engine** (`engine.rs`): physics per display frame, `SendInput` out.
//! * **main** (`app.rs`): tray icon, Raw Input, settings reloads, watchdog, shortcuts and
//!   the on-screen note (`osd.rs`).
//!
//! Going online for updates happens in a separate, short-lived process (`update.rs`).

pub mod app;
pub mod devices;
pub mod engine;
pub mod hook;
pub mod log;
pub mod osd;
pub mod package;
pub mod physics;
pub mod ring;
pub mod settings;
pub mod shared;
pub mod update;
pub mod win;
