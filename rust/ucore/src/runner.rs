//! XENUS Universal Application Runner.
//!
//! Direct process execution for GUI and CLI applications.  The runner never
//! invokes `system()` and never wraps a command in `/bin/sh -c` unless the
//! caller explicitly sets `RUN_SHELL`.
//!
//! Properties required by the XENUS architecture:
//!   * fixed-size stack buffers on the launch path (no allocation);
//!   * one `fork()` + `execv()` per launch, no helper thread or daemon;
//!   * PATH / absolute / relative resolution performed here, not by a shell;
//!   * a bounded launched-child registry owned by the process manager;
//!   * UCore log + event records for every launch.

use core::ffi::{c_char, c_int, c_void};

use crate::events;
use crate::log;
use crate::process;
use crate::types::{cstr_len, EV_PROCESS, NAME};
use crate::util::*;

pub const RUN_DETACH: i32 = 1 << 0;
pub const RUN_SHELL: i32 = 1 << 1;

pub const ERR_ARG: i32 = -1;
pub const ERR_EMPTY: i32 = -2;
pub const ERR_NOT_FOUND: i32 = -3;
pub const ERR_EXEC: i32 = -4;
pub const ERR_FORK: i32 = -5;
pub const ERR_WAIT: i32 = -6;
pub const ERR_INTERNAL: i32 = -7;

const MAX_ARGS: usize = 64;
const LINE_MAX: usize = 4096;
const PATH_MAX: usize = 1024;
const F_SETFD: c_int = 2;
const FD_CLOEXEC: c_int = 1;
const EINTR: i32 = 4;

extern "C" {
    fn execv(path: *const c_char, argv: *const *const c_char) -> c_int;
    fn waitpid(pid: c_int, status: *mut c_int, options: c_int) -> c_int;
    fn access(path: *const c_char, mode: c_int) -> c_int;
    fn pipe(fds: *mut c_int) -> c_int;
    fn fcntl(fd: c_int, cmd: c_int, ...) -> c_int;
    fn read(fd: c_int, buf: *mut c_void, count: usize) -> isize;
    fn write(fd: c_int, buf: *const c_void, count: usize) -> isize;
    fn close(fd: c_int) -> c_int;
    fn setsid() -> c_int;
    fn fork() -> c_int;
    fn open(path: *const c_char, flags: c_int, ...) -> c_int;
    fn dup2(old: c_int, new: c_int) -> c_int;
    fn _exit(status: c_int) -> !;
}

const O_RDWR: c_int = 2;
const STDIN_FILENO: c_int = 0;
const STDOUT_FILENO: c_int = 1;
const STDERR_FILENO: c_int = 2;

static FALLBACK_DIRS: [&[u8]; 5] = [
    b"/data/data/com.termux/files/usr/bin",
    b"/system/bin",
    b"/usr/local/bin",
    b"/usr/bin",
    b"/bin",
];

/* ------------------------------------------------------------------ errors */

static mut LAST_ERROR: [u8; 160] = [0; 160];

fn set_error(text: &[u8]) {
    unsafe {
        let dst = &mut LAST_ERROR;
        let n = text.len().min(dst.len() - 1);
        dst[..n].copy_from_slice(&text[..n]);
        dst[n] = 0;
    }
}

fn set_error_code(code: i32) {
    let text: &[u8] = match code {
        ERR_ARG => b"invalid runner arguments",
        ERR_EMPTY => b"empty command",
        ERR_NOT_FOUND => b"executable not found",
        ERR_EXEC => b"exec failed",
        ERR_FORK => b"fork failed",
        ERR_WAIT => b"waitpid failed",
        _ => b"internal runner error",
    };
    set_error(text);
}

#[no_mangle]
pub unsafe extern "C" fn xenus_runner_last_error() -> *const c_char {
    core::ptr::addr_of!(LAST_ERROR) as *const c_char
}

/* --------------------------------------------------------------- resolution */

fn path_usable(path: &[u8]) -> bool {
    if path.is_empty() {
        return false;
    }
    let mut b = Buf::<PATH_MAX>::new();
    b.push_bytes(path);
    unsafe { access(b.c_ptr(), X_OK) == 0 }
}

fn join_dir(dir: &[u8], name: &[u8], out: &mut Buf<PATH_MAX>) -> bool {
    out.clear();
    if dir.is_empty() {
        out.push(b'.');
    } else {
        out.push_bytes(dir);
    }
    out.push(b'/');
    out.push_bytes(name);
    path_usable(out.as_slice())
}

