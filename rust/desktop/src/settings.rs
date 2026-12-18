//! Read-only settings snapshots built from the real UCore, security and auth
//! APIs.  Settings pages render these values; unavailable or permission
//! restricted capabilities stay visible as such, never as a fake success.

use core::ffi::{c_char, c_int, c_ulong};
use std::sync::Mutex;

use crate::util;

const NAME_LEN: usize = 64;

#[repr(C)]
#[derive(Copy, Clone)]
struct Sysinfo {
    os: [c_char; NAME_LEN],
    kernel: [c_char; 64],
    arch: [c_char; 32],
    hostname: [c_char; NAME_LEN],
    cpu_model: [c_char; 96],
    desktop: [c_char; 32],
    cpus: c_int,
    android: c_int,
    proot: c_int,
    termux: c_int,
    display_w: c_int,
    display_h: c_int,
    mem_total_mb: c_ulong,
    uptime_sec: c_ulong,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Hardware {
    wifi: c_int,
    bluetooth: c_int,
    airplane: c_int,
    volume: c_int,
    brightness: c_int,
    battery: c_int,
    wifi_on: c_int,
    bluetooth_on: c_int,
    airplane_on: c_int,
    muted: c_int,
    volume_percent: c_int,
    brightness_percent: c_int,
    battery_percent: c_int,
    wifi_controllable: c_int,
    bluetooth_controllable: c_int,
    airplane_controllable: c_int,
    volume_controllable: c_int,
    brightness_writable: c_int,
    battery_status: [c_char; 24],
    wifi_iface: [c_char; 32],
    wifi_ssid: [c_char; 64],
    bt_name: [c_char; 64],
    detail: [c_char; 160],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SettingsSnapshot {
    pub core_available: c_int,
    pub version: [c_char; 32],
    pub os: [c_char; NAME_LEN],
    pub kernel: [c_char; 64],
    pub arch: [c_char; 32],
    pub hostname: [c_char; NAME_LEN],
    pub cpu: [c_char; 96],
    pub desktop: [c_char; 32],
    pub cpus: c_int,
    pub android: c_int,
    pub proot: c_int,
    pub termux: c_int,
    pub display_w: c_int,
    pub display_h: c_int,
    pub mem_total_mb: c_ulong,
    pub uptime_sec: c_ulong,
    pub wifi: c_int,
    pub bluetooth: c_int,
    pub airplane: c_int,
    pub volume: c_int,
    pub brightness: c_int,
    pub battery: c_int,
    pub wifi_on: c_int,
    pub bluetooth_on: c_int,
    pub airplane_on: c_int,
    pub muted: c_int,
    pub volume_percent: c_int,
    pub brightness_percent: c_int,
    pub battery_percent: c_int,
    pub wifi_controllable: c_int,
    pub bluetooth_controllable: c_int,
    pub airplane_controllable: c_int,
    pub volume_controllable: c_int,
    pub brightness_writable: c_int,
    pub battery_status: [c_char; 24],
    pub wifi_iface: [c_char; 32],
    pub wifi_ssid: [c_char; 64],
    pub bt_name: [c_char; 64],
    pub hw_detail: [c_char; 160],
    pub auth_enabled: c_int,
    pub auth_locked: c_int,
    pub scan_mode: c_int,
    pub scan_mode_name: [c_char; 32],
    pub detail: [c_char; 160],
}

extern "C" {
    fn xenus_core_sysinfo() -> *const Sysinfo;
    fn xenus_core_hardware(out: *mut Hardware, refresh: c_int) -> c_int;
    fn xenus_core_version() -> *const c_char;
    fn xenus_auth_enabled() -> c_int;
    fn xenus_auth_locked() -> c_int;
    fn xenus_security_get_scan_mode() -> c_int;
    fn xenus_scan_mode_name(mode: c_int) -> *const c_char;
}

static SNAPSHOT: Mutex<Option<SettingsSnapshot>> = Mutex::new(None);

fn blank_snapshot() -> SettingsSnapshot {
    SettingsSnapshot {
        core_available: 0,
        version: [0; 32],
        os: [0; NAME_LEN],
        kernel: [0; 64],
        arch: [0; 32],
        hostname: [0; NAME_LEN],
        cpu: [0; 96],
        desktop: [0; 32],
        cpus: 0,
        android: 0,
        proot: 0,
        termux: 0,
        display_w: 0,
        display_h: 0,
        mem_total_mb: 0,
        uptime_sec: 0,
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
        hw_detail: [0; 160],
        auth_enabled: 0,
        auth_locked: 0,
        scan_mode: 0,
        scan_mode_name: [0; 32],
        detail: [0; 160],
    }
}

pub unsafe fn collect() -> SettingsSnapshot {
    let mut out = blank_snapshot();
    let info = xenus_core_sysinfo();
    if !info.is_null() {
        let info = &*info;
        out.core_available = 1;
        copy_c(&mut out.os, &info.os);
        copy_c(&mut out.kernel, &info.kernel);
        copy_c(&mut out.arch, &info.arch);
        copy_c(&mut out.hostname, &info.hostname);
        copy_c(&mut out.cpu, &info.cpu_model);
        copy_c(&mut out.desktop, &info.desktop);
        out.cpus = info.cpus;
        out.android = info.android;
        out.proot = info.proot;
        out.termux = info.termux;
        out.display_w = info.display_w;
        out.display_h = info.display_h;
        out.mem_total_mb = info.mem_total_mb;
        out.uptime_sec = info.uptime_sec;
    }
    let version = xenus_core_version();
    if !version.is_null() {
        if let Some(bytes) = util::cstr(version) {
            util::copy_cstr(
                core::slice::from_raw_parts_mut(out.version.as_mut_ptr() as *mut u8, out.version.len()),
                bytes,
            );
        }
    }

    let mut hw = core::mem::zeroed::<Hardware>();
    if xenus_core_hardware(&mut hw, 0) == 0 {
        out.wifi = hw.wifi;
        out.bluetooth = hw.bluetooth;
        out.airplane = hw.airplane;
        out.volume = hw.volume;
        out.brightness = hw.brightness;
        out.battery = hw.battery;
        out.wifi_on = hw.wifi_on;
        out.bluetooth_on = hw.bluetooth_on;
        out.airplane_on = hw.airplane_on;
        out.muted = hw.muted;
        out.volume_percent = hw.volume_percent;
        out.brightness_percent = hw.brightness_percent;
        out.battery_percent = hw.battery_percent;
        out.wifi_controllable = hw.wifi_controllable;
        out.bluetooth_controllable = hw.bluetooth_controllable;
        out.airplane_controllable = hw.airplane_controllable;
        out.volume_controllable = hw.volume_controllable;
        out.brightness_writable = hw.brightness_writable;
        copy_c(&mut out.battery_status, &hw.battery_status);
        copy_c(&mut out.wifi_iface, &hw.wifi_iface);
        copy_c(&mut out.wifi_ssid, &hw.wifi_ssid);
        copy_c(&mut out.bt_name, &hw.bt_name);
        copy_c(&mut out.hw_detail, &hw.detail);
    }

    out.auth_enabled = xenus_auth_enabled();
    out.auth_locked = xenus_auth_locked();
    out.scan_mode = xenus_security_get_scan_mode();
    let name = xenus_scan_mode_name(out.scan_mode);
    if !name.is_null() {
        if let Some(bytes) = util::cstr(name) {
            util::copy_cstr(
                core::slice::from_raw_parts_mut(
                    out.scan_mode_name.as_mut_ptr() as *mut u8,
                    out.scan_mode_name.len(),
                ),
                bytes,
            );
        }
    }
    if out.core_available == 0 {
        util::put_str(&mut out.detail, "UCore is not running");
    } else if out.battery != 1 {
        util::put_str(&mut out.detail, "Some hardware capabilities are not available");
    }
    out
}

fn copy_c(dst: &mut [c_char], src: &[c_char]) {
    let n = src
        .iter()
        .position(|c| *c == 0)
        .unwrap_or(src.len())
        .min(dst.len().saturating_sub(1));
    for i in 0..n {
        dst[i] = src[i];
    }
    if !dst.is_empty() {
        dst[n] = 0;
    }
}

pub fn human_state(state: i32) -> &'static str {
    match state {
        1 => "available",
        2 => "unavailable",
        3 => "permission restricted",
        _ => "unknown",
    }
}

pub fn refresh() -> SettingsSnapshot {
    let snap = unsafe { collect() };
    *SNAPSHOT.lock().unwrap() = Some(snap);
    snap
}

pub fn snapshot() -> SettingsSnapshot {
    let mut guard = SNAPSHOT.lock().unwrap();
    if let Some(snap) = guard.as_ref() {
        return *snap;
    }
    drop(guard);
    refresh()
}

// ---------------------------------------------------------------- C ABI --

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_settings_snapshot(out: *mut SettingsSnapshot) -> c_int {
    if out.is_null() {
        return -1;
    }
    let snap = refresh();
    core::ptr::write(out, snap);
    0
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_settings_refresh() -> c_int {
    refresh();
    0
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_settings_state_name(state: c_int) -> *const c_char {
    match state {
        1 => b"available\0".as_ptr() as *const c_char,
        2 => b"unavailable\0".as_ptr() as *const c_char,
        3 => b"permission restricted\0".as_ptr() as *const c_char,
        _ => b"unknown\0".as_ptr() as *const c_char,
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_settings_about(out: *mut c_char, out_size: usize) {
    if out.is_null() || out_size == 0 {
        return;
    }
    let snap = snapshot();
    let os = util::bytes_to_string(&snap.os.map(|c| c as u8));
    let arch = util::bytes_to_string(&snap.arch.map(|c| c as u8));
    let version = util::bytes_to_string(&snap.version.map(|c| c as u8));
    let text = format!(
        "XENUS {}\n{} ({})\nUCore {}\n{} CPUs, {} MB RAM\nDesktop session: X11",
        version,
        if os.is_empty() { "Linux" } else { &os },
        if arch.is_empty() { "unknown" } else { &arch },
        version,
        snap.cpus,
        snap.mem_total_mb
    );
    util::copy_cstr(
        core::slice::from_raw_parts_mut(out as *mut u8, out_size),
        text.as_bytes(),
    );
}
