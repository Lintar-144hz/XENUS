//! Per-workspace wallpaper selection, validation and mode mapping.
//!
//! The actual pixel drawing is delegated to the existing wallpaper backends
//! (feh on X11, or the gradient fallback) through the C bridge.  This module
//! never writes temporary images and needs no compositor.

use core::ffi::{c_char, c_int};
use std::fs::File;
use std::io::Read;
use std::path::Path;

use crate::config;
use crate::util;

pub const MODE_FILL: i32 = 0;
pub const MODE_FIT: i32 = 1;
pub const MODE_STRETCH: i32 = 2;
pub const MODE_CENTER: i32 = 3;

pub fn mode_name(mode: i32) -> &'static str {
    match mode {
        MODE_FIT => "fit",
        MODE_STRETCH => "stretch",
        MODE_CENTER => "center",
        _ => "fill",
    }
}

pub fn mode_index(name: &str) -> i32 {
    match name {
        "fit" => MODE_FIT,
        "stretch" => MODE_STRETCH,
        "center" => MODE_CENTER,
        _ => MODE_FILL,
    }
}

/// Validate that `path` is a regular, readable image of a supported format.
/// The check is intentionally cheap: metadata plus a 16-byte magic prefix.
pub fn validate_image(path: &str) -> Result<(), String> {
    if path.is_empty() || path.len() >= 512 || path.bytes().any(|b| b == 0 || b == b'\n') {
        return Err("invalid wallpaper path".into());
    }
    let p = Path::new(path);
    let meta = std::fs::metadata(p).map_err(|_| "wallpaper is not readable".to_string())?;
    if !meta.is_file() {
        return Err("wallpaper is not a regular file".into());
    }
    if meta.len() < 12 || meta.len() > 128 * 1024 * 1024 {
        return Err("wallpaper size is not supported".into());
    }
    let mut head = [0u8; 16];
    let mut file = File::open(p).map_err(|_| "wallpaper is not readable".to_string())?;
    let n = file.read(&mut head).map_err(|_| "wallpaper is not readable".to_string())?;
    if n < 12 {
        return Err("wallpaper is truncated".into());
    }
    let supported = head.starts_with(&[0x89, b'P', b'N', b'G'])
        || head.starts_with(&[0xFF, 0xD8, 0xFF])
        || head.starts_with(b"GIF8")
        || head.starts_with(b"BM")
        || (head.starts_with(b"RIFF") && &head[8..12] == b"WEBP")
        || head.starts_with(&[0x49, 0x49, 0x2A, 0x00])
        || head.starts_with(&[0x4D, 0x4D, 0x00, 0x2A]);
    if !supported {
        return Err("wallpaper format is not supported".into());
    }
    Ok(())
}

/// Resolve the effective wallpaper for `workspace` (0-based).
/// Returns the path (empty when only the gradient should be shown) and the
/// backend mode index.
pub fn resolve(workspace: i32) -> (String, i32) {
    let ws = workspace.clamp(0, 15);
    let mode = mode_index(&config::get_string("xenus.wallpaper", "mode", "fill"));
    let per_workspace = config::get_bool("xenus.wallpaper", "per_workspace", true);
    let mut path = String::new();
    if per_workspace && ws < 4 {
        path = config::get_string(
            "xenus.wallpaper",
            &format!("workspace{}", ws + 1),
            "",
        );
    }
    if path.is_empty() {
        path = config::get_string("xenus.wallpaper", "path", "");
    }
    if path.is_empty() {
        return (String::new(), mode);
    }
    if validate_image(&path).is_err() {
        return (String::new(), mode);
    }
    (path, mode)
}

/// Set (or clear, with an empty path) the wallpaper of one workspace.
pub fn set(workspace: i32, path: &str, mode: i32) -> Result<(), String> {
    if !(0..4).contains(&workspace) {
        return Err("workspace must be between 0 and 3".into());
    }
    if !path.is_empty() {
        validate_image(path)?;
    }
    config::set_string(
        "xenus.wallpaper",
        &format!("workspace{}", workspace + 1),
        path,
    )?;
    if path.is_empty() {
        return Ok(());
    }
    config::set_string("xenus.wallpaper", "mode", mode_name(mode))
}

pub fn set_mode(mode: i32) -> Result<(), String> {
    config::set_string("xenus.wallpaper", "mode", mode_name(mode))
}

pub fn set_per_workspace(enabled: bool) -> Result<(), String> {
    config::set_bool("xenus.wallpaper", "per_workspace", enabled)
}

// ---------------------------------------------------------------- C ABI --

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_wallpaper_resolve(
    workspace: c_int,
    out_path: *mut c_char,
    path_size: usize,
    out_mode: *mut c_int,
) -> c_int {
    if out_path.is_null() || path_size == 0 {
        return -1;
    }
    let (path, mode) = resolve(workspace);
    util::copy_cstr(
        core::slice::from_raw_parts_mut(out_path as *mut u8, path_size),
        path.as_bytes(),
    );
    if !out_mode.is_null() {
        *out_mode = mode;
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_wallpaper_validate(path: *const c_char) -> c_int {
    let Some(bytes) = util::cstr(path) else {
        return -1;
    };
    let path = String::from_utf8_lossy(bytes);
    if validate_image(&path).is_ok() {
        0
    } else {
        -1
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_wallpaper_set(
    workspace: c_int,
    path: *const c_char,
    mode: c_int,
) -> c_int {
    let path = util::cstr(path)
        .map(|b| String::from_utf8_lossy(b).into_owned())
        .unwrap_or_default();
    match set(workspace, &path, mode) {
        Ok(()) => 0,
        Err(_) => -1,
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_wallpaper_set_mode(mode: c_int) -> c_int {
    match set_mode(mode) {
        Ok(()) => 0,
        Err(_) => -1,
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_wallpaper_set_per_workspace(enabled: c_int) -> c_int {
    match set_per_workspace(enabled != 0) {
        Ok(()) => 0,
        Err(_) => -1,
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_wallpaper_mode(path: *const c_char) -> c_int {
    let Some(bytes) = util::cstr(path) else {
        return MODE_FILL;
    };
    mode_index(&String::from_utf8_lossy(bytes))
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_wallpaper_error(
    path: *const c_char,
    out: *mut c_char,
    out_size: usize,
) {
    if out.is_null() || out_size == 0 {
        return;
    }
    let message = util::cstr(path)
        .map(|b| validate_image(&String::from_utf8_lossy(b)).err().unwrap_or_default())
        .unwrap_or_else(|| "invalid wallpaper path".to_string());
    util::copy_cstr(
        core::slice::from_raw_parts_mut(out as *mut u8, out_size),
        message.as_bytes(),
    );
}
