//! Bounded POSIX helpers shared by the UCore modules.
//!
//! Everything here is deliberately fixed-buffer: the 1 Hz sampler must not
//! allocate on the tick path, matching the original C implementation.

use core::ffi::{c_char, c_int, c_long, c_short, c_void};
use std::ffi::CString;
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::ptr;

use crate::types::PATH;

pub const CLOCK_MONOTONIC: c_int = 1;
pub const SIGTERM: c_int = 15;
pub const SIGKILL: c_int = 9;
pub const SIGSTOP: c_int = 19;
pub const SIGCONT: c_int = 18;
pub const F_OK: c_int = 0;
pub const X_OK: c_int = 1;
pub const W_OK: c_int = 2;
pub const O_RDONLY: c_int = 0;
pub const O_RDWR: c_int = 2;
pub const O_NONBLOCK: c_int = 0o4000;
pub const F_SETFL: c_int = 4;
pub const POLLIN: c_short = 0x001;
pub const STDOUT_FILENO: c_int = 1;
pub const STDERR_FILENO: c_int = 2;
pub const STDIN_FILENO: c_int = 0;
pub const EINTR: i32 = 4;
pub const EAGAIN: i32 = 11;
pub const ESRCH: i32 = 3;
pub const EPERM: i32 = 1;
pub const SC_NPROCESSORS_ONLN: c_int = 84;
pub const SC_PAGESIZE: c_int = 30;

#[repr(C)]
pub struct Timespec {
    pub tv_sec: c_long,
    pub tv_nsec: c_long,
}

#[repr(C)]
pub struct PollFd {
    pub fd: c_int,
    pub events: c_short,
    pub revents: c_short,
}

#[repr(C)]
pub struct UTsmame {
    pub sysname: [c_char; 65],
    pub nodename: [c_char; 65],
    pub release: [c_char; 65],
    pub version: [c_char; 65],
    pub machine: [c_char; 65],
    pub domainname: [c_char; 65],
}

#[repr(C)]
pub struct Dirent {
    pub d_ino: u64,
    pub d_off: i64,
    pub d_reclen: u16,
    pub d_type: u8,
    pub d_name: [c_char; 256],
}

extern "C" {
    fn clock_gettime(clk: c_int, tp: *mut Timespec) -> c_int;
    fn getpid() -> c_int;
    fn getppid() -> c_int;
    fn sysconf(name: c_int) -> c_long;
    fn uname(buf: *mut UTsmame) -> c_int;
    fn access(path: *const c_char, mode: c_int) -> c_int;
    fn getenv(name: *const c_char) -> *const c_char;
    fn kill(pid: c_int, sig: c_int) -> c_int;
    fn opendir(path: *const c_char) -> *mut c_void;
    fn readdir(dir: *mut c_void) -> *mut Dirent;
    fn closedir(dir: *mut c_void) -> c_int;
    fn pipe(fds: *mut c_int) -> c_int;
    fn fork() -> c_int;
    fn close(fd: c_int) -> c_int;
    fn dup2(old: c_int, new: c_int) -> c_int;
    fn open(path: *const c_char, flags: c_int, ...) -> c_int;
    fn fcntl(fd: c_int, cmd: c_int, ...) -> c_int;
    fn poll(fds: *mut PollFd, nfds: u64, timeout: c_int) -> c_int;
    fn read(fd: c_int, buf: *mut c_void, count: usize) -> isize;
    fn setpgid(pid: c_int, pgid: c_int) -> c_int;
    fn setsid() -> c_int;
    fn execv(path: *const c_char, argv: *const *const c_char) -> c_int;
    fn _exit(status: c_int) -> !;
}

pub fn now_ms() -> u64 {
    let mut ts = Timespec { tv_sec: 0, tv_nsec: 0 };
    let rc = unsafe { clock_gettime(CLOCK_MONOTONIC, &mut ts) };
    if rc != 0 {
        return 0;
    }
    (ts.tv_sec as u64) * 1000 + (ts.tv_nsec as u64) / 1_000_000
}

pub fn pid() -> i32 {
    unsafe { getpid() }
}

pub fn ppid() -> i32 {
    unsafe { getppid() }
}

pub fn cpu_count() -> i32 {
    let n = unsafe { sysconf(SC_NPROCESSORS_ONLN) };
    if n < 1 { 1 } else { n as i32 }
}

pub fn page_kb() -> u64 {
    let n = unsafe { sysconf(SC_PAGESIZE) };
    if n > 0 { (n as u64) / 1024 } else { 4 }
}

