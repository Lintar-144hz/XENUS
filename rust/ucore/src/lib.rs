//! XENUS UCore - Rust implementation of the shared runtime substrate.
//!
//! Design contract preserved from the C implementation:
//! * in-process library, no daemon, no thread, no polling loop of its own;
//! * fixed-size snapshots, log ring and event ring;
//! * explicit lifecycle (`xenus_core_init` / `xenus_core_tick` / shutdown);
//! * no GC and no external crates.
//!
//! The only non-Rust part of the runtime is a four-line C shim for the
//! variadic `xenus_core_log()` format string, because stable Rust cannot
//! define C variadic functions.  The formatted text is stored by Rust.

#![allow(clippy::missing_safety_doc)]

mod api_event;
mod apps;
mod cache;
mod config_manager;
mod dns;
mod events;
mod ffi;
mod hardware;
mod lifecycle;
mod log;
mod modules;
mod plugins;
mod process;
mod runner;
mod safe;
mod state;
mod system;
mod types;
mod util;
mod wallpaper;
