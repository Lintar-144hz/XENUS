//! C-compatible UCore data structures.
//!
//! These mirror `include/xenus/ucore.h` exactly.  Field order, array sizes and
//! integer widths are part of the public ABI and must not be reordered.

#![allow(dead_code)] // constants mirrored from the public C header

pub const CORE_VERSION_MAJOR: i32 = 1;
pub const CORE_VERSION_MINOR: i32 = 0;

pub const MAX_PROC: usize = 256;
pub const MAX_APPS: usize = 128;
pub const MAX_SERVICES: usize = 48;
pub const MAX_MODULES: usize = 16;
pub const MAX_LAUNCHED: usize = 16;
pub const LOG_RING: usize = 128;
pub const EVENT_RING: usize = 64;
pub const EVENT_SUBS: usize = 16;
pub const NAME: usize = 64;
pub const PATH: usize = 256;

pub const OK: i32 = 0;
pub const ERR: i32 = 1;
pub const ERR_ARG: i32 = 2;
pub const ERR_STATE: i32 = 3;
pub const ERR_NOMEM: i32 = 4;
pub const ERR_IO: i32 = 5;
pub const ERR_UNAVAILABLE: i32 = 6;
pub const ERR_DENIED: i32 = 7;
pub const ERR_FULL: i32 = 8;

pub const CORE_DOWN: i32 = 0;
pub const CORE_STARTING: i32 = 1;
pub const CORE_RUNNING: i32 = 2;
pub const CORE_STOPPING: i32 = 3;

pub const HW_UNKNOWN: i32 = 0;
pub const HW_AVAILABLE: i32 = 1;
pub const HW_UNAVAILABLE: i32 = 2;
pub const HW_DENIED: i32 = 3;

pub const PROC_TERM: i32 = 0;
pub const PROC_KILL: i32 = 1;
pub const PROC_STOP: i32 = 2;
pub const PROC_CONT: i32 = 3;

