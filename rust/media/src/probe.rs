//! Media probing and capability detection through the installed ffprobe/FFmpeg.
//!
//! All paths are absolute, existing regular files; ffprobe is executed
//! directly without a shell. JSON is avoided in favour of the stable compact
//! `key=value|...` output format, so no external parser crate is needed.

use crate::{ProbeInfo, MEDIA_KIND_AUDIO, MEDIA_KIND_IMAGE, MEDIA_KIND_NONE, MEDIA_KIND_VIDEO};
use std::fs;
use std::os::unix::fs::FileTypeExt;
use std::path::Path;
use std::process::{Command, Stdio};

const SIGCHLD: i32 = 17;
const SIG_DFL: usize = 0;
const SIG_ERR: usize = usize::MAX;

extern "C" {
    fn signal(sig: i32, handler: usize) -> usize;
}

/// Borrow SIG_DFL for a synchronous child wait.
///
/// The XENUS desktop installs SIGCHLD=SIG_IGN for fire-and-forget app
/// spawning, which makes waitpid(2) fail with ECHILD. The same pattern is
/// used by src/security/sandbox.c: the process is single-threaded and the
/// previous disposition is restored as soon as the command finishes.
pub(crate) struct SigchldDefaultGuard {
    old: usize,
    active: bool,
}

impl SigchldDefaultGuard {
    pub(crate) fn borrow() -> Self {
        // SAFETY: single-threaded engine, signal() only swaps the global
        // disposition; the guard restores it on drop.
        let old = unsafe { signal(SIGCHLD, SIG_DFL) };
        SigchldDefaultGuard {
            old,
            active: old != SIG_ERR,
        }
    }
}

impl Drop for SigchldDefaultGuard {
    fn drop(&mut self) {
        if self.active {
            // SAFETY: restores the disposition returned by signal().
            unsafe {
                signal(SIGCHLD, self.old);
            }
        }
    }
}

const IMAGE_EXTS: &[&str] = &[
    "png", "jpg", "jpeg", "webp", "gif", "bmp", "tif", "tiff", "ico",
];
const VIDEO_EXTS: &[&str] = &[
    "mp4", "mkv", "webm", "avi", "mov", "m4v", "mpg", "mpeg", "flv", "wmv", "3gp", "ts",
];
const AUDIO_EXTS: &[&str] = &[
    "mp3", "flac", "wav", "ogg", "oga", "m4a", "aac", "opus", "wma",
];

pub fn extension(path: &str) -> String {
    match Path::new(path).extension().and_then(|s| s.to_str()) {
        Some(ext) => ext.to_ascii_lowercase(),
        None => String::new(),
    }
}

pub fn kind_for_path(path: &str) -> i32 {
    let ext = extension(path);
    if IMAGE_EXTS.iter().any(|e| *e == ext) {
        MEDIA_KIND_IMAGE
    } else if VIDEO_EXTS.iter().any(|e| *e == ext) {
        MEDIA_KIND_VIDEO
    } else if AUDIO_EXTS.iter().any(|e| *e == ext) {
        MEDIA_KIND_AUDIO
    } else {
        MEDIA_KIND_NONE
    }
}

pub fn hwaccel_available() -> bool {
    let render = Path::new("/dev/dri/renderD128");
    let card = Path::new("/dev/dri/card0");
    let usable = |p: &Path| {
        fs::metadata(p)
            .map(|m| m.file_type().is_char_device())
            .unwrap_or(false)
    };
    usable(render) || usable(card)
}

fn validate_path(path: &str, what: &str) -> Result<(), String> {
    if path.len() > 4000 || !path.starts_with('/') {
        return Err(format!("{what}: path must be an absolute local file"));
    }
    if path.bytes().any(|b| b == 0 || b == b'\n' || b == b'\r') {
        return Err(format!("{what}: unsupported control character in path"));
    }
    let meta = fs::metadata(path).map_err(|e| format!("{what}: {e}"))?;
    if !meta.is_file() {
        return Err(format!("{what}: not a regular file"));
    }
    Ok(())
}

fn run_ffprobe(path: &str) -> Result<String, String> {
    let _sigchld = SigchldDefaultGuard::borrow();
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration:stream=codec_type,codec_name,width,height",
            "-of",
            "compact=p=0:nk=0",
            path,
        ])
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|e| format!("ffprobe could not be executed: {e}"))?;
    if !output.status.success() {
        return Err("ffprobe rejected this file (unsupported or corrupt media)".to_string());
    }
    String::from_utf8(output.stdout).map_err(|_| "ffprobe returned non-UTF-8 output".to_string())
}

pub fn probe_path(path: &str) -> ProbeInfo {
    if let Err(e) = validate_path(path, "probe") {
        return ProbeInfo::failed(&e);
    }
    let text = match run_ffprobe(path) {
        Ok(t) => t,
        Err(e) => return ProbeInfo::failed(&e),
    };
    let mut info = ProbeInfo {
        kind: MEDIA_KIND_NONE,
        width: 0,
        height: 0,
        duration: 0.0,
        has_video: false,
        has_audio: false,
        video_codec: String::new(),
        audio_codec: String::new(),
        hw_accel: false,
        error: String::new(),
    };
    let mut seen_video = false;
    let mut seen_audio = false;
    for line in text.lines() {
        let mut codec_name = String::new();
        let mut codec_type = String::new();
        let mut width = 0i32;
        let mut height = 0i32;
        for pair in line.split('|') {
            let mut kv = pair.splitn(2, '=');
            let key = kv.next().unwrap_or("");
            let value = kv.next().unwrap_or("");
            match key {
                "codec_name" => codec_name = value.to_string(),
                "codec_type" => codec_type = value.to_string(),
                "width" => width = value.parse::<i32>().unwrap_or(0),
                "height" => height = value.parse::<i32>().unwrap_or(0),
                "duration" => {
                    if let Ok(d) = value.parse::<f64>() {
                        if d.is_finite() && d > 0.0 {
                            info.duration = d;
                        }
                    }
                }
                _ => {}
            }
        }
        if codec_type == "video" && !seen_video {
            seen_video = true;
            info.has_video = true;
            info.width = width;
            info.height = height;
            info.video_codec = codec_name;
        } else if codec_type == "audio" && !seen_audio {
            seen_audio = true;
            info.has_audio = true;
            info.audio_codec = codec_name;
        }
    }
    if !seen_video && !seen_audio {
        return ProbeInfo::failed("no audio or video stream found");
    }
    let ext_kind = kind_for_path(path);
    info.kind = if ext_kind != MEDIA_KIND_NONE {
        ext_kind
    } else if info.has_video && info.has_audio {
        MEDIA_KIND_VIDEO
    } else if info.has_video {
        MEDIA_KIND_VIDEO
    } else {
        MEDIA_KIND_AUDIO
    };
    if info.kind == MEDIA_KIND_IMAGE && info.width <= 0 && info.height <= 0 {
        return ProbeInfo::failed("image has no usable dimensions");
    }
    if info.kind == MEDIA_KIND_VIDEO && (info.width <= 0 || info.height <= 0) {
        return ProbeInfo::failed("video stream has no usable dimensions");
    }
    if info.kind == MEDIA_KIND_AUDIO && !info.has_audio {
        return ProbeInfo::failed("audio file has no audio stream");
    }
    info.hw_accel = info.kind == MEDIA_KIND_VIDEO && hwaccel_available();
    info
}

pub fn ffmpeg_path() -> &'static str {
    "ffmpeg"
}
