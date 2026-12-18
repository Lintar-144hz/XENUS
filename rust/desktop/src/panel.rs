//! Modular panel metadata: visibility, ordering, height and clock text.
//!
//! The drawing code stays in the existing panel for visual compatibility, but
//! it asks this module which modules exist, in which order, and whether each
//! one is enabled.  Layout changes arrive through CONFIG_CHANGED events; the
//! clock is recomputed only when the minute actually changes.

use core::ffi::{c_char, c_int};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config;
use crate::util;

pub const MODULES: [&str; 5] = [
    "launcher",
    "window_buttons",
    "workspace_switcher",
    "clock",
    "tray",
];

#[repr(C)]
pub struct PanelLayout {
    pub show_launcher: c_int,
    pub show_window_buttons: c_int,
    pub show_workspace_switcher: c_int,
    pub show_clock: c_int,
    pub show_tray: c_int,
    pub compact: c_int,
    pub height: c_int,
    pub order: [c_char; 160],
}

#[derive(Clone)]
pub struct Layout {
    pub visible: [bool; 5],
    pub compact: bool,
    pub height: i32,
    pub order: Vec<&'static str>,
}

static LAYOUT: Mutex<Option<Layout>> = Mutex::new(None);

fn default_order() -> Vec<&'static str> {
    MODULES.to_vec()
}

fn normalise_order(raw: &str) -> Vec<&'static str> {
    let mut order = Vec::with_capacity(MODULES.len());
    for part in raw.split(',').take(32) {
        let name = part.trim();
        if let Some(module) = MODULES.iter().find(|m| **m == name) {
            if !order.contains(module) {
                order.push(*module);
            }
        }
    }
    for module in MODULES {
        if !order.contains(&module) {
            order.push(module);
        }
    }
    order
}

pub fn read_layout() -> Layout {
    let order = normalise_order(&config::get_string(
        "xenus.panel",
        "order",
        "launcher,window_buttons,workspace_switcher,clock,tray",
    ));
    Layout {
        visible: [
            config::get_bool("xenus.panel", "show_launcher", true),
            config::get_bool("xenus.panel", "show_window_buttons", true),
            config::get_bool("xenus.panel", "show_workspace_switcher", true),
            config::get_bool("xenus.panel", "show_clock", true),
            config::get_bool("xenus.panel", "show_tray", true),
        ],
        compact: config::get_bool("xenus.panel", "compact", false),
        height: config::get_int("xenus.panel", "height", 28).clamp(20, 64),
        order,
    }
}

pub fn layout() -> Layout {
    let mut guard = LAYOUT.lock().unwrap();
    guard.get_or_insert_with(read_layout).clone()
}

/// Re-read channels after a CONFIG_CHANGED notification.
pub fn refresh() -> Layout {
    let fresh = read_layout();
    *LAYOUT.lock().unwrap() = Some(fresh.clone());
    fresh
}

pub fn module_visible(name: &str) -> bool {
    let layout = layout();
    match MODULES.iter().position(|m| *m == name) {
        Some(i) => layout.visible[i],
        None => false,
    }
}

pub fn set_visible(name: &str, visible: bool) -> Result<(), String> {
    let key = match name {
        "launcher" => "show_launcher",
        "window_buttons" => "show_window_buttons",
        "workspace_switcher" => "show_workspace_switcher",
        "clock" => "show_clock",
        "tray" => "show_tray",
        _ => return Err("unknown panel module".into()),
    };
    config::set_bool("xenus.panel", key, visible)?;
    refresh();
    Ok(())
}

pub fn set_order(order: &str) -> Result<(), String> {
    let normalised = normalise_order(order);
    let joined = normalised.join(",");
    config::set_string("xenus.panel", "order", &joined)?;
    refresh();
    Ok(())
}

pub fn set_height(height: i32) -> Result<(), String> {
    config::set_int("xenus.panel", "height", height.clamp(20, 64))?;
    refresh();
    Ok(())
}

// ---------------------------------------------------------------- clock --

