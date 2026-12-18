//! Small bounded helpers shared by the desktop modules.

use core::ffi::c_char;
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const PATH_MAX: usize = 1024;
pub const TEXT_MAX: usize = 4096;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

pub unsafe fn cstr<'a>(p: *const c_char) -> Option<&'a [u8]> {
    if p.is_null() {
        return None;
    }
    let mut n = 0usize;
    // Hard cap: a malformed pointer without a terminator can never make the
    // scan unbounded.
    while n < 64 * 1024 {
        if *p.add(n) == 0 {
            return Some(core::slice::from_raw_parts(p as *const u8, n));
        }
        n += 1;
    }
    None
}

pub fn cstr_len(buf: &[u8]) -> usize {
    let mut n = 0;
    while n < buf.len() && buf[n] != 0 {
        n += 1;
    }
    n
}

pub fn copy_cstr(dst: &mut [u8], src: &[u8]) {
    if dst.is_empty() {
        return;
    }
    let n = src.len().min(dst.len() - 1);
    dst[..n].copy_from_slice(&src[..n]);
    dst[n] = 0;
}

pub fn bytes_to_string(buf: &[u8]) -> String {
    String::from_utf8_lossy(&buf[..cstr_len(buf)]).into_owned()
}

pub fn put_str(dst: &mut [u8], value: &str) {
    copy_cstr(dst, value.as_bytes());
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn home() -> Option<PathBuf> {
    env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

pub fn xdg_dir(env_name: &str, fallback: &str) -> Option<PathBuf> {
    if let Some(v) = env::var_os(env_name) {
        let p = PathBuf::from(v);
        if p.is_absolute() {
            return Some(p);
        }
    }
    home().map(|h| h.join(fallback))
}

pub fn config_home() -> Option<PathBuf> {
    xdg_dir("XDG_CONFIG_HOME", ".config")
}

pub fn state_home() -> Option<PathBuf> {
    if let Some(v) = env::var_os("XDG_STATE_HOME") {
        let p = PathBuf::from(v);
        if p.is_absolute() {
            return Some(p);
        }
    }
    home().map(|h| h.join(".local/state"))
}

pub fn data_home() -> Option<PathBuf> {
    xdg_dir("XDG_DATA_HOME", ".local/share")
}

pub fn session_state_path() -> Option<PathBuf> {
    state_home()
        .or_else(|| data_home())
        .map(|base| base.join("xenus/session"))
}

pub fn read_bounded(path: &Path, max: usize) -> Option<Vec<u8>> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > max as u64 {
        return None;
    }
    let mut file = File::open(path).ok()?;
    let mut out = Vec::with_capacity(meta.len() as usize);
    file.take(max as u64).read_to_end(&mut out).ok()?;
    Some(out)
}

pub fn read_text(path: &Path, max: usize) -> Option<String> {
    let bytes = read_bounded(path, max)?;
    String::from_utf8(bytes).ok()
}

pub fn read_line(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let mut buf = [0u8; 256];
    let n = file.read(&mut buf).ok()?;
    let end = buf[..n]
        .iter()
        .position(|&b| b == b'\n' || b == b'\r' || b == 0)
        .unwrap_or(n);
    Some(String::from_utf8_lossy(&buf[..end]).trim().to_string())
}

pub fn ensure_parent(path: &Path) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    Ok(())
}

/// Atomic bounded write: temp file in the destination directory, fsync and
/// rename.  The old file is never truncated in place.
pub fn write_atomic(path: &Path, data: &[u8], mode: u32) -> std::io::Result<()> {
    ensure_parent(path)?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("xenus-state");
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(
        ".{name}.tmp-{}-{seq}",
        std::process::id()
    ));
    let _ = fs::remove_file(&tmp);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)?;
    let result = (|| -> std::io::Result<()> {
        file.write_all(data)?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(e) = result {
        drop(file);
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    drop(file);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&tmp, fs::Permissions::from_mode(mode))?;
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

pub fn safe_text(value: &str, max: usize) -> bool {
    !value.is_empty()
        && value.len() <= max
        && !value
            .bytes()
            .any(|b| b == 0 || b == b'\n' || b == b'\r')
}

pub fn quote_arg(arg: &str) -> Option<String> {
    if arg.bytes().any(|b| b == 0 || b == b'\n' || b == b'\r') {
        return None;
    }
    let mut out = String::new();
    let mut chars = arg.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => {
                if let Some(next) = chars.next() {
                    out.push(next);
                }
            }
            '\'' => {
                // Single-quoted segment: copy until the closing quote.
                let mut closed = false;
                for c in chars.by_ref() {
                    if c == '\'' {
                        closed = true;
                        break;
                    }
                    out.push(c);
                }
                if !closed {
                    return None;
                }
            }
            '"' => {
                let mut closed = false;
                while let Some(c) = chars.next() {
                    if c == '"' {
                        closed = true;
                        break;
                    }
                    if c == '\\' {
                        if let Some(escaped) = chars.next() {
                            out.push(escaped);
                        }
                        continue;
                    }
                    out.push(c);
                }
                if !closed {
                    return None;
                }
            }
            _ => out.push(ch),
        }
    }
    Some(out)
}

/// Parse an XDG `Exec=` line into argv.  Field codes are removed, as required
/// by the Desktop Entry specification.  The result is never passed to a shell.
pub fn parse_exec(exec: &str) -> Option<Vec<String>> {
    let mut argv = Vec::new();
    let mut current = String::new();
    let mut has_token = false;
    let mut chars = exec.chars().peekable();

    while let Some(ch) = chars.next() {
        match ch {
            ' ' | '\t' => {
                if has_token {
                    argv.push(current.clone());
                    current.clear();
                    has_token = false;
                }
            }
            '\\' => {
                if let Some(next) = chars.next() {
                    current.push(next);
                    has_token = true;
                }
            }
            '\'' => {
                let mut closed = false;
                for c in chars.by_ref() {
                    if c == '\'' {
                        closed = true;
                        break;
                    }
                    current.push(c);
                }
                if !closed {
                    return None;
                }
                has_token = true;
            }
            '"' => {
                let mut closed = false;
                while let Some(c) = chars.next() {
                    if c == '"' {
                        closed = true;
                        break;
                    }
                    if c == '\\' {
                        if let Some(escaped) = chars.next() {
                            current.push(escaped);
                        }
                        continue;
                    }
                    current.push(c);
                }
                if !closed {
                    return None;
                }
                has_token = true;
            }
            '%' => {
                let next = chars.next()?;
                if next == '%' {
                    current.push('%');
                    has_token = true;
                }
                // %f %F %u %U %i %c %k are removed.
            }
            '\n' | '\r' | '\0' => return None,
            _ => {
                current.push(ch);
                has_token = true;
            }
        }
    }
    if has_token {
        argv.push(current);
    }
    if argv.is_empty() || argv.len() > 64 {
        None
    } else {
        Some(argv)
    }
}

pub fn which(program: &str) -> Option<PathBuf> {
    let p = Path::new(program);
    if p.is_absolute() {
        return if p.is_file() { Some(p.to_path_buf()) } else { None };
    }
    let path = env::var_os("PATH")?;
    for dir in env::split_paths(&path) {
        let candidate = dir.join(program);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub fn spawn_argv(argv: &[String]) -> std::io::Result<u32> {
    use std::process::{Command, Stdio};
    if argv.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "empty command",
        ));
    }
    let mut cmd = Command::new(&argv[0]);
    if argv.len() > 1 {
        cmd.args(&argv[1..]);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let child = cmd.spawn()?;
    Ok(child.id())
}