pub fn uname_release() -> Option<[u8; 65]> {
    let mut u: UTsmame = unsafe { core::mem::zeroed() };
    if unsafe { uname(&mut u) } != 0 {
        return None;
    }
    Some(unsafe { core::mem::transmute::<[c_char; 65], [u8; 65]>(u.release) })
}

pub fn uname_fields() -> Option<(Vec<u8>, Vec<u8>, Vec<u8>)> {
    let mut u: UTsmame = unsafe { core::mem::zeroed() };
    if unsafe { uname(&mut u) } != 0 {
        return None;
    }
    Some((
        c_array_to_vec(&u.release),
        c_array_to_vec(&u.machine),
        c_array_to_vec(&u.nodename),
    ))
}

fn c_array_to_vec(buf: &[c_char]) -> Vec<u8> {
    let bytes: &[u8] =
        unsafe { core::slice::from_raw_parts(buf.as_ptr() as *const u8, buf.len()) };
    let n = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    bytes[..n].to_vec()
}

/// Convert a C string pointer to bytes (without the terminator).
///
/// # Safety
/// `ptr` must be null or point to a valid NUL-terminated string.
pub unsafe fn cstr<'a>(ptr: *const c_char) -> Option<&'a [u8]> {
    if ptr.is_null() {
        return None;
    }
    let mut n = 0usize;
    while *ptr.add(n) != 0 {
        n += 1;
    }
    Some(core::slice::from_raw_parts(ptr as *const u8, n))
}

/// Bounded path/command builder.  Always NUL terminated.
pub struct Buf<const N: usize> {
    pub data: [u8; N],
    pub len: usize,
}

impl<const N: usize> Buf<N> {
    pub const fn new() -> Self {
        Self { data: [0; N], len: 0 }
    }

    pub fn clear(&mut self) {
        self.len = 0;
        self.data[0] = 0;
    }

    pub fn push(&mut self, b: u8) {
        if self.len + 1 < N {
            self.data[self.len] = b;
            self.len += 1;
            self.data[self.len] = 0;
        }
    }

    pub fn push_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.push(b);
        }
    }

    pub fn push_str(&mut self, s: &str) {
        self.push_bytes(s.as_bytes());
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.data[..self.len]
    }

    pub fn as_path(&self) -> &Path {
        Path::new(std::ffi::OsStr::from_bytes(self.as_slice()))
    }

    pub fn c_ptr(&self) -> *const c_char {
        self.data.as_ptr() as *const c_char
    }
}

pub fn getenv_bytes(name: &[u8]) -> Option<&'static [u8]> {
    let key = CString::new(name).ok()?;
    let p = unsafe { getenv(key.as_ptr()) };
    unsafe { cstr(p) }
}

pub fn env_contains(name: &[u8], needle: &[u8]) -> bool {
    match getenv_bytes(name) {
        Some(v) => contains(v, needle),
        None => false,
    }
}

pub fn env_nonempty(name: &[u8]) -> bool {
    matches!(getenv_bytes(name), Some(v) if !v.is_empty())
}

pub fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() {
        return true;
    }
    if needle.len() > haystack.len() {
        return false;
    }
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

pub fn starts_with(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.len() >= needle.len() && &haystack[..needle.len()] == needle
}

pub fn read_file_into(path: &Path, buf: &mut [u8]) -> Option<usize> {
    let mut f = File::open(path).ok()?;
    let mut n = 0usize;
    while n < buf.len() {
        match f.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return None,
        }
    }
    Some(n)
}

/// Stream a file line by line without allocating.  Lines longer than `line`
/// are truncated, matching the fixed `fgets` buffers used by the C runtime.
/// The callback returns `false` to stop early.
pub fn for_each_line(path: &Path, mut f: impl FnMut(&[u8]) -> bool) {
    let mut file = match File::open(path) {
        Ok(f) => f,
        Err(_) => return,
    };
    let mut chunk = [0u8; 1024];
    let mut line = [0u8; 512];
    let mut len = 0usize;
    loop {
        let n = match file.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return,
        };
        for &b in &chunk[..n] {
            if b == b'\n' {
                if !f(&line[..len]) {
                    return;
                }
                len = 0;
            } else if len < line.len() {
                line[len] = b;
                len += 1;
            }
        }
    }
    if len > 0 {
        f(&line[..len]);
    }
}