fn resolve_into(program: &[u8], out: &mut Buf<PATH_MAX>) -> bool {
    out.clear();
    if program.is_empty() || program.contains(&0) {
        return false;
    }

    /* absolute or relative path: never search PATH */
    if program.contains(&b'/') {
        out.push_bytes(program);
        return path_usable(out.as_slice());
    }

    if let Some(path) = getenv_bytes(b"PATH") {
        let mut rest = path;
        loop {
            let (part, next) = match rest.iter().position(|&b| b == b':') {
                Some(i) => (&rest[..i], Some(&rest[i + 1..])),
                None => (rest, None),
            };
            if join_dir(part, program, out) {
                return true;
            }
            match next {
                Some(n) => rest = n,
                None => break,
            }
        }
    }

    for dir in FALLBACK_DIRS {
        if join_dir(dir, program, out) {
            return true;
        }
    }
    false
}

/* -------------------------------------------------------------- tokenizing */

/// POSIX-like word splitting with single/double quotes and backslash escapes.
/// Returns the number of arguments written to `ptrs` (NUL-terminated).
fn parse_line(line: &[u8], buf: &mut [u8], ptrs: &mut [*const c_char]) -> Option<usize> {
    if buf.is_empty() || ptrs.len() < 2 {
        return None;
    }
    let mut i = 0usize;
    let mut b = 0usize;
    let mut n = 0usize;

    while i < line.len() {
        while i < line.len() && (line[i] == b' ' || line[i] == b'\t') {
            i += 1;
        }
        if i >= line.len() {
            break;
        }
        if n + 1 >= ptrs.len() || b + 1 >= buf.len() {
            return None;
        }

        let start = b;
        let mut quote = 0u8;

        while i < line.len() {
            let c = line[i];
            if quote == 0 {
                if c == b' ' || c == b'\t' {
                    break;
                }
                if c == b'\'' || c == b'"' {
                    quote = c;
                    i += 1;
                    continue;
                }
                if c == b'\\' {
                    i += 1;
                    if i < line.len() {
                        if b + 1 >= buf.len() {
                            return None;
                        }
                        buf[b] = line[i];
                        b += 1;
                        i += 1;
                    }
                    continue;
                }
            } else {
                if c == quote {
                    quote = 0;
                    i += 1;
                    continue;
                }
                if c == b'\\' && quote == b'"' {
                    i += 1;
                    if i < line.len() {
                        if b + 1 >= buf.len() {
                            return None;
                        }
                        buf[b] = line[i];
                        b += 1;
                        i += 1;
                    }
                    continue;
                }
            }
            if b + 1 >= buf.len() {
                return None;
            }
            buf[b] = c;
            b += 1;
            i += 1;
        }

        if quote != 0 {
            return None; /* unterminated quote */
        }
        buf[b] = 0;
        b += 1;
        ptrs[n] = buf[start..].as_ptr() as *const c_char;
        n += 1;
    }

    ptrs[n] = core::ptr::null();
    Some(n)
}

fn join_argv_into(
    argc: usize,
    argv: *const *const c_char,
    out: &mut Buf<LINE_MAX>,
) -> bool {
    out.clear();
    for i in 0..argc {
        let ptr = unsafe { *argv.add(i) };
        if ptr.is_null() {
            return false;
        }
        let part = unsafe { cstr(ptr) }.unwrap_or(b"");
        if i > 0 {
            out.push(b' ');
        }
        if out.len + part.len() + 1 >= LINE_MAX {
            return false;
        }
        out.push_bytes(part);
    }
    true
}

/* ------------------------------------------------------------------ launch */

fn shell_argv<'a>(
    line: &'a [u8],
    line_buf: &'a mut Buf<LINE_MAX>,
    args: &'a mut [*const c_char; 4],
) -> (&'a [u8], *const *const c_char) {
    line_buf.clear();
    line_buf.push_bytes(line);
    args[0] = b"/bin/sh\0".as_ptr() as *const c_char;
    args[1] = b"-c\0".as_ptr() as *const c_char;
    args[2] = line_buf.c_ptr();
    args[3] = core::ptr::null();
    (b"/bin/sh", args.as_ptr())
}

