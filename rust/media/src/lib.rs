//! XENUS native multimedia engine.
//!
//! Design constraints preserved from the C11/Xlib desktop:
//! * in-process library, no daemon, no worker thread, no private event loop;
//! * the desktop poll loop calls `xenus_media_tick()` and may poll the video
//!   pipe fd returned by `xenus_media_poll_fd()`; if audio fails or hangs, a
//!   video playback retries video-only and reports `audio_muted` instead of
//!   losing its picture;
//! * codecs and demuxing use the already-installed FFmpeg CLI via direct
//!   `Command` execution (never a shell), because no Rust codec crates are
//!   available offline and FFmpeg development headers are not installed;
//! * PulseAudio output goes through FFmpeg's pulse muxer, which honours the
//!   Termux bridge `PULSE_SERVER`/`PULSE_COOKIE` environment;
//! * no unwrap/expect on external input; panics abort at the C ABI boundary.

#![allow(clippy::missing_safety_doc)]

use core::ffi::c_char;
use std::ffi::CStr;
use std::sync::atomic::{AtomicI32, Ordering};

mod image;
mod player;
mod probe;

pub const MEDIA_KIND_NONE: i32 = 0;
pub const MEDIA_KIND_IMAGE: i32 = 1;
pub const MEDIA_KIND_VIDEO: i32 = 2;
pub const MEDIA_KIND_AUDIO: i32 = 3;

pub const PLAY_STOPPED: i32 = 0;
pub const PLAY_PLAYING: i32 = 1;
pub const PLAY_PAUSED: i32 = 2;
pub const PLAY_ENDED: i32 = 3;
pub const PLAY_ERROR: i32 = 4;

static ERROR_CODE: AtomicI32 = AtomicI32::new(0);

#[repr(C)]
pub struct XenusMediaInfo {
    pub kind: i32,
    pub width: i32,
    pub height: i32,
    pub duration: f64,
    pub has_video: i32,
    pub has_audio: i32,
    pub hw_accel: i32,
    pub video_codec: [u8; 32],
    pub audio_codec: [u8; 32],
    pub error: [u8; 256],
}

pub struct ProbeInfo {
    pub kind: i32,
    pub width: i32,
    pub height: i32,
    pub duration: f64,
    pub has_video: bool,
    pub has_audio: bool,
    pub video_codec: String,
    pub audio_codec: String,
    pub hw_accel: bool,
    pub error: String,
}

impl ProbeInfo {
    pub fn failed(message: &str) -> Self {
        ProbeInfo {
            kind: MEDIA_KIND_NONE,
            width: 0,
            height: 0,
            duration: 0.0,
            has_video: false,
            has_audio: false,
            video_codec: String::new(),
            audio_codec: String::new(),
            hw_accel: false,
            error: message.to_string(),
        }
    }
}

pub fn set_error(message: &str) {
    ERROR_CODE.store(1, Ordering::Relaxed);
    let _ = message;
    player::set_last_error(message);
}

pub fn clear_error() {
    ERROR_CODE.store(0, Ordering::Relaxed);
    player::clear_last_error();
}

pub fn cstr_to_string(ptr: *const c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    // SAFETY: the C caller guarantees a NUL-terminated string for the duration
    // of this call; CStr validates and copies before the pointer can go away.
    let bytes = unsafe { CStr::from_ptr(ptr) }.to_bytes();
    if bytes.is_empty() || bytes.len() > 4096 || bytes.contains(&0) {
        return None;
    }
    std::str::from_utf8(bytes).ok().map(|s| s.to_string())
}