/// Read one line, strip trailing CR/LF, NUL-terminate.  Mirrors `fgets`.
pub fn read_line(path: &Path, out: &mut [u8]) -> Option<usize> {
    if out.is_empty() {
        return None;
    }
    let mut raw = [0u8; 512];
    let n = read_file_into(path, &mut raw)?;
    if n == 0 {
        return None;
    }
    let mut end = raw[..n].iter().position(|&b| b == b'\n').unwrap_or(n);
    while end > 0 && (raw[end - 1] == b'\r' || raw[end - 1] == b'\n') {
        end -= 1;
    }
    let copy = end.min(out.len() - 1);
    out[..copy].copy_from_slice(&raw[..copy]);
    for b in &mut out[copy..] {
        *b = 0;
    }
    Some(copy)
}

pub fn write_line(path: &Path, value: &[u8]) -> bool {
    match OpenOptions::new().write(true).truncate(true).open(path) {
        Ok(mut f) => f.write_all(value).is_ok() && f.write_all(b"\n").is_ok(),
        Err(_) => false,
    }
}

pub fn exists(path: &Path) -> bool {
    let buf = path_to_buf::<1024>(path);
    match buf {
        Some(b) => unsafe { access(b.c_ptr(), F_OK) == 0 },
        None => false,
    }
}

pub fn is_dir(path: &str) -> bool {
    std::fs::metadata(path).map(|m| m.is_dir()).unwrap_or(false)
}

pub fn access_ok(path: &Path, mode: c_int) -> bool {
    match path_to_buf::<1024>(path) {
        Some(b) => unsafe { access(b.c_ptr(), mode) == 0 },
        None => false,
    }
}

fn path_to_buf<const N: usize>(path: &Path) -> Option<Buf<N>> {
    let bytes = path.as_os_str().as_bytes();
    if bytes.len() + 1 > N {
        return None;
    }
    let mut b = Buf::<N>::new();
    b.push_bytes(bytes);
    Some(b)
}

static PATH_DIRS: [&[u8]; 5] = [
    b"/data/data/com.termux/files/usr/bin",
    b"/system/bin",
    b"/usr/local/bin",
    b"/usr/bin",
    b"/bin",
];

pub fn cmdline_exists(name: &[u8]) -> bool {
    if name.is_empty() {
        return false;
    }
    if name.contains(&b'/') {
        return access_ok(Path::new(std::ffi::OsStr::from_bytes(name)), X_OK);
    }

    if let Some(env) = getenv_bytes(b"PATH") {
        let mut rest = env;
        loop {
            let (part, next) = match rest.iter().position(|&b| b == b':') {
                Some(i) => (&rest[..i], Some(&rest[i + 1..])),
                None => (rest, None),
            };
            if !part.is_empty() && part.len() + name.len() + 2 <= PATH {
                let mut p = Buf::<PATH>::new();
                p.push_bytes(part);
                p.push(b'/');
                p.push_bytes(name);
                if access_ok(p.as_path(), X_OK) {
                    return true;
                }
            }
            match next {
                Some(n) => rest = n,
                None => break,
            }
        }
    }

    for dir in PATH_DIRS {
        let mut p = Buf::<PATH>::new();
        p.push_bytes(dir);
        p.push(b'/');
        p.push_bytes(name);
        if access_ok(p.as_path(), X_OK) {
            return true;
        }
    }
    false
}

/// Bounded directory iteration over `/proc`, `/sys` and application dirs.
pub struct DirIter {
    dir: *mut c_void,
}

impl DirIter {
    pub fn open(path: &str) -> Option<Self> {
        Self::open_bytes(path.as_bytes())
    }

    pub fn open_bytes(path: &[u8]) -> Option<Self> {
        let mut b = Buf::<1024>::new();
        b.push_bytes(path);
        let dir = unsafe { opendir(b.c_ptr()) };
        if dir.is_null() { None } else { Some(Self { dir }) }
    }

    pub fn next_name(&mut self, out: &mut [u8]) -> bool {
        if out.is_empty() {
            return false;
        }
        loop {
            let ent = unsafe { readdir(self.dir) };
            if ent.is_null() {
                return false;
            }
            let raw = unsafe { &(*ent).d_name };
            let bytes = unsafe {
                core::slice::from_raw_parts(raw.as_ptr() as *const u8, raw.len())
            };
            let n = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
            let copy = n.min(out.len() - 1);
            out[..copy].copy_from_slice(&bytes[..copy]);
            for b in &mut out[copy..] {
                *b = 0;
            }
            return true;
        }
    }
}

impl Drop for DirIter {
    fn drop(&mut self) {
        unsafe {
            closedir(self.dir);
        }
    }
}

