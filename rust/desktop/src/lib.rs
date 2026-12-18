//! XENUS desktop services implemented in Rust over the stable C ABI.
//!
//! The crate is an in-process library: no daemon, no worker thread and no
//! permanent polling loop.  The shell calls `xenus_desktop_tick()` from its
//! existing event loop and passes X11 events through `xenus_desktop_event()`.
//!
//! Unsupported hardware or host facilities are reported as unavailable; no
//! component fabricates state or claims a control operation succeeded.

#![allow(clippy::missing_safety_doc)]

pub mod clipboard;
pub mod config;
pub mod dialog;
pub mod fsops;
pub mod notify;
pub mod panel;
pub mod session;
pub mod settings;
pub mod tray;
pub mod util;
pub mod wallpaper;
pub mod x11;