#[repr(C)]
struct Tm {
    tm_sec: c_int,
    tm_min: c_int,
    tm_hour: c_int,
    tm_mday: c_int,
    tm_mon: c_int,
    tm_year: c_int,
    tm_wday: c_int,
    tm_yday: c_int,
    tm_isdst: c_int,
    tm_gmtoff: core::ffi::c_long,
    tm_zone: *const c_char,
}

extern "C" {
    fn localtime_r(timep: *const i64, result: *mut Tm) -> *mut Tm;
}

const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

pub fn clock_text(with_date: bool) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let mut tm = Tm {
        tm_sec: 0,
        tm_min: 0,
        tm_hour: 0,
        tm_mday: 0,
        tm_mon: 0,
        tm_year: 0,
        tm_wday: 0,
        tm_yday: 0,
        tm_isdst: 0,
        tm_gmtoff: 0,
        tm_zone: core::ptr::null(),
    };
    let ok = unsafe { !localtime_r(&now, &mut tm).is_null() };
    if !ok {
        return "--:--".into();
    }
    if with_date {
        let weekday = WEEKDAYS[(tm.tm_wday.clamp(0, 6)) as usize];
        let month = MONTHS[(tm.tm_mon.clamp(0, 11)) as usize];
        format!(
            "{} {:02}:{:02}  {} {:02}",
            weekday, tm.tm_hour, tm.tm_min, month, tm.tm_mday
        )
    } else {
        format!("{:02}:{:02}", tm.tm_hour, tm.tm_min)
    }
}

// ---------------------------------------------------------------- C ABI --

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_panel_layout(out: *mut PanelLayout) -> c_int {
    if out.is_null() {
        return -1;
    }
    let layout = layout();
    let out = &mut *out;
    out.show_launcher = layout.visible[0] as c_int;
    out.show_window_buttons = layout.visible[1] as c_int;
    out.show_workspace_switcher = layout.visible[2] as c_int;
    out.show_clock = layout.visible[3] as c_int;
    out.show_tray = layout.visible[4] as c_int;
    out.compact = layout.compact as c_int;
    out.height = layout.height;
    let joined = layout.order.join(",");
    util::put_str(
        core::slice::from_raw_parts_mut(out.order.as_mut_ptr() as *mut u8, out.order.len()),
        &joined,
    );
    0
}

#[no_mangle]
pub extern "C" fn xenus_desktop_panel_refresh() -> c_int {
    refresh().height
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_panel_clock(
    out: *mut c_char,
    out_size: usize,
    with_date: c_int,
) {
    if out.is_null() || out_size == 0 {
        return;
    }
    let text = clock_text(with_date != 0);
    util::copy_cstr(
        core::slice::from_raw_parts_mut(out as *mut u8, out_size),
        text.as_bytes(),
    );
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_panel_module_visible(name: *const c_char) -> c_int {
    let Some(name) = util::cstr(name) else {
        return 0;
    };
    if module_visible(&String::from_utf8_lossy(name)) {
        1
    } else {
        0
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_panel_set_visible(
    name: *const c_char,
    visible: c_int,
) -> c_int {
    let Some(name) = util::cstr(name) else {
        return -1;
    };
    match set_visible(&String::from_utf8_lossy(name), visible != 0) {
        Ok(()) => 0,
        Err(_) => -1,
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_panel_set_order(order: *const c_char) -> c_int {
    let Some(order) = util::cstr(order) else {
        return -1;
    };
    match set_order(&String::from_utf8_lossy(order)) {
        Ok(()) => 0,
        Err(_) => -1,
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_panel_set_height(height: c_int) -> c_int {
    match set_height(height) {
        Ok(()) => 0,
        Err(_) => -1,
    }
}

#[no_mangle]
pub extern "C" fn xenus_desktop_panel_order_count() -> c_int {
    layout().order.len() as c_int
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_panel_order_at(
    index: c_int,
    out: *mut c_char,
    out_size: usize,
) {
    if out.is_null() || out_size == 0 || index < 0 {
        return;
    }
    let layout = layout();
    let Some(module) = layout.order.get(index as usize) else {
        return;
    };
    util::copy_cstr(
        core::slice::from_raw_parts_mut(out as *mut u8, out_size),
        module.as_bytes(),
    );
}
