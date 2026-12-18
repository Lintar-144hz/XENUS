//! Typed configuration channels registered into the existing C Config
//! Manager.  Persistence, layering, atomic writes and change events stay in
//! `src/config_manager.c`; this module only owns the schema tables and the
//! typed accessors used by the Rust desktop services.

use core::ffi::{c_char, c_int, c_void};
use std::ffi::CString;
use std::sync::atomic::{AtomicPtr, Ordering};

use crate::util;

#[repr(C)]
struct CfgSpec {
    key: *const c_char,
    typ: c_int,
    default_value: *const c_char,
    min_int: c_int,
    max_int: c_int,
    max_len: usize,
    choices: *const *const c_char,
}

extern "C" {
    fn xenus_cfg_define_channel(
        m: *mut c_void,
        channel: *const c_char,
        specs: *const CfgSpec,
        count: usize,
    ) -> c_int;
    fn xenus_cfg_channel_get(m: *const c_void, channel: *const c_char, key: *const c_char) -> *const c_char;
    fn xenus_cfg_channel_get_string(
        m: *const c_void,
        channel: *const c_char,
        key: *const c_char,
        out: *mut c_char,
        out_size: usize,
    ) -> c_int;
    fn xenus_cfg_channel_get_int(
        m: *const c_void,
        channel: *const c_char,
        key: *const c_char,
        out: *mut c_int,
    ) -> c_int;
    fn xenus_cfg_channel_get_bool(
        m: *const c_void,
        channel: *const c_char,
        key: *const c_char,
        out: *mut c_int,
    ) -> c_int;
    fn xenus_cfg_channel_set_string(
        m: *mut c_void,
        channel: *const c_char,
        key: *const c_char,
        value: *const c_char,
    ) -> c_int;
    fn xenus_cfg_channel_set_int(
        m: *mut c_void,
        channel: *const c_char,
        key: *const c_char,
        value: c_int,
    ) -> c_int;
    fn xenus_cfg_channel_set_bool(
        m: *mut c_void,
        channel: *const c_char,
        key: *const c_char,
        value: c_int,
    ) -> c_int;
    fn xenus_cfg_channel_reset_user(
        m: *mut c_void,
        channel: *const c_char,
        key: *const c_char,
    ) -> c_int;
    fn xenus_cfg_set_notify(m: *mut c_void, enabled: c_int);
    fn xenus_cfg_last_error(m: *const c_void) -> *const c_char;
}

static MANAGER: AtomicPtr<c_void> = AtomicPtr::new(core::ptr::null_mut());

#[derive(Copy, Clone)]
enum Kind {
    Text,
    Integer,
    Boolean,
}

struct Spec {
    key: &'static str,
    kind: Kind,
    default: &'static str,
    min: i32,
    max: i32,
    max_len: usize,
    choices: &'static [&'static str],
}

const fn text(key: &'static str, default: &'static str, max_len: usize) -> Spec {
    Spec {
        key,
        kind: Kind::Text,
        default,
        min: 0,
        max: 0,
        max_len,
        choices: &[],
    }
}

const fn choice(key: &'static str, default: &'static str, choices: &'static [&'static str]) -> Spec {
    Spec {
        key,
        kind: Kind::Text,
        default,
        min: 0,
        max: 0,
        max_len: 32,
        choices,
    }
}

const fn boolean(key: &'static str, default: bool) -> Spec {
    Spec {
        key,
        kind: Kind::Boolean,
        default: if default { "true" } else { "false" },
        min: 0,
        max: 1,
        max_len: 0,
        choices: &[],
    }
}

// Integer specs carry their decimal default explicitly so no allocation or
// runtime formatting is needed while registering the schema.
const fn intv(key: &'static str, default: &'static str, min: i32, max: i32) -> Spec {
    Spec {
        key,
        kind: Kind::Integer,
        default,
        min,
        max,
        max_len: 0,
        choices: &[],
    }
}

static WALLPAPER_MODES: &[&str] = &["fill", "fit", "center", "stretch"];
static NOTIFY_POSITIONS: &[&str] = &["top-right", "top-left", "bottom-right", "bottom-left", "center"];
static ROTATIONS: &[&str] = &["normal", "left", "right", "inverted"];
static SCAN_MODES: &[&str] = &["enforce", "warn", "off"];

