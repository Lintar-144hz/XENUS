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

#[inline]
fn blend16(a: i32, b: i32, t: i32) -> i32 {
    a + (((b - a) * t) >> 16)
}

#[inline]
fn chunk_pixel(chunk: Option<&[u8]>) -> u32 {
    match chunk {
        Some(c) if c.len() == 4 => u32::from_le_bytes([c[0], c[1], c[2], c[3]]),
        _ => 0,
    }
}

fn upscale_rgba(src: &[u8], sw: usize, sh: usize, dst: &mut [u8], dw: usize, dh: usize) {
    if sw == dw && sh == dh {
        dst[..src.len()].copy_from_slice(src);
        return;
    }

    // Fixed-point (32.32) sample accumulators avoid a division per pixel.
    let xstep = if dw > 1 {
        (((sw - 1) as u64) << 32) / (dw - 1) as u64
    } else {
        0
    };
    let ystep = if dh > 1 {
        (((sh - 1) as u64) << 32) / (dh - 1) as u64
    } else {
        0
    };
    let mut ypos = 0u64;

    for y in 0..dh {
        let (sy0, sy1, fy) = if y == dh - 1 {
            (sh - 1, sh - 1, 0i32)
        } else {
            let mut s0 = (ypos >> 32) as usize;
            if s0 >= sh {
                s0 = sh - 1;
            }
            let s1 = if s0 + 1 < sh { s0 + 1 } else { s0 };
            (s0, s1, ((ypos >> 16) & 0xffff) as i32)
        };
        let row0 = &src[sy0 * sw * 4..sy0 * sw * 4 + sw * 4];
        let row1 = &src[sy1 * sw * 4..sy1 * sw * 4 + sw * 4];
        let out = &mut dst[y * dw * 4..y * dw * 4 + dw * 4];
        let mut it0 = row0.chunks_exact(4);
        let mut it1 = row1.chunks_exact(4);
        // Slide a current/next source-pixel pair instead of indexing the row
        // for every output pixel; x samples are monotonic.
        let mut p00 = chunk_pixel(it0.next());
        let mut p10 = if sw > 1 { chunk_pixel(it0.next()) } else { p00 };
        let mut p01 = chunk_pixel(it1.next());
        let mut p11 = if sw > 1 { chunk_pixel(it1.next()) } else { p01 };
        let mut src_x = 0usize;
        let mut xpos = 0u64;

        for (x, out_px) in out.chunks_exact_mut(4).enumerate() {
            let (sx0, fx) = if x == dw - 1 {
                (sw - 1, 0i32)
            } else {
                let mut s0 = (xpos >> 32) as usize;
                if s0 >= sw {
                    s0 = sw - 1;
                }
                (s0, ((xpos >> 16) & 0xffff) as i32)
            };
            while src_x < sx0 {
                p00 = p10;
                p01 = p11;
                src_x += 1;
                if src_x + 1 < sw {
                    p10 = chunk_pixel(it0.next());
                    p11 = chunk_pixel(it1.next());
                } else {
                    p10 = p00;
                    p11 = p01;
                }
            }

            let r00 = ((p00 >> 16) & 0xff) as i32;
            let g00 = ((p00 >> 8) & 0xff) as i32;
            let b00 = (p00 & 0xff) as i32;
            let r10 = ((p10 >> 16) & 0xff) as i32;
            let g10 = ((p10 >> 8) & 0xff) as i32;
            let b10 = (p10 & 0xff) as i32;
            let r01 = ((p01 >> 16) & 0xff) as i32;
            let g01 = ((p01 >> 8) & 0xff) as i32;
            let b01 = (p01 & 0xff) as i32;
            let r11 = ((p11 >> 16) & 0xff) as i32;
            let g11 = ((p11 >> 8) & 0xff) as i32;
            let b11 = (p11 & 0xff) as i32;

            let r0 = blend16(r00, r10, fx);
            let g0 = blend16(g00, g10, fx);
            let b0 = blend16(b00, b10, fx);
            let r1 = blend16(r01, r11, fx);
            let g1 = blend16(g01, g11, fx);
            let b1 = blend16(b01, b11, fx);

            let r = blend16(r0, r1, fy) as u32;
            let g = blend16(g0, g1, fy) as u32;
            let b = blend16(b0, b1, fy) as u32;
            let packed = ((r & 0xff) << 16) | ((g & 0xff) << 8) | (b & 0xff);
            out_px.copy_from_slice(&packed.to_le_bytes());
            xpos += xstep;
        }
        ypos += ystep;
    }
}