pub const EV_LIFECYCLE: i32 = 1;
pub const EV_RESOURCE: i32 = 2;
pub const EV_PROCESS: i32 = 3;
pub const EV_HARDWARE: i32 = 4;
pub const EV_CONFIG: i32 = 5;
pub const EV_NOTIFY: i32 = 6;
pub const EV_MODULE: i32 = 7;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct MemInfo {
    pub total_kb: u64,
    pub free_kb: u64,
    pub available_kb: u64,
    pub buffers_kb: u64,
    pub cached_kb: u64,
    pub swap_total_kb: u64,
    pub swap_free_kb: u64,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct Load {
    pub cpu_percent: f64,
    pub load1: f64,
    pub load5: f64,
    pub load15: f64,
    pub uptime_sec: u64,
    pub processes: u64,
    pub threads: u64,
    pub mem: MemInfo,
    pub mem_percent: f64,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct Proc {
    pub pid: i32,
    pub ppid: i32,
    pub threads: i32,
    pub kernel_thread: i32,
    pub name: [u8; NAME],
    pub state: u8,
    pub cmdline: [u8; 160],
    pub rss_kb: u64,
    pub cpu_ticks: u64,
    pub cpu_percent: f64,
    pub mem_percent: f64,
    pub uid: u32,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct App {
    pub name: [u8; NAME],
    pub generic_name: [u8; NAME],
    pub exec: [u8; 192],
    pub icon: [u8; NAME],
    pub categories: [u8; 96],
    pub terminal: i32,
    pub running: i32,
    pub pid: i32,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct Service {
    pub name: [u8; NAME],
    pub status: [u8; 24],
    pub detail: [u8; 112],
    pub pid: i32,
    pub managed: i32,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct Module {
    pub name: [u8; 48],
    pub version: [u8; 16],
    pub description: [u8; 96],
    pub active: i32,
    pub calls: u32,
    pub started_ms: u64,
}

/// A child process launched by the Universal Application Runner.
#[repr(C)]
#[derive(Copy, Clone)]
pub struct Launch {
    pub pid: i32,
    pub detached: i32,
    pub started_ms: u64,
    pub program: [u8; NAME],
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct LogEntry {
    pub seq: u64,
    pub time_ms: u32,
    pub level: i32,
    pub source: [u8; 32],
    pub text: [u8; 192],
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct Event {
    pub seq: u64,
    pub time_ms: u32,
    pub typ: i32,
    pub source: [u8; 32],
    pub text: [u8; 192],
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct SysInfo {
    pub os: [u8; NAME],
    pub kernel: [u8; 64],
    pub arch: [u8; 32],
    pub hostname: [u8; NAME],
    pub cpu_model: [u8; 96],
    pub desktop: [u8; 32],
    pub cpus: i32,
    pub android: i32,
    pub proot: i32,
    pub termux: i32,
    pub display_w: i32,
    pub display_h: i32,
    pub mem_total_mb: u64,
    pub uptime_sec: u64,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct Hardware {
    pub wifi: i32,
    pub bluetooth: i32,
    pub airplane: i32,
    pub volume: i32,
    pub brightness: i32,
    pub battery: i32,
    pub wifi_on: i32,
    pub bluetooth_on: i32,
    pub airplane_on: i32,
    pub muted: i32,
    pub volume_percent: i32,
    pub brightness_percent: i32,
    pub battery_percent: i32,
    pub wifi_controllable: i32,
    pub bluetooth_controllable: i32,
    pub airplane_controllable: i32,
    pub volume_controllable: i32,
    pub brightness_writable: i32,
    pub battery_status: [u8; 24],
    pub wifi_iface: [u8; 32],
    pub wifi_ssid: [u8; 64],
    pub bt_name: [u8; 64],
    pub detail: [u8; 160],
}

// Compile-time ABI guards.  These numbers are the sizes produced by the C11
// compiler for the same header on the supported 64-bit Linux targets.
const _: () = {
    assert!(core::mem::size_of::<MemInfo>() == 56);
    assert!(core::mem::size_of::<Load>() == 120);
    assert!(core::mem::size_of::<Proc>() == 288);
    assert!(core::mem::size_of::<App>() == 492);
    assert!(core::mem::size_of::<Service>() == 208);
    assert!(core::mem::size_of::<Module>() == 176);
    assert!(core::mem::size_of::<Launch>() == 80);
    assert!(core::mem::size_of::<LogEntry>() == 240);
    assert!(core::mem::size_of::<Event>() == 240);
    assert!(core::mem::size_of::<SysInfo>() == 392);
    assert!(core::mem::size_of::<Hardware>() == 416);
};

pub const ZERO_MEM: MemInfo = MemInfo {
    total_kb: 0,
    free_kb: 0,
    available_kb: 0,
    buffers_kb: 0,
    cached_kb: 0,
    swap_total_kb: 0,
    swap_free_kb: 0,
};

pub const ZERO_LOAD: Load = Load {
    cpu_percent: 0.0,
    load1: 0.0,
    load5: 0.0,
    load15: 0.0,
    uptime_sec: 0,
    processes: 0,
    threads: 0,
    mem: ZERO_MEM,
    mem_percent: 0.0,
};

pub const ZERO_PROC: Proc = Proc {
    pid: 0,
    ppid: 0,
    threads: 0,
    kernel_thread: 0,
    name: [0; NAME],
    state: 0,
    cmdline: [0; 160],
    rss_kb: 0,
    cpu_ticks: 0,
    cpu_percent: 0.0,
    mem_percent: 0.0,
    uid: 0,
};

pub const ZERO_APP: App = App {
    name: [0; NAME],
    generic_name: [0; NAME],
    exec: [0; 192],
    icon: [0; NAME],
    categories: [0; 96],
    terminal: 0,
    running: 0,
    pid: 0,
};

pub const ZERO_SERVICE: Service = Service {
    name: [0; NAME],
    status: [0; 24],
    detail: [0; 112],
    pid: 0,
    managed: 0,
};

pub const ZERO_MODULE: Module = Module {
    name: [0; 48],
    version: [0; 16],
    description: [0; 96],
    active: 0,
    calls: 0,
    started_ms: 0,
};

pub const ZERO_LAUNCH: Launch = Launch {
    pid: 0,
    detached: 0,
    started_ms: 0,
    program: [0; NAME],
};

pub const ZERO_LOG: LogEntry = LogEntry {
    seq: 0,
    time_ms: 0,
    level: 0,
    source: [0; 32],
    text: [0; 192],
};

pub const ZERO_EVENT: Event = Event {
    seq: 0,
    time_ms: 0,
    typ: 0,
    source: [0; 32],
    text: [0; 192],
};

pub const ZERO_SYSINFO: SysInfo = SysInfo {
    os: [0; NAME],
    kernel: [0; 64],
    arch: [0; 32],
    hostname: [0; NAME],
    cpu_model: [0; 96],
    desktop: [0; 32],
    cpus: 0,
    android: 0,
    proot: 0,
    termux: 0,
    display_w: 0,
    display_h: 0,
    mem_total_mb: 0,
    uptime_sec: 0,
};

pub const ZERO_HARDWARE: Hardware = Hardware {
    wifi: 0,
    bluetooth: 0,
    airplane: 0,
    volume: 0,
    brightness: 0,
    battery: 0,
    wifi_on: 0,
    bluetooth_on: 0,
    airplane_on: 0,
    muted: 0,
    volume_percent: 0,
    brightness_percent: 0,
    battery_percent: 0,
    wifi_controllable: 0,
    bluetooth_controllable: 0,
    airplane_controllable: 0,
    volume_controllable: 0,
    brightness_writable: 0,
    battery_status: [0; 24],
    wifi_iface: [0; 32],
    wifi_ssid: [0; 64],
    bt_name: [0; 64],
    detail: [0; 160],
};

pub type EventCb = unsafe extern "C" fn(ev: *const Event, user: *mut core::ffi::c_void);
pub type InitFn = unsafe extern "C" fn() -> i32;
pub type ShutdownFn = unsafe extern "C" fn();

#[repr(C)]
#[derive(Copy, Clone)]
pub struct ModuleSlot {
    pub public: Module,
    pub init: Option<InitFn>,
    pub shutdown: Option<ShutdownFn>,
    pub used: i32,
}

pub const ZERO_MODULE_SLOT: ModuleSlot = ModuleSlot {
    public: ZERO_MODULE,
    init: None,
    shutdown: None,
    used: 0,
};

#[repr(C)]
#[derive(Copy, Clone)]
pub struct Sub {
    pub used: i32,
    pub typ: i32,
    pub cb: Option<EventCb>,
    pub user: *mut core::ffi::c_void,
}

pub const ZERO_SUB: Sub = Sub {
    used: 0,
    typ: 0,
    cb: None,
    user: core::ptr::null_mut(),
};

pub const ZERO_PROC_HIST: ProcHist = ProcHist { pid: 0, ticks: 0 };

#[derive(Copy, Clone)]
pub struct ProcHist {
    pub pid: i32,
    pub ticks: u64,
}

#[inline]
pub fn cstr_len(buf: &[u8]) -> usize {
    buf.iter().position(|&b| b == 0).unwrap_or(buf.len())
}

#[inline]
pub fn copy_cstr(dst: &mut [u8], src: &[u8]) {
    if dst.is_empty() {
        return;
    }
    let max = dst.len() - 1;
    let n = src.len().min(max);
    dst[..n].copy_from_slice(&src[..n]);
    for b in &mut dst[n..] {
        *b = 0;
    }
}