static SESSION_SPECS: &[Spec] = &[
    boolean("autostart", true),
    boolean("restore_windows", false),
    boolean("restore_workspaces", true),
    boolean("restore_consent", false),
    intv("logout_timeout_ms", "3000", 500, 30000),
    boolean("save_on_logout", true),
];

static PANEL_SPECS: &[Spec] = &[
    text(
        "order",
        "launcher,window_buttons,workspace_switcher,clock,tray",
        160,
    ),
    boolean("show_launcher", true),
    boolean("show_window_buttons", true),
    boolean("show_workspace_switcher", true),
    boolean("show_clock", true),
    boolean("show_tray", true),
    intv("height", "28", 20, 64),
    boolean("compact", false),
];

static KEYBOARD_SPECS: &[Spec] = &[
    text("layout", "us", 32),
    text("model", "pc105", 32),
    text("options", "", 96),
    intv("repeat_delay", "500", 100, 2000),
    intv("repeat_rate", "25", 1, 100),
];

static DISPLAY_SPECS: &[Spec] = &[
    intv("scale", "100", 100, 400),
    text("resolution", "", 32),
    intv("refresh", "0", 0, 240),
    choice("rotation", "normal", ROTATIONS),
];

static SECURITY_SPECS: &[Spec] = &[
    intv("lock_timeout", "300", 0, 86400),
    boolean("require_auth", true),
    choice("scan_mode", "enforce", SCAN_MODES),
];

static NOTIFICATION_SPECS: &[Spec] = &[
    boolean("enabled", true),
    intv("timeout_ms", "5000", 1000, 60000),
    choice("position", "top-right", NOTIFY_POSITIONS),
    boolean("do_not_disturb", false),
];

static WALLPAPER_SPECS: &[Spec] = &[
    text("path", "", 512),
    choice("mode", "fill", WALLPAPER_MODES),
    boolean("per_workspace", true),
    text("workspace1", "", 512),
    text("workspace2", "", 512),
    text("workspace3", "", 512),
    text("workspace4", "", 512),
];

fn channels() -> [(&'static str, &'static [Spec]); 7] {
    [
        ("xenus.session", SESSION_SPECS),
        ("xenus.panel", PANEL_SPECS),
        ("xenus.keyboard", KEYBOARD_SPECS),
        ("xenus.display", DISPLAY_SPECS),
        ("xenus.security", SECURITY_SPECS),
        ("xenus.notifications", NOTIFICATION_SPECS),
        ("xenus.wallpaper", WALLPAPER_SPECS),
    ]
}

fn cstring(value: &str) -> Option<CString> {
    CString::new(value).ok()
}

fn build_specs(specs: &'static [Spec]) -> Option<Vec<CfgSpec>> {
    let mut out = Vec::with_capacity(specs.len());
    for spec in specs {
        let key = cstring(spec.key)?;
        let default = cstring(spec.default)?;
        let choices: *const *const c_char = if spec.choices.is_empty() {
            core::ptr::null()
        } else {
            let mut ptrs = Vec::with_capacity(spec.choices.len() + 1);
            for choice in spec.choices {
                // Choices must stay valid for the lifetime of the manager.
                let s = cstring(choice)?;
                ptrs.push(s.into_raw() as *const c_char);
            }
            ptrs.push(core::ptr::null());
            Box::leak(ptrs.into_boxed_slice()).as_ptr()
        };
        out.push(CfgSpec {
            key: key.into_raw(),
            typ: match spec.kind {
                Kind::Text => 0,
                Kind::Integer => 1,
                Kind::Boolean => 2,
            },
            default_value: default.into_raw(),
            min_int: spec.min,
            max_int: spec.max,
            max_len: spec.max_len,
            choices,
        });
    }
    Some(out)
}

fn free_specs(specs: &mut [CfgSpec]) {
    for spec in specs {
        unsafe {
            if !spec.key.is_null() {
                drop(CString::from_raw(spec.key as *mut c_char));
            }
            if !spec.default_value.is_null() {
                drop(CString::from_raw(spec.default_value as *mut c_char));
            }
        }
    }
}