fn shell_quote_into<'a>(dst: &mut [u8], src: &'a [u8]) -> &'a [u8] {
    let mut used = 0usize;
    if dst.is_empty() {
        return src;
    }
    if used + 1 < dst.len() {
        dst[used] = b'\'';
        used += 1;
    }
    let mut i = 0usize;
    while i < src.len() && used + 5 < dst.len() {
        if src[i] == b'\'' {
            dst[used..used + 4].copy_from_slice(b"'\\''");
            used += 4;
        } else {
            dst[used] = src[i];
            used += 1;
        }
        i += 1;
    }
    if used + 1 < dst.len() {
        dst[used] = b'\'';
        used += 1;
    }
    if used < dst.len() {
        dst[used] = 0;
    }
    src
}

/// Run a command through `/bin/sh -c` and capture stdout+stderr.
///
/// XENUS installs `SIGCHLD = SIG_IGN`, so the child appends its exit status as
/// a marker and this function never calls `waitpid()`.
pub fn run_capture(argv: &[&[u8]], out: &mut [u8], timeout_ms: i32) -> i32 {
    if argv.is_empty() || out.is_empty() {
        return -1;
    }
    out[0] = 0;

    let mut command = Buf::<1024>::new();
    for (i, arg) in argv.iter().enumerate() {
        if i > 0 {
            command.push(b' ');
        }
        let mut quoted = [0u8; 256];
        shell_quote_into(&mut quoted, arg);
        let n = quoted.iter().position(|&b| b == 0).unwrap_or(quoted.len());
        command.push_bytes(&quoted[..n]);
    }
    command.push_bytes(b"\nprintf '\\n__XENUS_RC=%d\\n' $?");

    let cmd = match CString::new(command.as_slice()) {
        Ok(c) => c,
        Err(_) => return -1,
    };

    let mut fds = [0i32; 2];
    if unsafe { pipe(fds.as_mut_ptr()) } != 0 {
        return -1;
    }
    let child = unsafe { fork() };
    if child < 0 {
        unsafe {
            close(fds[0]);
            close(fds[1]);
        }
        return -1;
    }
    if child == 0 {
        unsafe {
            setpgid(0, 0);
            close(fds[0]);
            dup2(fds[1], STDOUT_FILENO);
            dup2(fds[1], STDERR_FILENO);
            close(fds[1]);
            let null = open(b"/dev/null\0".as_ptr() as *const c_char, O_RDONLY);
            if null >= 0 {
                dup2(null, STDIN_FILENO);
                close(null);
            }
            let args: [*const c_char; 4] = [
                b"/bin/sh\0".as_ptr() as *const c_char,
                b"-c\0".as_ptr() as *const c_char,
                cmd.as_ptr(),
                ptr::null(),
            ];
            execv(b"/bin/sh\0".as_ptr() as *const c_char, args.as_ptr());
            _exit(127);
        }
    }

    unsafe {
        close(fds[1]);
        fcntl(fds[0], F_SETFL, O_NONBLOCK);
    }

    let deadline = now_ms().saturating_add(timeout_ms.max(0) as u64);
    let mut used = 0usize;
    let mut status: i32 = -1;
    let rc: i32;

    loop {
        let now = now_ms();
        if now >= deadline {
            unsafe {
                kill(-child, SIGKILL);
                kill(child, SIGKILL);
            }
            rc = -2;
            break;
        }
        let wait_ms = (deadline - now).min(50) as i32;
        let mut pfd = PollFd { fd: fds[0], events: POLLIN, revents: 0 };
        unsafe {
            poll(&mut pfd, 1, wait_ms);
        }
        let mut buf = [0u8; 512];
        let n = unsafe { read(fds[0], buf.as_mut_ptr() as *mut c_void, buf.len()) };
        if n > 0 {
            let mut copy = n as usize;
            if used + copy >= out.len() {
                copy = out.len().saturating_sub(used + 1);
            }
            if copy > 0 {
                out[used..used + copy].copy_from_slice(&buf[..copy]);
                used += copy;
            }
        } else if n == 0 {
            rc = 0;
            break;
        } else {
            let err = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
            if err != EAGAIN && err != EINTR {
                rc = -1;
                break;
            }
        }
    }

    unsafe {
        close(fds[0]);
    }
    let end = used.min(out.len().saturating_sub(1));
    out[end] = 0;

    if let Some(mark) = find(&out[..end], b"__XENUS_RC=") {
        let mut start = mark;
        let mut code = -1i32;
        // Skip the complete "__XENUS_RC=" marker before parsing the exit code.
        let marker = b"__XENUS_RC=";
        let val = &out[(mark + marker.len()).min(end)..end];
        let (parsed, _) = parse_i32(val);
        if parsed.is_some() {
            code = parsed.unwrap();
        }
        status = code;
        while start > 0 && (out[start - 1] == b'\n' || out[start - 1] == b'\r') {
            start -= 1;
        }
        out[start] = 0;
    }

    if rc == -2 { -2 } else { status }
}

