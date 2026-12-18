//! Stable C ABI exports.
//!
//! Every pointer is null-checked and every capacity/enum is validated before
//! use.  Panics are compiled out of the library (`panic = "abort"`), so no
//! unwind can ever cross an FFI frame.

use core::ffi::{c_char, c_void};

use crate::apps;
use crate::events;
use crate::hardware;
use crate::lifecycle;
use crate::log;
use crate::modules;
use crate::process;
use crate::system;
use crate::types::*;
use crate::util;

unsafe fn bytes<'a>(p: *const c_char) -> Option<&'a [u8]> {
    util::cstr(p)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_init(config_path: *const c_char) -> i32 {
    lifecycle::init(bytes(config_path))
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_shutdown() {
    lifecycle::shutdown()
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_state() -> i32 {
    system::state()
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_version() -> *const c_char {
    system::version().as_ptr() as *const c_char
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_status_str(status: i32) -> *const c_char {
    system::status_str(status).as_ptr() as *const c_char
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_started_ms() -> u64 {
    system::started_ms()
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_tick() -> i32 {
    lifecycle::tick()
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_sysinfo() -> *const SysInfo {
    system::info_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_load(out: *mut Load) -> i32 {
    if out.is_null() {
        return -1;
    }
    system::load(&mut *out)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_uptime() -> i32 {
    system::uptime()
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_config_path() -> *const c_char {
    system::config_path_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_processes(out: *mut Proc, max: i32) -> i32 {
    if out.is_null() || max <= 0 {
        return 0;
    }
    let slice = core::slice::from_raw_parts_mut(out, max as usize);
    process::snapshot(slice, max)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_process_get(pid: i32, out: *mut Proc) -> i32 {
    if out.is_null() {
        return ERR_ARG;
    }
    process::get(pid, &mut *out)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_process_action(pid: i32, action: i32) -> i32 {
    process::action(pid, action)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_process_action_name(action: i32) -> *const c_char {
    process::action_name(action).as_ptr() as *const c_char
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_process_is_critical(pid: i32) -> i32 {
    process::is_critical(pid) as i32
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_process_launched(
    out: *mut Launch,
    max: i32,
) -> i32 {
    if out.is_null() || max <= 0 {
        return 0;
    }
    let slice = core::slice::from_raw_parts_mut(out, max as usize);
    process::launched(slice, max)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_apps(out: *mut App, max: i32) -> i32 {
    if out.is_null() || max <= 0 {
        return 0;
    }
    let slice = core::slice::from_raw_parts_mut(out, max as usize);
    apps::snapshot(slice, max)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_apps_refresh() -> i32 {
    apps::refresh()
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_app_launch(index: i32) -> i32 {
    apps::launch(index)
}

// ------------------------------------------------------- app registry ----
//
// Internal surface used by src/apps.c.  `xenus_apps_menu_build` lays out the
// start menu; the entry layout matches MenuEntry in src/xenus.h exactly.

#[no_mangle]
pub unsafe extern "C" fn xenus_apps_menu_build(
    pinned: *const apps::MenuEntry,
    pinned_n: i32,
    terminal: *const c_char,
    out: *mut apps::MenuEntry,
    max: i32,
) -> i32 {
    if out.is_null() || max <= 0 {
        return 0;
    }
    let dst = core::slice::from_raw_parts_mut(out, max as usize);
    let src: &[apps::MenuEntry] = if pinned.is_null() || pinned_n <= 0 {
        &[]
    } else {
        core::slice::from_raw_parts(pinned, pinned_n as usize)
    };
    apps::menu_build(src, bytes(terminal).unwrap_or(b""), dst)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_apps_autostart(
    terminal: *const c_char,
    out: *mut apps::MenuEntry,
    max: i32,
) -> i32 {
    if out.is_null() || max <= 0 {
        return 0;
    }
    apps::autostart(
        bytes(terminal).unwrap_or(b""),
        core::slice::from_raw_parts_mut(out, max as usize),
    )
}

#[no_mangle]
pub unsafe extern "C" fn xenus_apps_pick(
    kind: i32,
    out: *mut c_char,
    out_len: usize,
) -> i32 {
    if out.is_null() || out_len == 0 {
        return 0;
    }
    let buf = core::slice::from_raw_parts_mut(out as *mut u8, out_len);
    apps::detect(kind, buf) as i32
}

#[no_mangle]
pub unsafe extern "C" fn xenus_apps_have(name: *const c_char) -> i32 {
    match bytes(name) {
        Some(b) if !b.is_empty() => apps::have(b) as i32,
        _ => 0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_apps_file_kind(path: *const c_char) -> i32 {
    apps::file_kind(bytes(path).unwrap_or(b""))
}

#[no_mangle]
pub unsafe extern "C" fn xenus_apps_is_gui(
    kind: i32,
    name: *const c_char,
) -> i32 {
    apps::is_gui(kind, bytes(name).unwrap_or(b"")) as i32
}


#[no_mangle]
pub unsafe extern "C" fn xenus_core_services(out: *mut Service, max: i32) -> i32 {
    if out.is_null() || max <= 0 {
        return 0;
    }
    let slice = core::slice::from_raw_parts_mut(out, max as usize);
    lifecycle::services(slice, max)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_modules(out: *mut Module, max: i32) -> i32 {
    if out.is_null() || max <= 0 {
        return 0;
    }
    let slice = core::slice::from_raw_parts_mut(out, max as usize);
    modules::snapshot(slice, max)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_module_register(
    name: *const c_char,
    version: *const c_char,
    description: *const c_char,
    init: Option<InitFn>,
    shutdown: Option<ShutdownFn>,
) -> i32 {
    modules::register(
        bytes(name),
        bytes(version),
        bytes(description),
        init,
        shutdown,
    )
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_module_start(name: *const c_char) -> i32 {
    modules::start(bytes(name))
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_module_stop(name: *const c_char) -> i32 {
    modules::stop(bytes(name))
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_log_entries(out: *mut LogEntry, max: i32) -> i32 {
    if out.is_null() || max <= 0 {
        return 0;
    }
    let slice = core::slice::from_raw_parts_mut(out, max as usize);
    log::entries(slice, max)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_log_clear() {
    log::clear()
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_event_subscribe(
    typ: i32,
    cb: Option<EventCb>,
    user: *mut c_void,
) -> i32 {
    events::subscribe(typ, cb, user)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_event_unsubscribe(
    cb: Option<EventCb>,
    user: *mut c_void,
) -> i32 {
    events::unsubscribe(cb, user)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_event_emit(
    typ: i32,
    source: *const c_char,
    text: *const c_char,
) -> i32 {
    events::emit(
        typ,
        bytes(source).unwrap_or(b"ucore"),
        bytes(text).unwrap_or(b""),
    )
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_event_poll(out: *mut Event) -> i32 {
    events::poll(out)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_event_pump() {
    events::pump()
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_hardware(out: *mut Hardware, refresh: i32) -> i32 {
    if out.is_null() {
        return ERR_ARG;
    }
    hardware::hardware(&mut *out, refresh)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_wifi_set(on: i32) -> i32 {
    hardware::wifi_set(on)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_bluetooth_set(on: i32) -> i32 {
    hardware::bluetooth_set(on)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_airplane_set(on: i32) -> i32 {
    hardware::airplane_set(on)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_volume_set(percent: i32) -> i32 {
    hardware::volume_set(percent)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_volume_mute(on: i32) -> i32 {
    hardware::volume_mute(on)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_brightness_set(percent: i32) -> i32 {
    hardware::brightness_set(percent)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_dnd_get() -> i32 {
    lifecycle::dnd_get()
}

#[no_mangle]
pub unsafe extern "C" fn xenus_core_dnd_set(on: i32) {
    lifecycle::dnd_set(on)
}