/// Register every channel into `manager`.  The manager keeps copies of the
/// keys and defaults; choice strings are leaked because the C manager borrows
/// them for its lifetime (a few hundred bytes per process).
pub extern "C" fn xenus_desktop_config_register(manager: *mut c_void) -> c_int {
    if manager.is_null() {
        return -1;
    }
    MANAGER.store(manager, Ordering::Release);
    unsafe { xenus_cfg_set_notify(manager, 1) };
    for (channel, specs) in channels() {
        let Some(name) = cstring(channel) else {
            return -1;
        };
        let Some(mut cspecs) = build_specs(specs) else {
            return -1;
        };
        let rc = unsafe {
            xenus_cfg_define_channel(manager, name.as_ptr(), cspecs.as_ptr(), cspecs.len())
        };
        free_specs(&mut cspecs);
        if rc != 0 {
            return rc;
        }
    }
    0
}

pub fn bind(manager: *mut c_void) {
    MANAGER.store(manager, Ordering::Release);
}

fn manager() -> Option<*mut c_void> {
    let m = MANAGER.load(Ordering::Acquire);
    if m.is_null() {
        None
    } else {
        Some(m)
    }
}

pub fn last_error() -> String {
    let Some(m) = manager() else {
        return String::new();
    };
    unsafe {
        let p = xenus_cfg_last_error(m as *const c_void);
        util::cstr(p)
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default()
    }
}

pub fn get_string(channel: &str, key: &str, fallback: &str) -> String {
    let Some(m) = manager() else {
        return fallback.to_string();
    };
    let (Some(ch), Some(k)) = (cstring(channel), cstring(key)) else {
        return fallback.to_string();
    };
    unsafe {
        let p = xenus_cfg_channel_get(m as *const c_void, ch.as_ptr(), k.as_ptr());
        util::cstr(p)
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_else(|| fallback.to_string())
    }
}

pub fn get_int(channel: &str, key: &str, fallback: i32) -> i32 {
    let Some(m) = manager() else {
        return fallback;
    };
    let (Some(ch), Some(k)) = (cstring(channel), cstring(key)) else {
        return fallback;
    };
    let mut out: c_int = fallback;
    let rc = unsafe {
        xenus_cfg_channel_get_int(m as *const c_void, ch.as_ptr(), k.as_ptr(), &mut out)
    };
    if rc == 0 {
        out
    } else {
        fallback
    }
}

pub fn get_bool(channel: &str, key: &str, fallback: bool) -> bool {
    let Some(m) = manager() else {
        return fallback;
    };
    let (Some(ch), Some(k)) = (cstring(channel), cstring(key)) else {
        return fallback;
    };
    let mut out: c_int = if fallback { 1 } else { 0 };
    let rc = unsafe {
        xenus_cfg_channel_get_bool(m as *const c_void, ch.as_ptr(), k.as_ptr(), &mut out)
    };
    if rc == 0 {
        out != 0
    } else {
        fallback
    }
}

pub fn set_string(channel: &str, key: &str, value: &str) -> Result<(), String> {
    let Some(m) = manager() else {
        return Err("config manager is not bound".into());
    };
    let (Some(ch), Some(k), Some(v)) = (cstring(channel), cstring(key), cstring(value)) else {
        return Err("invalid text".into());
    };
    let rc = unsafe {
        xenus_cfg_channel_set_string(m, ch.as_ptr(), k.as_ptr(), v.as_ptr())
    };
    if rc == 0 {
        Ok(())
    } else {
        Err(last_error())
    }
}

pub fn set_int(channel: &str, key: &str, value: i32) -> Result<(), String> {
    let Some(m) = manager() else {
        return Err("config manager is not bound".into());
    };
    let (Some(ch), Some(k)) = (cstring(channel), cstring(key)) else {
        return Err("invalid key".into());
    };
    let rc = unsafe { xenus_cfg_channel_set_int(m, ch.as_ptr(), k.as_ptr(), value) };
    if rc == 0 {
        Ok(())
    } else {
        Err(last_error())
    }
}

pub fn set_bool(channel: &str, key: &str, value: bool) -> Result<(), String> {
    let Some(m) = manager() else {
        return Err("config manager is not bound".into());
    };
    let (Some(ch), Some(k)) = (cstring(channel), cstring(key)) else {
        return Err("invalid key".into());
    };
    let rc = unsafe {
        xenus_cfg_channel_set_bool(m, ch.as_ptr(), k.as_ptr(), if value { 1 } else { 0 })
    };
    if rc == 0 {
        Ok(())
    } else {
        Err(last_error())
    }
}

