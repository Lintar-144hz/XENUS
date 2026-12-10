//! UCore lifecycle, built-in modules, services and DND.

use core::ffi::c_char;

use crate::events;
use crate::log;
use crate::modules;
use crate::state::{core, system};
use crate::system as sys;
use crate::types::*;
use crate::util::*;

extern "C" {
    fn xenus_bios_runtime_ucore_enabled(module: *const c_char) -> i32;
}

unsafe extern "C" fn mod_info_init() -> i32 {
    sys::refresh_info();
    0
}

unsafe extern "C" fn mod_process_init() -> i32 {
    let mut tmp = [ZERO_PROC; 16];
    crate::process::snapshot(&mut tmp, 16);
    0
}

unsafe extern "C" fn mod_apps_init() -> i32 {
    0
}

unsafe extern "C" fn mod_hardware_init() -> i32 {
    0
}

unsafe extern "C" fn mod_notify_init() -> i32 {
    0
}

fn bios_enabled(name: &[u8]) -> bool {
    let mut key = [0u8; 64];
    if name.is_empty() || name.len() >= key.len() {
        return true;
    }
    key[..name.len()].copy_from_slice(name);
    unsafe { xenus_bios_runtime_ucore_enabled(key.as_ptr() as *const c_char) != 0 }
}

pub fn init(config_path: Option<&[u8]>) -> i32 {
    if core().state != CORE_DOWN {
        return ERR_STATE;
    }
    {
        let c = core();
        c.clear();
        c.state = CORE_STARTING;
        c.started_ms = now_ms();
        c.last_tick_ms = 0;
        if let Some(path) = config_path {
            copy_cstr(&mut c.config_path, path);
        }
    }

    sys::refresh_info();
    sys::refresh_load();
    crate::process::reset_history();

    modules::add(
        b"sysinfo",
        b"1.0",
        b"procfs/sysfs device facts",
        Some(mod_info_init),
        None,
    );
    if bios_enabled(b"process") {
        modules::add(
            b"process",
            b"1.0",
            b"process viewer + manager",
            Some(mod_process_init),
            None,
        );
    }
    if bios_enabled(b"applications") {
        modules::add(
            b"applications",
            b"1.0",
            b"freedesktop application registry",
            Some(mod_apps_init),
            None,
        );
    }
    if bios_enabled(b"hardware") {
        modules::add(
            b"hardware",
            b"1.0",
            b"real hardware bridge",
            Some(mod_hardware_init),
            None,
        );
    }
    if bios_enabled(b"notifications") {
        modules::add(
            b"notifications",
            b"1.0",
            b"notification and DND state",
            Some(mod_notify_init),
            None,
        );
    }

    core().state = CORE_RUNNING;
    {
        let info = &system().info;
        let mut msg = Buf::<256>::new();
        msg.push_str("UCore 1.0 running on ");
        msg.push_bytes(&info.os[..cstr_len(&info.os)]);
        msg.push(b'/');
        msg.push_bytes(&info.arch[..cstr_len(&info.arch)]);
        log::write(1, msg.as_slice());
    }
    events::emit(EV_LIFECYCLE, b"ucore", b"runtime started");
    OK
}

pub fn shutdown() {
    if core().state == CORE_DOWN {
        return;
    }
    core().state = CORE_STOPPING;
    log::write(1, b"UCore stopping");
    modules::shutdown_all();
    events::emit(EV_LIFECYCLE, b"ucore", b"runtime stopped");
    let c = core();
    c.clear();
    c.state = CORE_DOWN;
}

pub fn tick() -> i32 {
    if core().state != CORE_RUNNING {
        return 0;
    }
    let now = now_ms();
    let c = core();
    if c.last_tick_ms != 0 && now.wrapping_sub(c.last_tick_ms) < 1000 {
        return 0;
    }
    c.last_tick_ms = now;
    sys::refresh_load();
    1
}

pub fn dnd_get() -> i32 {
    core().dnd
}

pub fn dnd_set(on: i32) {
    let value = if on != 0 { 1 } else { 0 };
    core().dnd = value;
    events::log_dnd(value != 0);
}

fn add_service(
    out: &mut [Service],
    max: i32,
    n: &mut i32,
    name: &[u8],
    status: &[u8],
    detail: &[u8],
    pid: i32,
    managed: i32,
) {
    if *n >= max {
        return;
    }
    let mut s = ZERO_SERVICE;
    copy_cstr(&mut s.name, name);
    copy_cstr(&mut s.status, status);
    copy_cstr(&mut s.detail, detail);
    s.pid = pid;
    s.managed = managed;
    out[*n as usize] = s;
    *n += 1;
}

pub fn services(out: &mut [Service], max: i32) -> i32 {
    if max <= 0 || out.is_empty() {
        return 0;
    }
    let mut n = 0i32;
    add_service(
        out,
        max,
        &mut n,
        b"ucore",
        b"running",
        b"lifecycle + IPC + modules",
        pid(),
        1,
    );

    {
        let c = core();
        for i in 0..MAX_MODULES {
            let m = &c.modules[i];
            if m.used == 0 {
                continue;
            }
            let detail = if m.public.description[0] != 0 {
                &m.public.description[..cstr_len(&m.public.description)]
            } else {
                b"UCore module"
            };
            add_service(
                out,
                max,
                &mut n,
                &m.public.name[..cstr_len(&m.public.name)],
                if m.public.active != 0 { b"running" } else { b"stopped" },
                detail,
                pid(),
                1,
            );
        }
    }

    let display = getenv_bytes(b"DISPLAY");
    add_service(
        out,
        max,
        &mut n,
        b"x11",
        if display.is_some() { b"running" } else { b"stopped" },
        display.unwrap_or(b"no DISPLAY"),
        0,
        0,
    );
    let systemd = is_dir("/run/systemd/system");
    add_service(
        out,
        max,
        &mut n,
        b"systemd",
        if systemd { b"running" } else { b"not present" },
        b"/run/systemd/system",
        0,
        0,
    );
    let dbus = getenv_bytes(b"DBUS_SESSION_BUS_ADDRESS");
    add_service(
        out,
        max,
        &mut n,
        b"dbus",
        if dbus.is_some() { b"running" } else { b"not present" },
        b"session bus",
        0,
        0,
    );
    add_service(
        out,
        max,
        &mut n,
        b"audio",
        if cmdline_exists(b"pactl")
            || cmdline_exists(b"amixer")
            || cmdline_exists(b"termux-volume")
        {
            b"available"
        } else {
            b"not present"
        },
        b"volume control backend",
        0,
        0,
    );
    add_service(
        out,
        max,
        &mut n,
        b"android bridge",
        if cmdline_exists(b"/system/bin/cmd") {
            b"available"
        } else {
            b"not present"
        },
        b"/system/bin/cmd",
        0,
        0,
    );
    add_service(
        out,
        max,
        &mut n,
        b"termux api",
        if is_dir("/data/data/com.termux/files/usr/bin") {
            b"available"
        } else {
            b"not present"
        },
        b"/data/data/com.termux/files/usr/bin",
        0,
        0,
    );
    n
}