pub fn run_silent(argv: &[&[u8]], timeout_ms: i32) -> i32 {
    let mut tmp = [0u8; 256];
    run_capture(argv, &mut tmp, timeout_ms)
}

pub fn spawn_detached(cmd: &[u8]) -> bool {
    let c = match CString::new(cmd) {
        Ok(c) => c,
        Err(_) => return false,
    };
    let child = unsafe { fork() };
    if child < 0 {
        return false;
    }
    if child == 0 {
        unsafe {
            setsid();
            let null = open(b"/dev/null\0".as_ptr() as *const c_char, O_RDWR);
            if null >= 0 {
                dup2(null, STDIN_FILENO);
                dup2(null, STDOUT_FILENO);
                dup2(null, STDERR_FILENO);
                if null > STDERR_FILENO {
                    close(null);
                }
            }
            let args: [*const c_char; 4] = [
                b"sh\0".as_ptr() as *const c_char,
                b"-c\0".as_ptr() as *const c_char,
                c.as_ptr(),
                ptr::null(),
            ];
            execv(b"/bin/sh\0".as_ptr() as *const c_char, args.as_ptr());
            _exit(127);
        }
    }
    true
}

pub fn kill_pid(pid: i32, sig: i32) -> Result<(), i32> {
    if unsafe { kill(pid, sig) } == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error().raw_os_error().unwrap_or(0))
    }
}

pub fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    if needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

pub fn parse_i32(bytes: &[u8]) -> (Option<i32>, usize) {
    let mut i = 0usize;
    while i < bytes.len() && (bytes[i] as char).is_whitespace() {
        i += 1;
    }
    let start = i;
    if i < bytes.len() && (bytes[i] == b'-' || bytes[i] == b'+') {
        i += 1;
    }
    let digits = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == digits {
        return (None, start);
    }
    let text = core::str::from_utf8(&bytes[start..i]).unwrap_or("");
    (text.parse::<i32>().ok(), i)
}

pub fn parse_u64(bytes: &[u8]) -> (Option<u64>, usize) {
    let mut i = 0usize;
    while i < bytes.len() && (bytes[i] as char).is_whitespace() {
        i += 1;
    }
    let start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == start {
        return (None, start);
    }
    let text = core::str::from_utf8(&bytes[start..i]).unwrap_or("");
    (text.parse::<u64>().ok(), i)
}

pub fn parse_f64(bytes: &[u8]) -> Option<f64> {
    let mut i = 0usize;
    while i < bytes.len() && (bytes[i] as char).is_whitespace() {
        i += 1;
    }
    let start = i;
    if i < bytes.len() && (bytes[i] == b'-' || bytes[i] == b'+') {
        i += 1;
    }
    let mut seen_dot = false;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_digit() {
            i += 1;
        } else if b == b'.' && !seen_dot {
            seen_dot = true;
            i += 1;
        } else {
            break;
        }
    }
    if i == start {
        return None;
    }
    core::str::from_utf8(&bytes[start..i]).ok()?.parse::<f64>().ok()
}

/// Split `text` on spaces/tabs, invoking `f` for each token.
pub fn for_each_token(bytes: &[u8], mut f: impl FnMut(&[u8])) {
    let mut i = 0usize;
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let start = i;
        while i < bytes.len() && bytes[i] != b' ' && bytes[i] != b'\t' {
            i += 1;
        }
        f(&bytes[start..i]);
    }
}

#[cfg(test)]
mod tests {
    use super::run_capture;

    #[test]
    fn run_capture_returns_zero_on_success() {
        let mut out = [0u8; 256];
        let rc = run_capture(&[b"/bin/true"], &mut out, 2000);
        assert_eq!(rc, 0);
    }

    #[test]
    fn run_capture_returns_nonzero_on_failure() {
        let mut out = [0u8; 256];
        let rc = run_capture(&[b"/bin/false"], &mut out, 2000);
        assert_eq!(rc, 1);
    }

    #[test]
    fn run_capture_captures_output() {
        let mut out = [0u8; 256];
        let rc = run_capture(&[b"/bin/echo", b"XENUS_TEST"], &mut out, 2000);
        assert_eq!(rc, 0);
        assert_eq!(&out[..10], b"XENUS_TEST");
        assert_eq!(out[10], 0);
    }
}