fn copy_str_field(dst: &mut [u8], src: &str) {
    dst.fill(0);
    let bytes = src.as_bytes();
    let n = bytes.len().min(dst.len().saturating_sub(1));
    dst[..n].copy_from_slice(&bytes[..n]);
    if dst.len() > n {
        dst[n] = 0;
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_media_probe(
    path: *const c_char,
    out: *mut XenusMediaInfo,
) -> i32 {
    if out.is_null() {
        return -1;
    }
    let p = match cstr_to_string(path) {
        Some(p) => p,
        None => {
            let mut info = XenusMediaInfo {
                kind: MEDIA_KIND_NONE,
                width: 0,
                height: 0,
                duration: 0.0,
                has_video: 0,
                has_audio: 0,
                hw_accel: 0,
                video_codec: [0; 32],
                audio_codec: [0; 32],
                error: [0; 256],
            };
            copy_str_field(&mut info.error, "invalid media path");
            // SAFETY: `out` was null-checked and has C struct layout.
            *out = info;
            return -1;
        }
    };
    let info = probe::probe_path(&p);
    let mut result = XenusMediaInfo {
        kind: info.kind,
        width: info.width,
        height: info.height,
        duration: info.duration,
        has_video: i32::from(info.has_video),
        has_audio: i32::from(info.has_audio),
        hw_accel: i32::from(info.hw_accel),
        video_codec: [0; 32],
        audio_codec: [0; 32],
        error: [0; 256],
    };
    copy_str_field(&mut result.video_codec, &info.video_codec);
    copy_str_field(&mut result.audio_codec, &info.audio_codec);
    copy_str_field(&mut result.error, &info.error);
    // SAFETY: `out` was null-checked and points to a writable C struct.
    *out = result;
    if info.error.is_empty() {
        0
    } else {
        -1
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_media_kind_for_path(path: *const c_char) -> i32 {
    match cstr_to_string(path) {
        Some(p) => probe::kind_for_path(&p),
        None => MEDIA_KIND_NONE,
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_media_image_load(
    path: *const c_char,
    max_w: i32,
    max_h: i32,
    out_pixels: *mut *mut u8,
    out_w: *mut i32,
    out_h: *mut i32,
) -> i32 {
    if out_pixels.is_null() || out_w.is_null() || out_h.is_null() {
        return -1;
    }
    // SAFETY: output pointers were checked above.
    unsafe {
        *out_pixels = std::ptr::null_mut();
        *out_w = 0;
        *out_h = 0;
    }
    let p = match cstr_to_string(path) {
        Some(p) => p,
        None => {
            set_error("invalid image path");
            return -1;
        }
    };
    match image::load(&p, max_w, max_h) {
        Ok(decoded) => {
            if decoded.pixels.is_empty() {
                set_error("decoder returned no pixels");
                return -1;
            }
            clear_error();
            let boxed = decoded.pixels.into_boxed_slice();
            let raw = Box::into_raw(boxed) as *mut u8;
            // SAFETY: outputs checked; raw is a valid allocation of
            // width*height*4 bytes released only through
            // xenus_media_image_free with matching dimensions.
            unsafe {
                *out_pixels = raw;
                *out_w = decoded.width;
                *out_h = decoded.height;
            }
            0
        }
        Err(message) => {
            set_error(&message);
            -1
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_media_image_free(pixels: *mut u8, width: i32, height: i32) {
    if pixels.is_null() || width <= 0 || height <= 0 {
        return;
    }
    let len = match (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
    {
        Some(n) if n > 0 && n <= 512 * 1024 * 1024 => n,
        _ => return,
    };
    // SAFETY: pixels was produced by xenus_media_image_load with these exact
    // dimensions and ownership is transferred back to Rust here.
    let slice = std::ptr::slice_from_raw_parts_mut(pixels, len);
    unsafe {
        drop(Box::from_raw(slice));
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_media_play_start(
    path: *const c_char,
    kind: i32,
    view_w: i32,
    view_h: i32,
) -> i32 {
    let p = match cstr_to_string(path) {
        Some(p) => p,
        None => {
            set_error("invalid media path");
            return -1;
        }
    };
    if kind != MEDIA_KIND_AUDIO && kind != MEDIA_KIND_VIDEO {
        set_error("playback requires an audio or video media kind");
        return -1;
    }
    match player::start(&p, kind, view_w.max(64), view_h.max(64)) {
        Ok(()) => {
            clear_error();
            0
        }
        Err(message) => {
            set_error(&message);
            -1
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_media_play_stop() -> i32 {
    player::stop();
    0
}

#[no_mangle]
pub unsafe extern "C" fn xenus_media_play_toggle_pause() -> i32 {
    player::toggle_pause()
}

#[no_mangle]
pub unsafe extern "C" fn xenus_media_play_seek(seconds: f64) -> i32 {
    player::seek(seconds)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_media_play_restart() -> i32 {
    player::seek(0.0)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_media_play_state() -> i32 {
    player::state()
}

#[no_mangle]
pub unsafe extern "C" fn xenus_media_play_position() -> f64 {
    player::position()
}

#[no_mangle]
pub unsafe extern "C" fn xenus_media_play_duration() -> f64 {
    player::duration()
}

/* Non-zero when a video is playing video-only because its audio output could
 * not be started. Audio-only playback never sets this; it reports an error. */
#[no_mangle]
pub unsafe extern "C" fn xenus_media_play_audio_muted() -> i32 {
    player::audio_muted()
}

#[no_mangle]
pub unsafe extern "C" fn xenus_media_poll_fd() -> i32 {
    player::poll_fd()
}

#[no_mangle]
pub unsafe extern "C" fn xenus_media_timeout_ms() -> i32 {
    player::timeout_ms()
}

#[no_mangle]
pub unsafe extern "C" fn xenus_media_tick() {
    player::tick();
}

#[no_mangle]
pub unsafe extern "C" fn xenus_media_frame(
    out_w: *mut i32,
    out_h: *mut i32,
    out_serial: *mut u64,
) -> *const u8 {
    player::frame_ptr(out_w, out_h, out_serial)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_media_last_error() -> *const c_char {
    // Kept in a static CString inside player for a stable pointer.
    player::last_error_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn xenus_media_backend() -> *const c_char {
    static BACKEND: &[u8] = b"Rust xenus-media + FFmpeg CLI (direct exec; no shell)\0";
    BACKEND.as_ptr() as *const c_char
}

#[no_mangle]
pub unsafe extern "C" fn xenus_media_hwaccel_status() -> *const c_char {
    static HW: &[u8] = b"hardware decode requested (-hwaccel auto; /dev/dri present)\0";
    static SOFT: &[u8] = b"software decode (no /dev/dri render node)\0";
    if probe::hwaccel_available() {
        HW.as_ptr() as *const c_char
    } else {
        SOFT.as_ptr() as *const c_char
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_media_error_code() -> i32 {
    ERROR_CODE.load(Ordering::Relaxed)
}