fn wait_exit_code(pid: c_int) -> i32 {
    let mut status: c_int = 0;
    loop {
        let r = unsafe { waitpid(pid, &mut status, 0) };
        if r == pid {
            break;
        }
        if r < 0 {
            if std::io::Error::last_os_error().raw_os_error().unwrap_or(0) == EINTR {
                continue;
            }
            return ERR_WAIT;
        }
    }
    if status & 0x7f == 0 {
        (status >> 8) & 0xff
    } else {
        128 + (status & 0x7f)
    }
}

fn launch(
    resolved: &[u8],
    exec_argv: *const *const c_char,
    display_name: &[u8],
    flags: i32,
    wait: bool,
) -> i32 {
    let mut fds: [c_int; 2] = [-1, -1];
    let have_pipe = unsafe { pipe(fds.as_mut_ptr()) } == 0;
    if !have_pipe {
        /* without a CLOEXEC handshake an exec failure would look successful */
        set_error_code(ERR_INTERNAL);
        return ERR_INTERNAL;
    }
    if unsafe { fcntl(fds[1], F_SETFD, FD_CLOEXEC) } != 0 {
        unsafe {
            close(fds[0]);
            close(fds[1]);
        }
        set_error_code(ERR_INTERNAL);
        return ERR_INTERNAL;
    }

    let pid = unsafe { fork() };
    if pid < 0 {
        if have_pipe {
            unsafe {
                close(fds[0]);
                close(fds[1]);
            }
        }
        set_error_code(ERR_FORK);
        return ERR_FORK;
    }

    if pid == 0 {
        /* child */
        unsafe {
            if have_pipe {
                close(fds[0]);
            }
            if flags & RUN_DETACH != 0 {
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
            }

            let mut path = Buf::<PATH_MAX>::new();
            path.push_bytes(resolved);
            execv(path.c_ptr(), exec_argv);

            /* exec failed: report errno to the parent through the CLOEXEC pipe */
            let err = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
            if have_pipe {
                let bytes = &err as *const i32 as *const c_void;
                let _ = write(fds[1], bytes, core::mem::size_of::<i32>());
                close(fds[1]);
            }
            _exit(127);
        }
    }

    /* parent: wait for the exec handshake before declaring success */
    if have_pipe {
        unsafe {
            close(fds[1]);
        }
        let mut err: i32 = 0;
        let n = unsafe {
            read(
                fds[0],
                &mut err as *mut i32 as *mut c_void,
                core::mem::size_of::<i32>(),
            )
        };
        unsafe {
            close(fds[0]);
        }
        if n > 0 {
            let mut msg = Buf::<160>::new();
            msg.push_str("exec failed (errno ");
            let mut tmp = [0u8; 12];
            let mut v = if err < 0 { -err } else { err } as u32;
            let mut i = tmp.len();
            if v == 0 {
                i -= 1;
                tmp[i] = b'0';
            } else {
                while v > 0 {
                    i -= 1;
                    tmp[i] = b'0' + (v % 10) as u8;
                    v /= 10;
                }
            }
            msg.push_bytes(&tmp[i..]);
            msg.push(b')');
            set_error(msg.as_slice());
            unsafe {
                waitpid(pid, core::ptr::null_mut(), 0);
            }
            return ERR_EXEC;
        }
    }

    let name = &display_name[..cstr_len(display_name)];
    process::note_launch(pid, name, flags & RUN_DETACH != 0);

    {
        let mut text = Buf::<192>::new();
        text.push_str("launched ");
        text.push_bytes(name);
        if flags & RUN_SHELL != 0 {
            text.push_str(" via sh -c");
        }
        if flags & RUN_DETACH != 0 {
            text.push_str(" (detached)");
        }
        log::write(1, text.as_slice());
        events::emit(EV_PROCESS, b"runner", text.as_slice());
    }

    if wait {
        wait_exit_code(pid)
    } else {
        pid
    }
}

