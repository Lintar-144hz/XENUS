//! Wallpaper geometry and image header validation.
//!
//! No image decoder and no external crates: this module validates the file
//! signature and dimensions of formats the desktop can hand to the existing
//! root-pixmap renderer, and computes placement rectangles for the four
//! supported scaling modes.  Rendering stays in C/X11; this is pure,
//! allocation-free logic exported over the C ABI.

use std::ffi::CStr;
use std::fs::File;
use std::io::Read;
use std::os::raw::{c_char, c_int};

const MODE_FILL: c_int = 0;
const MODE_FIT: c_int = 1;
const MODE_CENTER: c_int = 2;
const MODE_STRETCH: c_int = 3;

fn be16(b: &[u8], o: usize) -> u32 {
    ((b[o] as u32) << 8) | b[o + 1] as u32
}

fn be32(b: &[u8], o: usize) -> u32 {
    ((b[o] as u32) << 24) | ((b[o + 1] as u32) << 16) | ((b[o + 2] as u32) << 8) | b[o + 3] as u32
}

fn le16(b: &[u8], o: usize) -> u32 {
    (b[o] as u32) | ((b[o + 1] as u32) << 8)
}

fn le32(b: &[u8], o: usize) -> u32 {
    (b[o] as u32) | ((b[o + 1] as u32) << 8) | ((b[o + 2] as u32) << 16) | ((b[o + 3] as u32) << 24)
}

fn probe_png(h: &[u8]) -> Option<(u32, u32)> {
    if h.len() >= 24 && &h[..8] == b"\x89PNG\r\n\x1a\n" && &h[12..16] == b"IHDR" {
        Some((be32(h, 16), be32(h, 20)))
    } else {
        None
    }
}

fn probe_jpeg(h: &[u8]) -> Option<(u32, u32)> {
    if h.len() < 4 || h[0] != 0xff || h[1] != 0xd8 {
        return None;
    }
    let mut i = 2usize;
    while i + 9 < h.len() {
        if h[i] != 0xff {
            i += 1;
            continue;
        }
        let marker = h[i + 1];
        i += 2;
        if marker == 0xd8 || marker == 0xd9 || (0xd0..=0xd7).contains(&marker) {
            continue;
        }
        if i + 1 >= h.len() {
            break;
        }
        let len = be16(h, i) as usize;
        if len < 2 || i + len > h.len() {
            break;
        }
        if (0xc0..=0xc3).contains(&marker) || (0xc5..=0xc7).contains(&marker)
            || (0xc9..=0xcb).contains(&marker) || (0xcd..=0xcf).contains(&marker)
        {
            if len >= 7 {
                return Some((be16(h, i + 5), be16(h, i + 3)));
            }
            return None;
        }
        i += len;
    }
    None
}

fn probe_bmp(h: &[u8]) -> Option<(u32, u32)> {
    if h.len() >= 26 && &h[..2] == b"BM" {
        let w = le32(h, 18) as i32;
        let hh = le32(h, 22) as i32;
        if w > 0 && hh != 0 {
            return Some((w as u32, hh.unsigned_abs()));
        }
    }
    None
}

fn probe_gif(h: &[u8]) -> Option<(u32, u32)> {
    if h.len() >= 10 && (&h[..6] == b"GIF87a" || &h[..6] == b"GIF89a") {
        Some((le16(h, 6), le16(h, 8)))
    } else {
        None
    }
}

/// Validate an image file and report its pixel dimensions.
/// Return 0 on success, -1 for unreadable/invalid files, -2 for a supported
/// extension whose content does not match a known image header.
#[no_mangle]
pub extern "C" fn xenus_wallpaper_probe(path: *const c_char, w: *mut c_int, h: *mut c_int) -> c_int {
    if path.is_null() || w.is_null() || h.is_null() {
        return -1;
    }
    let cpath = match unsafe { CStr::from_ptr(path) }.to_str() {
        Ok(s) => s,
        Err(_) => return -1,
    };
    let mut f = match File::open(cpath) {
        Ok(f) => f,
        Err(_) => return -1,
    };
    let mut head = [0u8; 65536];
    let n = match f.read(&mut head) {
        Ok(n) => n,
        Err(_) => return -1,
    };
    let head = &head[..n];
    let dims = probe_png(head)
        .or_else(|| probe_jpeg(head))
        .or_else(|| probe_bmp(head))
        .or_else(|| probe_gif(head));
    match dims {
        Some((iw, ih)) if iw > 0 && ih > 0 => {
            unsafe {
                *w = iw.min(i32::MAX as u32) as c_int;
                *h = ih.min(i32::MAX as u32) as c_int;
            }
            0
        }
        _ => -2,
    }
}

/// Map a mode name to the numeric mode used by the renderer.
#[no_mangle]
pub extern "C" fn xenus_wallpaper_mode(name: *const c_char) -> c_int {
    if name.is_null() {
        return -1;
    }
    let s = match unsafe { CStr::from_ptr(name) }.to_str() {
        Ok(s) => s,
        Err(_) => return -1,
    };
    match s {
        "fill" => MODE_FILL,
        "fit" => MODE_FIT,
        "center" => MODE_CENTER,
        "stretch" => MODE_STRETCH,
        _ => -1,
    }
}

/// Compute the destination rectangle for a mode.  Output pointers may be
/// null.  Returns 0 or -1 for invalid dimensions.
#[no_mangle]
pub extern "C" fn xenus_wallpaper_geometry(
    mode: c_int,
    iw: c_int,
    ih: c_int,
    sw: c_int,
    sh: c_int,
    x: *mut c_int,
    y: *mut c_int,
    w: *mut c_int,
    h: *mut c_int,
) -> c_int {
    if iw <= 0 || ih <= 0 || sw <= 0 || sh <= 0 {
        return -1;
    }
    let (mut dw, mut dh) = (iw, ih);
    match mode {
        MODE_FILL | MODE_FIT => {
            let sx = (sw as i64) * 1_000_000 / iw as i64;
            let sy = (sh as i64) * 1_000_000 / ih as i64;
            let s = if mode == MODE_FILL { sx.max(sy) } else { sx.min(sy) };
            dw = ((iw as i64) * s / 1_000_000).max(1) as c_int;
            dh = ((ih as i64) * s / 1_000_000).max(1) as c_int;
        }
        MODE_STRETCH => {
            dw = sw;
            dh = sh;
        }
        MODE_CENTER => {}
        _ => return -1,
    }
    let dx = (sw - dw) / 2;
    let dy = (sh - dh) / 2;
    unsafe {
        if !x.is_null() {
            *x = dx;
        }
        if !y.is_null() {
            *y = dy;
        }
        if !w.is_null() {
            *w = dw;
        }
        if !h.is_null() {
            *h = dh;
        }
    }
    0
}