pub fn reset_user(channel: &str, key: &str) -> Result<(), String> {
    let Some(m) = manager() else {
        return Err("config manager is not bound".into());
    };
    let (Some(ch), Some(k)) = (cstring(channel), cstring(key)) else {
        return Err("invalid key".into());
    };
    let rc = unsafe { xenus_cfg_channel_reset_user(m, ch.as_ptr(), k.as_ptr()) };
    if rc == 0 {
        Ok(())
    } else {
        Err(last_error())
    }
}

// ---------------------------------------------------------------- C ABI --

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_config_bind(manager: *mut c_void) {
    bind(manager);
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_config_get_str(
    channel: *const c_char,
    key: *const c_char,
    out: *mut c_char,
    out_size: usize,
) -> c_int {
    let (Some(ch), Some(k)) = (util::cstr(channel), util::cstr(key)) else {
        return -1;
    };
    let ch = String::from_utf8_lossy(ch);
    let k = String::from_utf8_lossy(k);
    let value = get_string(&ch, &k, "");
    if out.is_null() || out_size == 0 || value.len() >= out_size {
        return -1;
    }
    util::copy_cstr(core::slice::from_raw_parts_mut(out as *mut u8, out_size), value.as_bytes());
    0
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_config_get_int(
    channel: *const c_char,
    key: *const c_char,
    fallback: c_int,
) -> c_int {
    let (Some(ch), Some(k)) = (util::cstr(channel), util::cstr(key)) else {
        return fallback;
    };
    get_int(
        &String::from_utf8_lossy(ch),
        &String::from_utf8_lossy(k),
        fallback,
    )
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_config_get_bool(
    channel: *const c_char,
    key: *const c_char,
    fallback: c_int,
) -> c_int {
    let (Some(ch), Some(k)) = (util::cstr(channel), util::cstr(key)) else {
        return fallback;
    };
    if get_bool(
        &String::from_utf8_lossy(ch),
        &String::from_utf8_lossy(k),
        fallback != 0,
    ) {
        1
    } else {
        0
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_config_set_str(
    channel: *const c_char,
    key: *const c_char,
    value: *const c_char,
) -> c_int {
    let (Some(ch), Some(k), Some(v)) = (util::cstr(channel), util::cstr(key), util::cstr(value))
    else {
        return -1;
    };
    match set_string(
        &String::from_utf8_lossy(ch),
        &String::from_utf8_lossy(k),
        &String::from_utf8_lossy(v),
    ) {
        Ok(()) => 0,
        Err(_) => -1,
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_config_set_int(
    channel: *const c_char,
    key: *const c_char,
    value: c_int,
) -> c_int {
    let (Some(ch), Some(k)) = (util::cstr(channel), util::cstr(key)) else {
        return -1;
    };
    match set_int(
        &String::from_utf8_lossy(ch),
        &String::from_utf8_lossy(k),
        value,
    ) {
        Ok(()) => 0,
        Err(_) => -1,
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_config_set_bool(
    channel: *const c_char,
    key: *const c_char,
    value: c_int,
) -> c_int {
    let (Some(ch), Some(k)) = (util::cstr(channel), util::cstr(key)) else {
        return -1;
    };
    match set_bool(
        &String::from_utf8_lossy(ch),
        &String::from_utf8_lossy(k),
        value != 0,
    ) {
        Ok(()) => 0,
        Err(_) => -1,
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_config_reset(
    channel: *const c_char,
    key: *const c_char,
) -> c_int {
    let (Some(ch), Some(k)) = (util::cstr(channel), util::cstr(key)) else {
        return -1;
    };
    match reset_user(&String::from_utf8_lossy(ch), &String::from_utf8_lossy(k)) {
        Ok(()) => 0,
        Err(_) => -1,
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_config_error(out: *mut c_char, out_size: usize) {
    if out.is_null() || out_size == 0 {
        return;
    }
    let message = last_error();
    util::copy_cstr(
        core::slice::from_raw_parts_mut(out as *mut u8, out_size),
        message.as_bytes(),
    );
}