fn run_argv(argc: usize, argv: *const *const c_char, flags: i32, wait: bool) -> i32 {
    if argv.is_null() || argc == 0 || argc > MAX_ARGS {
        set_error_code(ERR_ARG);
        return ERR_ARG;
    }

    let first = unsafe { *argv };
    if first.is_null() {
        set_error_code(ERR_EMPTY);
        return ERR_EMPTY;
    }
    let program = match unsafe { cstr(first) } {
        Some(p) if !p.is_empty() => p,
        _ => {
            set_error_code(ERR_EMPTY);
            return ERR_EMPTY;
        }
    };

    if flags & RUN_SHELL != 0 {
        let mut joined = Buf::<LINE_MAX>::new();
        if !join_argv_into(argc, argv, &mut joined) {
            set_error_code(ERR_ARG);
            return ERR_ARG;
        }
        let mut line = Buf::<LINE_MAX>::new();
        let mut sh_args: [*const c_char; 4] = [core::ptr::null(); 4];
        let (path, ptrs) = shell_argv(joined.as_slice(), &mut line, &mut sh_args);
        return launch(path, ptrs, b"sh", flags, wait);
    }

    let mut resolved = Buf::<PATH_MAX>::new();
    if !resolve_into(program, &mut resolved) {
        set_error_code(ERR_NOT_FOUND);
        return ERR_NOT_FOUND;
    }
    launch(resolved.as_slice(), argv, program, flags, wait)
}

fn run_line(line: &[u8], flags: i32, wait: bool) -> i32 {
    if line.is_empty() {
        set_error_code(ERR_EMPTY);
        return ERR_EMPTY;
    }

    if flags & RUN_SHELL != 0 {
        let mut line_buf = Buf::<LINE_MAX>::new();
        let mut sh_args: [*const c_char; 4] = [core::ptr::null(); 4];
        let (path, ptrs) = shell_argv(line, &mut line_buf, &mut sh_args);
        return launch(path, ptrs, b"sh", flags, wait);
    }

    let mut buf = [0u8; LINE_MAX];
    let mut ptrs: [*const c_char; MAX_ARGS + 1] = [core::ptr::null(); MAX_ARGS + 1];
    let argc = match parse_line(line, &mut buf, &mut ptrs) {
        Some(n) if n > 0 => n,
        _ => {
            set_error_code(ERR_EMPTY);
            return ERR_EMPTY;
        }
    };
    run_argv(argc, ptrs.as_ptr(), flags, wait)
}

/* --------------------------------------------------------------- C ABI ---- */

/// Internal safe helper used by the UCore application registry.
pub fn spawn_detached_line(line: &[u8]) -> i32 {
    run_line(line, RUN_DETACH, false)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_runner_spawn(
    argc: c_int,
    argv: *const *const c_char,
    flags: c_int,
) -> c_int {
    if argc <= 0 {
        set_error_code(ERR_ARG);
        return ERR_ARG;
    }
    run_argv(argc as usize, argv, flags, false)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_runner_run(
    argc: c_int,
    argv: *const *const c_char,
    flags: c_int,
) -> c_int {
    if argc <= 0 {
        set_error_code(ERR_ARG);
        return ERR_ARG;
    }
    run_argv(argc as usize, argv, flags, true)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_runner_spawn_line(
    line: *const c_char,
    flags: c_int,
) -> c_int {
    match cstr(line) {
        Some(text) => run_line(text, flags, false),
        None => {
            set_error_code(ERR_EMPTY);
            ERR_EMPTY
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_runner_run_line(
    line: *const c_char,
    flags: c_int,
) -> c_int {
    match cstr(line) {
        Some(text) => run_line(text, flags, true),
        None => {
            set_error_code(ERR_EMPTY);
            ERR_EMPTY
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_runner_resolve(
    program: *const c_char,
    out: *mut c_char,
    out_size: usize,
) -> c_int {
    if out.is_null() || out_size == 0 {
        set_error_code(ERR_ARG);
        return ERR_ARG;
    }
    let name = match cstr(program) {
        Some(p) if !p.is_empty() => p,
        _ => {
            set_error_code(ERR_EMPTY);
            return ERR_EMPTY;
        }
    };
    let mut resolved = Buf::<PATH_MAX>::new();
    if !resolve_into(name, &mut resolved) {
        set_error_code(ERR_NOT_FOUND);
        return ERR_NOT_FOUND;
    }
    let path = resolved.as_slice();
    if path.len() + 1 > out_size {
        set_error_code(ERR_ARG);
        return ERR_ARG;
    }
    core::ptr::copy_nonoverlapping(path.as_ptr(), out as *mut u8, path.len());
    *out.add(path.len()) = 0;
    path.len() as c_int
}

/* Keep the module honest about the fixed registry width. */
const _: () = assert!(NAME >= 32);