/// Bilinear RGBA upscale used by the shell's gradient wallpaper canvas.
/// Returns 0 on success and -1 for null pointers, non-positive sizes or
/// overflowing dimensions.
#[no_mangle]
pub unsafe extern "C" fn xenus_wallpaper_upscale_rgba(
    src: *const u8,
    src_w: c_int,
    src_h: c_int,
    dst: *mut u8,
    dst_w: c_int,
    dst_h: c_int,
) -> c_int {
    if src.is_null() || dst.is_null() || src_w <= 0 || src_h <= 0 || dst_w <= 0 || dst_h <= 0 {
        return -1;
    }
    let sw = src_w as usize;
    let sh = src_h as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    let src_len = match sw.checked_mul(sh).and_then(|n| n.checked_mul(4)) {
        Some(n) if n <= isize::MAX as usize => n,
        _ => return -1,
    };
    let dst_len = match dw.checked_mul(dh).and_then(|n| n.checked_mul(4)) {
        Some(n) if n <= isize::MAX as usize => n,
        _ => return -1,
    };
    // SAFETY: non-null checked above; lengths were validated against overflow
    // and isize::MAX. The caller owns both buffers for this call; the C API
    // contract requires non-overlapping source and destination.
    let src_slice = core::slice::from_raw_parts(src, src_len);
    let dst_slice = core::slice::from_raw_parts_mut(dst, dst_len);
    upscale_rgba(src_slice, sw, sh, dst_slice, dw, dh);
    0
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

#[cfg(test)]
mod tests {
    use super::*;

    fn upscale(src: &[u8], sw: i32, sh: i32, dst: &mut [u8], dw: i32, dh: i32) -> i32 {
        unsafe {
            xenus_wallpaper_upscale_rgba(
                src.as_ptr(),
                sw,
                sh,
                dst.as_mut_ptr(),
                dw,
                dh,
            )
        }
    }

    #[test]
    fn upscale_copies_same_size_and_rejects_invalid_arguments() {
        let src = [1u8, 2, 3, 0, 4, 5, 6, 0];
        let mut dst = [0u8; 8];
        assert_eq!(upscale(&src, 2, 1, &mut dst, 2, 1), 0);
        assert_eq!(dst, src);
        assert_eq!(upscale(&src, 2, 1, &mut dst, 0, 1), -1);
        assert_eq!(upscale(&src, -1, 1, &mut dst, 2, 1), -1);
        unsafe {
            assert_eq!(
                xenus_wallpaper_upscale_rgba(
                    core::ptr::null(),
                    2,
                    1,
                    dst.as_mut_ptr(),
                    2,
                    1,
                ),
                -1
            );
        }
    }

    #[test]
    fn upscale_preserves_corners_and_interpolates_edges() {
        let mut src = [0u8; 2 * 2 * 4];
        let pixels = [0x000000u32, 0xff0000, 0x00ff00, 0x0000ff];
        for (i, px) in pixels.iter().enumerate() {
            src[i * 4..i * 4 + 4].copy_from_slice(&px.to_le_bytes());
        }
        let mut dst = [0u8; 4 * 4 * 4];
        assert_eq!(upscale(&src, 2, 2, &mut dst, 4, 4), 0);
        let px = |x: usize, y: usize| {
            u32::from_le_bytes([
                dst[(y * 4 + x) * 4],
                dst[(y * 4 + x) * 4 + 1],
                dst[(y * 4 + x) * 4 + 2],
                dst[(y * 4 + x) * 4 + 3],
            ])
        };
        assert_eq!(px(0, 0), 0x000000);
        assert_eq!(px(3, 0), 0xff0000);
        assert_eq!(px(0, 3), 0x00ff00);
        assert_eq!(px(3, 3), 0x0000ff);
        let edge = px(1, 0);
        assert!(edge == 0x540000 || edge == 0x550000);
    }

    #[test]
    fn upscale_keeps_solid_image_solid_for_odd_dimensions() {
        let mut src = [0u8; 3 * 2 * 4];
        let solid = 0x112233u32.to_le_bytes();
        for chunk in src.chunks_exact_mut(4) {
            chunk.copy_from_slice(&solid);
        }
        let mut dst = [0u8; 5 * 4 * 4];
        assert_eq!(upscale(&src, 3, 2, &mut dst, 5, 4), 0);
        for chunk in dst.chunks_exact(4) {
            assert_eq!(chunk, solid);
        }
    }
}
