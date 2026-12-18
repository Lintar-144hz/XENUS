//! Global UCore state.
//!
//! XENUS is single-threaded by architecture.  The C implementation used plain
//! file-scope statics; this wrapper keeps the same model while making every
//! access explicit.  No lock, no allocation, no background thread is involved.

use core::cell::UnsafeCell;

use crate::types::*;

pub struct Global<T>(UnsafeCell<T>);

unsafe impl<T> Sync for Global<T> {}

pub struct Core {
    pub state: i32,
    pub started_ms: u64,
    pub last_tick_ms: u64,
    pub config_path: [u8; PATH],
    pub modules: [ModuleSlot; MAX_MODULES],
    pub n_modules: i32,
    pub logs: [LogEntry; LOG_RING],
    pub log_head: i32,
    pub log_len: i32,
    pub log_seq: u64,
    pub events: [Event; EVENT_RING],
    pub ev_head: i32,
    pub ev_len: i32,
    pub ev_seq: u64,
    pub subs: [Sub; EVENT_SUBS],
    pub dnd: i32,
}

impl Core {
    pub const fn new() -> Self {
        Self {
            state: 0,
            started_ms: 0,
            last_tick_ms: 0,
            config_path: [0; PATH],
            modules: [ZERO_MODULE_SLOT; MAX_MODULES],
            n_modules: 0,
            logs: [ZERO_LOG; LOG_RING],
            log_head: 0,
            log_len: 0,
            log_seq: 0,
            events: [ZERO_EVENT; EVENT_RING],
            ev_head: 0,
            ev_len: 0,
            ev_seq: 0,
            subs: [ZERO_SUB; EVENT_SUBS],
            dnd: 0,
        }
    }

    pub fn clear(&mut self) {
        *self = Self::new();
    }
}

pub static CORE: Global<Core> = Global(UnsafeCell::new(Core::new()));

#[inline]
pub fn core() -> &'static mut Core {
    unsafe { &mut *CORE.0.get() }
}

pub struct System {
    pub info: SysInfo,
    pub load: Load,
    pub hw: Hardware,
    pub hw_at: u64,
    pub hw_valid: i32,
    pub prev_total: u64,
    pub prev_idle: u64,
    pub have_prev: i32,
    pub termux_volume_max: i32,
}

impl System {
    pub const fn new() -> Self {
        Self {
            info: ZERO_SYSINFO,
            load: ZERO_LOAD,
            hw: ZERO_HARDWARE,
            hw_at: 0,
            hw_valid: 0,
            prev_total: 0,
            prev_idle: 0,
            have_prev: 0,
            termux_volume_max: 15,
        }
    }
}

pub static SYSTEM: Global<System> = Global(UnsafeCell::new(System::new()));

#[inline]
pub fn system() -> &'static mut System {
    unsafe { &mut *SYSTEM.0.get() }
}

pub struct ProcState {
    pub hist: [ProcHist; MAX_PROC],
    pub hist_n: i32,
    pub last_total: u64,
    pub launched: [Launch; MAX_LAUNCHED],
    pub launched_n: i32,
}

impl ProcState {
    pub const fn new() -> Self {
        Self {
            hist: [ZERO_PROC_HIST; MAX_PROC],
            hist_n: 0,
            last_total: 0,
            launched: [ZERO_LAUNCH; MAX_LAUNCHED],
            launched_n: 0,
        }
    }
}

pub static PROC_STATE: Global<ProcState> = Global(UnsafeCell::new(ProcState::new()));

#[inline]
pub fn proc_state() -> &'static mut ProcState {
    unsafe { &mut *PROC_STATE.0.get() }
}

pub struct AppsState {
    pub apps: [App; MAX_APPS],
    pub count: i32,
    pub loaded: i32,
    /// 0 while the process table correlation for `apps` is stale.
    pub correlated: i32,
}

impl AppsState {
    pub const fn new() -> Self {
        Self {
            apps: [ZERO_APP; MAX_APPS],
            count: 0,
            loaded: 0,
            correlated: 0,
        }
    }
}

pub static APPS_STATE: Global<AppsState> = Global(UnsafeCell::new(AppsState::new()));

#[inline]
pub fn apps_state() -> &'static mut AppsState {
    unsafe { &mut *APPS_STATE.0.get() }
}
