//! Single-session audio/video playback engine.
//!
//! No thread, no daemon, no private event loop: one FFmpeg child decodes and
//! outputs either raw BGRA frames (video, on a non-blocking pipe) or PCM to
//! PulseAudio (FFmpeg pulse muxer), or both in one process so audio/video
//! stay synchronised. If audio fails or stalls, video retries video-only
//! instead of surfacing a fatal error with no picture. The desktop poll loop
//! drives `tick()` and can poll the video pipe fd for wakeups. Pause uses
//! SIGSTOP/SIGCONT; seek restarts the child at the requested offset with the
//! same environment.

use crate::probe::{ffmpeg_path, hwaccel_available, probe_path};
use crate::{
    PLAY_ENDED, PLAY_ERROR, PLAY_PAUSED, PLAY_PLAYING, PLAY_STOPPED, MEDIA_KIND_AUDIO,
    MEDIA_KIND_VIDEO,
};
use core::ffi::{c_char, c_int};
use std::ffi::CString;
use std::io::{ErrorKind, Read};
use std::os::unix::io::AsRawFd;
use std::process::{Child, ChildStderr, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

const F_GETFL: c_int = 3;
const F_SETFL: c_int = 4;
const O_NONBLOCK: c_int = 0o4000;
const SIGSTOP: c_int = 19;
const SIGCONT: c_int = 18;
/* If a video with audio produces no frame and no error (for example a
 * PulseAudio daemon that accepts TCP but never completes the handshake),
 * retry the same timestamps video-only instead of leaving a black window. */
const AUDIO_START_TIMEOUT: Duration = Duration::from_millis(4000);

extern "C" {
    fn fcntl(fd: c_int, cmd: c_int, ...) -> c_int;
    fn kill(pid: i32, sig: c_int) -> c_int;
}

struct Player {
    path: String,
    kind: i32,
    duration: f64,
    has_audio: bool,
    audio_muted: bool,
    hw_accel: bool,
    out_w: i32,
    out_h: i32,
    frame_size: usize,
    child: Child,
    stdout: Option<ChildStdout>,
    stderr: Option<ChildStderr>,
    pending: Vec<u8>,
    frame: Vec<u8>,
    serial: u64,
    state: i32,
    accumulated: f64,
    run_started: Option<Instant>,
    video_eof: bool,
    stderr_eof: bool,
    stderr_buf: Vec<u8>,
    spawned_at: Instant,
    spawn_frame_seen: bool,
}

static mut PLAYER: Option<Player> = None;
static mut LAST_ERROR: Option<CString> = None;

fn to_cstring(message: &str) -> CString {
    let clean: String = message
        .chars()
        .map(|c| if c == '\0' { ' ' } else { c })
        .take(500)
        .collect();
    CString::new(clean).unwrap_or_else(|_| CString::new("media error").expect("static"))
}

pub fn set_last_error(message: &str) {
    // SAFETY: XENUS desktop calls the media API from its single poll-loop
    // thread; no concurrent access is possible.
    unsafe {
        LAST_ERROR = Some(to_cstring(message));
    }
}

pub fn clear_last_error() {
    // SAFETY: single-threaded ownership as above.
    unsafe {
        LAST_ERROR = None;
    }
}

pub fn last_error_ptr() -> *const c_char {
    static NONE: &[u8] = b"no error\0";
    // SAFETY: single-threaded ownership as above.
    unsafe {
        match LAST_ERROR.as_ref() {
            Some(s) => s.as_ptr(),
            None => NONE.as_ptr() as *const c_char,
        }
    }
}

fn fit_video_dimensions(src_w: i32, src_h: i32, view_w: i32, view_h: i32) -> (i32, i32) {
    let mw = view_w.clamp(160, 960) as f64;
    let mh = view_h.clamp(90, 540) as f64;
    let sw = src_w.max(1) as f64;
    let sh = src_h.max(1) as f64;
    let scale = (mw / sw).min(mh / sh);
    let mut w = (sw * scale).round().max(2.0) as i32;
    let mut h = (sh * scale).round().max(2.0) as i32;
    w = (w / 2 * 2).clamp(2, 960);
    h = (h / 2 * 2).clamp(2, 540);
    (w, h)
}

fn set_nonblocking(fd: c_int) -> Result<(), String> {
    // SAFETY: fd is owned by a live child pipe for the duration of these
    // libc fcntl calls.
    unsafe {
        let flags = fcntl(fd, F_GETFL);
        if flags < 0 {
            return Err("cannot read child pipe flags".to_string());
        }
        if fcntl(fd, F_SETFL, flags | O_NONBLOCK) < 0 {
            return Err("cannot set child pipe non-blocking".to_string());
        }
    }
    Ok(())
}

fn spawn_ffmpeg(
    path: &str,
    kind: i32,
    out_w: i32,
    out_h: i32,
    seek: f64,
    has_audio: bool,
    hw_accel: bool,
) -> Result<(Child, Option<ChildStdout>, ChildStderr), String> {
    let mut cmd = Command::new(ffmpeg_path());
    cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-re"]);
    if kind == MEDIA_KIND_VIDEO && hw_accel {
        cmd.args(["-hwaccel", "auto"]);
    }
    if seek > 0.01 {
        cmd.arg("-ss").arg(format!("{seek:.3}"));
    }
    cmd.arg("-i").arg(path);
    if kind == MEDIA_KIND_VIDEO {
        if out_w <= 0 || out_h <= 0 {
            return Err("invalid video output size".to_string());
        }
        let scale = format!("scale={out_w}:{out_h}:flags=bilinear");
        cmd.args([
            "-map",
            "0:v:0",
            "-vf",
            &scale,
            "-pix_fmt",
            "bgra",
            "-f",
            "rawvideo",
            "-an",
            "pipe:1",
        ]);
        if has_audio {
            cmd.args(["-map", "0:a:0?", "-vn", "-f", "pulse", "default"]);
        }
    } else {
        cmd.args(["-vn", "-f", "pulse", "default"]);
    }
    cmd.env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(if kind == MEDIA_KIND_VIDEO {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| {
        format!("cannot start FFmpeg (required media backend): {e}")
    })?;
    let stderr = match child.stderr.take() {
        Some(s) => s,
        None => {
            let _ = child.kill();
            let _ = child.wait();
            return Err("FFmpeg did not provide an error pipe".to_string());
        }
    };
    if let Err(e) = set_nonblocking(stderr.as_raw_fd()) {
        let _ = child.kill();
        let _ = child.wait();
        return Err(e);
    }
    if kind == MEDIA_KIND_VIDEO {
        let stdout = match child.stdout.take() {
            Some(s) => s,
            None => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("FFmpeg did not provide a video pipe".to_string());
            }
        };
        if let Err(e) = set_nonblocking(stdout.as_raw_fd()) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
        Ok((child, Some(stdout), stderr))
    } else {
        Ok((child, None, stderr))
    }
}

fn kill_child(child: &mut Child) {
    let pid = child.id() as i32;
    let _ = child.kill();
    let _ = child.wait();
    /* Under SIGCHLD=SIG_IGN the kernel may reap the child before wait()
     * observes it; wait briefly for the pid to disappear so close/stop never
     * overlaps a dying backend. Bounded: never blocks the poll loop for long. */
    for _ in 0..100 {
        // SAFETY: kill(pid, 0) only probes for existence.
        if unsafe { kill(pid, 0) } != 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub fn stop() {
    // SAFETY: single-threaded ownership of the engine state.
    unsafe {
        if let Some(mut p) = PLAYER.take() {
            if p.state == PLAY_PAUSED {
                let _ = kill(p.child.id() as i32, SIGCONT);
            }
            kill_child(&mut p.child);
        }
    }
}

fn compute_position(p: &Player) -> f64 {
    let mut pos = p.accumulated;
    if p.state == PLAY_PLAYING {
        if let Some(started) = p.run_started {
            pos += started.elapsed().as_secs_f64();
        }
    }
    if p.duration > 0.0 {
        pos = pos.min(p.duration);
    }
    if pos < 0.0 {
        0.0
    } else {
        pos
    }
}

fn read_video(p: &mut Player) {
    if p.kind != MEDIA_KIND_VIDEO || p.frame_size == 0 {
        return;
    }
    if p.stdout.is_none() {
        return;
    }
    let mut buf = [0u8; 65536];
    let mut reads = 0;
    loop {
        if reads >= 32 {
            break;
        }
        let result = match p.stdout.as_mut() {
            Some(stdout) => stdout.read(&mut buf),
            None => break,
        };
        match result {
            Ok(0) => {
                p.video_eof = true;
                break;
            }
            Ok(n) => {
                p.pending.extend_from_slice(&buf[..n]);
                reads += 1;
                // Keep memory bounded if the consumer was stalled; dropping
                // the oldest bytes would corrupt frame alignment, so leave
                // backpressure to FFmpeg once a couple of frames are queued.
                if p.pending.len() > p.frame_size * 8 {
                    break;
                }
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => break,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    while p.pending.len() >= p.frame_size {
        let n = p.frame_size;
        p.frame.clear();
        p.frame.extend_from_slice(&p.pending[..n]);
        p.pending.drain(..n);
        p.serial = p.serial.wrapping_add(1);
        p.spawn_frame_seen = true;
    }
}

fn read_stderr(p: &mut Player) {
    let mut buf = [0u8; 4096];
    let mut reads = 0;

    while reads < 8 && !p.stderr_eof {
        let result = match p.stderr.as_mut() {
            Some(stderr) => stderr.read(&mut buf),
            None => break,
        };
        match result {
            Ok(0) => {
                p.stderr_eof = true;
                break;
            }
            Ok(n) => {
                let room = 2048usize.saturating_sub(p.stderr_buf.len());
                if room > 0 {
                    let take = n.min(room);
                    p.stderr_buf.extend_from_slice(&buf[..take]);
                }
                reads += 1;
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => break,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(_) => {
                p.stderr_eof = true;
                break;
            }
        }
    }
}

fn finish_if_exited(p: &mut Player) {
    if p.state != PLAY_PLAYING && p.state != PLAY_PAUSED {
        return;
    }
    let exited = if p.kind == MEDIA_KIND_VIDEO {
        p.video_eof && p.stderr_eof
    } else {
        p.stderr_eof
    };
    if !exited {
        return;
    }
    drain_after_exit(p);
    let raw = String::from_utf8_lossy(&p.stderr_buf);
    let message: String = raw
        .chars()
        .map(|c| if c == '\n' || c == '\r' || c == '\t' { ' ' } else { c })
        .collect();
    let message = message.trim();
    p.run_started = None;
    if !message.is_empty() {
        p.state = PLAY_ERROR;
        set_last_error(&format!(
            "FFmpeg playback failed: {message}; check the file and PulseAudio bridge"
        ));
    } else {
        if p.duration > 0.0 {
            p.accumulated = p.duration;
        } else {
            p.accumulated = compute_position(p);
        }
        p.state = PLAY_ENDED;
    }
}

fn drain_after_exit(p: &mut Player) {
    if p.kind != MEDIA_KIND_VIDEO || p.stdout.is_none() {
        return;
    }
    let mut buf = [0u8; 65536];
    loop {
        let result = match p.stdout.as_mut() {
            Some(stdout) => stdout.read(&mut buf),
            None => break,
        };
        match result {
            Ok(0) => break,
            Ok(n) => p.pending.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    while p.pending.len() >= p.frame_size && p.frame_size > 0 {
        let n = p.frame_size;
        p.frame.clear();
        p.frame.extend_from_slice(&p.pending[..n]);
        p.pending.drain(..n);
        p.serial = p.serial.wrapping_add(1);
        p.spawn_frame_seen = true;
    }
}

fn audio_startup_failed(p: &Player, now: Instant) -> bool {
    if p.kind != MEDIA_KIND_VIDEO || !p.has_audio || p.audio_muted {
        return false;
    }
    /* A non-empty stderr is only fatal once the backend has actually exited:
     * a transient warning/log line must not mute working audio. */
    (p.stderr_eof && !p.stderr_buf.is_empty())
        || (!p.spawn_frame_seen && now.duration_since(p.spawned_at) >= AUDIO_START_TIMEOUT)
}

fn install_spawn(
    p: &mut Player,
    child: Child,
    stdout: Option<ChildStdout>,
    stderr: ChildStderr,
    target: f64,
    was_paused: bool,
    now: Instant,
) {
    p.child = child;
    p.stdout = stdout;
    p.stderr = Some(stderr);
    p.pending.clear();
    p.frame.clear();
    p.serial = p.serial.wrapping_add(1);
    p.video_eof = false;
    p.stderr_eof = false;
    p.stderr_buf.clear();
    p.accumulated = target;
    p.spawned_at = now;
    p.spawn_frame_seen = false;
    if was_paused {
        // SAFETY: p.child is a live child process owned by this player.
        let _ = unsafe { kill(p.child.id() as i32, SIGSTOP) };
        p.run_started = None;
        p.state = PLAY_PAUSED;
    } else {
        p.run_started = Some(now);
        p.state = PLAY_PLAYING;
    }
}

/* Video is the primary surface: when the PulseAudio output fails or never
 * completes its handshake, keep playing visual frames muted and expose the
 * degraded state to callers instead of turning the whole player into an
 * error with no picture. Audio-only playback still reports the backend error. */
fn fallback_to_muted_video(p: &mut Player) -> bool {
    let was_paused = p.state == PLAY_PAUSED;
    if was_paused {
        // SAFETY: p.child is the live stopped backend process.
        let _ = unsafe { kill(p.child.id() as i32, SIGCONT) };
    }
    /* If no frame reached the screen yet, restart from the beginning instead
     * of skipping the startup interval the viewer never showed. */
    let mut target = if p.spawn_frame_seen {
        compute_position(p)
    } else {
        0.0
    };
    if target < 0.1 {
        target = 0.0;
    }
    kill_child(&mut p.child);
    match spawn_ffmpeg(
        &p.path,
        p.kind,
        p.out_w,
        p.out_h,
        target,
        false,
        p.hw_accel,
    ) {
        Ok((child, stdout, stderr)) => {
            p.audio_muted = true;
            install_spawn(p, child, stdout, stderr, target, was_paused, Instant::now());
            clear_last_error();
            true
        }
        Err(e) => {
            p.state = PLAY_ERROR;
            p.run_started = None;
            set_last_error(&format!("FFmpeg video fallback failed: {e}"));
            false
        }
    }
}

pub fn start(path: &str, kind: i32, view_w: i32, view_h: i32) -> Result<(), String> {
    stop();
    let info = probe_path(path);
    if !info.error.is_empty() {
        return Err(info.error);
    }
    if kind == MEDIA_KIND_VIDEO && (!info.has_video || info.width <= 0 || info.height <= 0) {
        return Err("video file has no visual stream".to_string());
    }
    if kind == MEDIA_KIND_AUDIO && !info.has_audio {
        return Err("audio file has no audio stream".to_string());
    }
    let hw = kind == MEDIA_KIND_VIDEO && hwaccel_available();
    let (out_w, out_h) = if kind == MEDIA_KIND_VIDEO {
        fit_video_dimensions(info.width, info.height, view_w, view_h)
    } else {
        (0, 0)
    };
    let now = Instant::now();
    let (child, stdout, stderr) = spawn_ffmpeg(
        path,
        kind,
        out_w,
        out_h,
        0.0,
        info.has_audio,
        hw,
    )?;
    let frame_size = if kind == MEDIA_KIND_VIDEO {
        (out_w as usize)
            .checked_mul(out_h as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or_else(|| "video frame size overflow".to_string())?
    } else {
        0
    };
    let player = Player {
        path: path.to_string(),
        kind,
        duration: info.duration.max(0.0),
        has_audio: info.has_audio,
        audio_muted: false,
        hw_accel: hw,
        out_w,
        out_h,
        frame_size,
        child,
        stdout,
        stderr: Some(stderr),
        pending: Vec::new(),
        frame: Vec::new(),
        serial: 0,
        state: PLAY_PLAYING,
        accumulated: 0.0,
        run_started: Some(now),
        video_eof: false,
        stderr_eof: false,
        stderr_buf: Vec::new(),
        spawned_at: now,
        spawn_frame_seen: false,
    };
    // SAFETY: single-threaded ownership of the engine state.
    unsafe {
        PLAYER = Some(player);
    }
    Ok(())
}

pub fn toggle_pause() -> i32 {
    // SAFETY: single-threaded ownership of the engine state.
    unsafe {
        let p = match PLAYER.as_mut() {
            Some(p) => p,
            None => return -1,
        };
        if p.state == PLAY_PLAYING {
            p.accumulated = compute_position(p);
            let _ = kill(p.child.id() as i32, SIGSTOP);
            p.run_started = None;
            p.state = PLAY_PAUSED;
            PLAY_PAUSED
        } else if p.state == PLAY_PAUSED {
            let _ = kill(p.child.id() as i32, SIGCONT);
            p.run_started = Some(Instant::now());
            p.state = PLAY_PLAYING;
            PLAY_PLAYING
        } else {
            p.state
        }
    }
}

pub fn seek(seconds: f64) -> i32 {
    if !seconds.is_finite() {
        set_last_error("seek position is not finite");
        return -1;
    }
    // SAFETY: single-threaded ownership of the engine state.
    unsafe {
        let p = match PLAYER.as_mut() {
            Some(p) => p,
            None => return -1,
        };
        let target = if p.duration > 0.0 {
            seconds.max(0.0).min(p.duration)
        } else {
            seconds.max(0.0)
        };
        let was_paused = p.state == PLAY_PAUSED;
        if p.state == PLAY_PAUSED {
            let _ = kill(p.child.id() as i32, SIGCONT);
        }
        kill_child(&mut p.child);
        match spawn_ffmpeg(
            &p.path,
            p.kind,
            p.out_w,
            p.out_h,
            target,
            p.has_audio && !p.audio_muted,
            p.hw_accel,
        ) {
            Ok((child, stdout, stderr)) => {
                install_spawn(p, child, stdout, stderr, target, was_paused,
                              Instant::now());
                clear_last_error();
                0
            }
            Err(e) => {
                set_last_error(&e);
                PLAYER = None;
                -1
            }
        }
    }
}

pub fn state() -> i32 {
    // SAFETY: single-threaded ownership of the engine state.
    unsafe {
        PLAYER
            .as_ref()
            .map(|p| p.state)
            .unwrap_or(PLAY_STOPPED)
    }
}

pub fn position() -> f64 {
    // SAFETY: single-threaded ownership of the engine state.
    unsafe {
        PLAYER
            .as_ref()
            .map(compute_position)
            .unwrap_or(0.0)
    }
}

pub fn duration() -> f64 {
    // SAFETY: single-threaded ownership of the engine state.
    unsafe {
        PLAYER
            .as_ref()
            .map(|p| p.duration)
            .unwrap_or(0.0)
    }
}

pub fn audio_muted() -> i32 {
    // SAFETY: single-threaded ownership of the engine state.
    unsafe {
        PLAYER
            .as_ref()
            .map(|p| i32::from(p.audio_muted))
            .unwrap_or(0)
    }
}

pub fn poll_fd() -> i32 {
    // SAFETY: single-threaded ownership of the engine state.
    unsafe {
        match PLAYER.as_ref() {
            Some(p) if p.state == PLAY_PLAYING => match p.kind {
                MEDIA_KIND_VIDEO => p
                    .stdout
                    .as_ref()
                    .map(|s| s.as_raw_fd())
                    .unwrap_or(-1),
                MEDIA_KIND_AUDIO => p
                    .stderr
                    .as_ref()
                    .map(|s| s.as_raw_fd())
                    .unwrap_or(-1),
                _ => -1,
            },
            _ => -1,
        }
    }
}

pub fn timeout_ms() -> i32 {
    // SAFETY: single-threaded ownership of the engine state.
    unsafe {
        match PLAYER.as_ref() {
            Some(p) if p.state == PLAY_PLAYING => {
                if p.kind == MEDIA_KIND_VIDEO {
                    40
                } else {
                    100
                }
            }
            // Paused, ended, stopped or errored: no periodic wakeups.
            _ => -1,
        }
    }
}

pub fn tick() {
    // SAFETY: single-threaded ownership of the engine state.
    unsafe {
        let p = match PLAYER.as_mut() {
            Some(p) => p,
            None => return,
        };
        if p.state == PLAY_PLAYING {
            if p.kind == MEDIA_KIND_VIDEO {
                read_video(p);
            }
            read_stderr(p);
            if audio_startup_failed(p, Instant::now()) {
                let _ = fallback_to_muted_video(p);
                return;
            }
            finish_if_exited(p);
        }
    }
}

pub fn frame_ptr(out_w: *mut i32, out_h: *mut i32, out_serial: *mut u64) -> *const u8 {
    // SAFETY: single-threaded ownership of the engine state; the returned
    // pointer stays valid until the next tick/seek/stop call.
    unsafe {
        let p = match PLAYER.as_ref() {
            Some(p) => p,
            None => return std::ptr::null(),
        };
        if p.kind != MEDIA_KIND_VIDEO || p.frame.len() != p.frame_size || p.frame_size == 0 {
            return std::ptr::null();
        }
        if !out_w.is_null() {
            *out_w = p.out_w;
        }
        if !out_h.is_null() {
            *out_h = p.out_h;
        }
        if !out_serial.is_null() {
            *out_serial = p.serial;
        }
        p.frame.as_ptr()
    }
}
