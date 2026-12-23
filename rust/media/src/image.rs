//! Image decoding to BGRA8888 pixels for direct Xlib XImage upload.
//!
//! FFmpeg's image2 demuxer and per-format decoders handle PNG, JPEG, WebP,
//! GIF, BMP and TIFF without Rust image crates. The first frame of an
//! animated GIF/WebP is decoded; animation playback is intentionally not
//! claimed by this API.

use crate::probe::{ffmpeg_path, probe_path, SigchldDefaultGuard};
use crate::{MEDIA_KIND_IMAGE, MEDIA_KIND_NONE};
use std::process::{Command, Stdio};

pub struct DecodedImage {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u8>,
}

fn fit_dimensions(src_w: i32, src_h: i32, max_w: i32, max_h: i32) -> (i32, i32) {
    let mw = max_w.clamp(1, 4096) as f64;
    let mh = max_h.clamp(1, 4096) as f64;
    let sw = src_w as f64;
    let sh = src_h as f64;
    if sw <= 0.0 || sh <= 0.0 {
        return (0, 0);
    }
    let scale = (mw / sw).min(mh / sh);
    let w = (sw * scale).round().max(1.0) as i32;
    let h = (sh * scale).round().max(1.0) as i32;
    (w.clamp(1, 4096), h.clamp(1, 4096))
}

pub fn load(path: &str, max_w: i32, max_h: i32) -> Result<DecodedImage, String> {
    let info = probe_path(path);
    if !info.error.is_empty() {
        return Err(format!("image probe failed: {}", info.error));
    }
    if info.kind != MEDIA_KIND_IMAGE && info.kind != MEDIA_KIND_NONE {
        return Err("file is not an image".to_string());
    }
    if !info.has_video || info.width <= 0 || info.height <= 0 {
        return Err("image has no visual frame".to_string());
    }
    let (w, h) = fit_dimensions(info.width, info.height, max_w, max_h);
    if w <= 0 || h <= 0 {
        return Err("invalid image dimensions".to_string());
    }
    let scale = format!("scale={w}:{h}:flags=bilinear");
    let _sigchld = SigchldDefaultGuard::borrow();
    let output = Command::new(ffmpeg_path())
        .args([
            "-v",
            "error",
            "-nostdin",
            "-i",
            path,
            "-frames:v",
            "1",
            "-vf",
            &scale,
            "-pix_fmt",
            "bgra",
            "-f",
            "rawvideo",
            "-an",
            "pipe:1",
        ])
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|e| format!("ffmpeg could not decode image: {e}"))?;
    if !output.status.success() {
        return Err("ffmpeg could not decode this image".to_string());
    }
    let expected = (w as usize)
        .checked_mul(h as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "image dimensions overflow".to_string())?;
    if output.stdout.len() != expected {
        return Err(format!(
            "decoder returned {} bytes, expected {}",
            output.stdout.len(),
            expected
        ));
    }
    Ok(DecodedImage {
        width: w,
        height: h,
        pixels: output.stdout,
    })
}
