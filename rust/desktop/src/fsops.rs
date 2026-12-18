//! Safe filesystem operations for the file manager.
//!
//! Guarantees:
//! * destinations are created with `create_new`, so an existing file is never
//!   overwritten silently;
//! * symlinks are never followed while copying or deleting;
//! * failed or cancelled operations remove the partial destination they
//!   created;
//! * deletion requires an explicit confirmation flag and refuses system roots;
//! * progress is reported through a callback, with no worker thread.

use core::ffi::{c_char, c_int, c_void};
use std::ffi::CString;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::util;

pub const FS_OK: c_int = 0;
pub const FS_ERR_ARG: c_int = -1;
pub const FS_ERR_EXISTS: c_int = -2;
pub const FS_ERR_ACCESS: c_int = -3;
pub const FS_ERR_IO: c_int = -4;
pub const FS_ERR_CANCEL: c_int = -5;
pub const FS_ERR_UNSAFE: c_int = -6;
pub const FS_ERR_NOT_FOUND: c_int = -7;

type ProgressFn =
    Option<unsafe extern "C" fn(done: u64, total: u64, path: *const c_char, user: *mut c_void) -> c_int>;

struct Progress {
    func: ProgressFn,
    user: usize,
}

static PROGRESS: Mutex<Progress> = Mutex::new(Progress {
    func: None,
    user: 0,
});
static LAST_ERROR: Mutex<Option<String>> = Mutex::new(None);

fn fail(code: c_int, message: &str) -> c_int {
    *LAST_ERROR.lock().unwrap() = Some(message.to_string());
    code
}

fn clear_error() {
    *LAST_ERROR.lock().unwrap() = None;
}

fn errno_code(err: &std::io::Error) -> c_int {
    match err.kind() {
        std::io::ErrorKind::PermissionDenied => FS_ERR_ACCESS,
        std::io::ErrorKind::NotFound => FS_ERR_NOT_FOUND,
        std::io::ErrorKind::AlreadyExists => FS_ERR_EXISTS,
        _ => FS_ERR_IO,
    }
}

fn cancelled(done: u64, total: u64, path: &Path) -> bool {
    let guard = PROGRESS.lock().unwrap();
    let Some(func) = guard.func else {
        return false;
    };
    let user = guard.user as *mut c_void;
    drop(guard);
    let Ok(cpath) = CString::new(path.display().to_string()) else {
        return false;
    };
    unsafe { func(done, total, cpath.as_ptr(), user) != 0 }
}

fn total_size(path: &Path, budget: &mut u32) -> u64 {
    if *budget == 0 {
        return 0;
    }
    *budget -= 1;
    let Ok(meta) = fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.file_type().is_symlink() {
        return 0;
    }
    if meta.is_file() {
        return meta.len();
    }
    if meta.is_dir() {
        let Ok(read) = fs::read_dir(path) else {
            return 0;
        };
        return read
            .flatten()
            .take(4096)
            .map(|e| total_size(&e.path(), budget))
            .sum();
    }
    0
}

fn copy_file(src: &Path, dst: &Path, done: &mut u64, total: u64) -> c_int {
    let mut input = match File::open(src) {
        Ok(f) => f,
        Err(e) => return fail(errno_code(&e), &format!("cannot read {}: {e}", src.display())),
    };
    let mut output = match OpenOptions::new().write(true).create_new(true).open(dst) {
        Ok(f) => f,
        Err(e) => {
            return fail(
                if e.kind() == std::io::ErrorKind::AlreadyExists {
                    FS_ERR_EXISTS
                } else {
                    errno_code(&e)
                },
                &format!("cannot create {}: {e}", dst.display()),
            )
        }
    };
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = match input.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) => {
                drop(output);
                let _ = fs::remove_file(dst);
                return fail(errno_code(&e), &format!("read failed: {e}"));
            }
        };
        if let Err(e) = output.write_all(&buf[..n]) {
            drop(output);
            let _ = fs::remove_file(dst);
            return fail(errno_code(&e), &format!("write failed: {e}"));
        }
        *done += n as u64;
        if cancelled(*done, total, dst) {
            drop(output);
            let _ = fs::remove_file(dst);
            return fail(FS_ERR_CANCEL, "operation cancelled");
        }
    }
    if let Err(e) = output.sync_all() {
        drop(output);
        let _ = fs::remove_file(dst);
        return fail(errno_code(&e), &format!("sync failed: {e}"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(src) {
            let _ = fs::set_permissions(dst, fs::Permissions::from_mode(meta.permissions().mode()));
        }
    }
    FS_OK
}

fn copy_tree(
    src: &Path,
    dst: &Path,
    depth: u32,
    entries: &mut u32,
    done: &mut u64,
    total: u64,
) -> c_int {
    if depth > 32 || *entries == 0 {
        return fail(FS_ERR_UNSAFE, "directory tree is too large");
    }
    *entries -= 1;
    let meta = match fs::symlink_metadata(src) {
        Ok(m) => m,
        Err(e) => return fail(errno_code(&e), &format!("cannot inspect {}: {e}", src.display())),
    };
    if meta.file_type().is_symlink() {
        return fail(
            FS_ERR_UNSAFE,
            "symbolic links are not copied or moved by the file manager",
        );
    }
    if meta.is_file() {
        return copy_file(src, dst, done, total);
    }
    if !meta.is_dir() {
        return fail(FS_ERR_UNSAFE, "unsupported file type");
    }
    if let Err(e) = fs::create_dir(dst) {
        return fail(
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                FS_ERR_EXISTS
            } else {
                errno_code(&e)
            },
            &format!("cannot create directory {}: {e}", dst.display()),
        );
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(dst, fs::Permissions::from_mode(meta.permissions().mode()));
    }
    let read = match fs::read_dir(src) {
        Ok(r) => r,
        Err(e) => {
            let _ = fs::remove_dir(dst);
            return fail(errno_code(&e), &format!("cannot list {}: {e}", src.display()));
        }
    };
    for entry in read.flatten() {
        if *entries == 0 {
            let _ = fs::remove_dir_all(dst);
            return fail(FS_ERR_UNSAFE, "directory tree is too large");
        }
        let name = entry.file_name();
        if name == "." || name == ".." {
            continue;
        }
        let child_src = src.join(&name);
        let child_dst = dst.join(&name);
        let rc = copy_tree(&child_src, &child_dst, depth + 1, entries, done, total);
        if rc != FS_OK {
            let _ = fs::remove_dir_all(dst);
            return rc;
        }
    }
    FS_OK
}

fn validate_paths(src: &str, dst: &str) -> Result<(PathBuf, PathBuf), c_int> {
    if src.is_empty() || dst.is_empty() || src.len() >= util::PATH_MAX || dst.len() >= util::PATH_MAX {
        return Err(fail(FS_ERR_ARG, "source and destination are required"));
    }
    let src = PathBuf::from(src);
    let dst = PathBuf::from(dst);
    if fs::symlink_metadata(&src).is_err() {
        return Err(fail(FS_ERR_NOT_FOUND, "source does not exist"));
    }
    if fs::symlink_metadata(&dst).is_ok() {
        return Err(fail(FS_ERR_EXISTS, "destination already exists"));
    }
    // Copying a directory onto itself is never valid.
    if let (Ok(a), Ok(b)) = (fs::canonicalize(&src), fs::canonicalize(dst.parent().unwrap_or(Path::new("/")))) {
        if b.starts_with(&a) {
            return Err(fail(FS_ERR_UNSAFE, "destination is inside the source"));
        }
    }
    Ok((src, dst))
}

pub fn copy(src: &str, dst: &str) -> c_int {
    clear_error();
    let (src, dst) = match validate_paths(src, dst) {
        Ok(p) => p,
        Err(code) => return code,
    };
    let mut budget = 100_000u32;
    let total = total_size(&src, &mut budget);
    let mut entries = 10_000u32;
    let mut done = 0u64;
    let rc = copy_tree(&src, &dst, 0, &mut entries, &mut done, total);
    if rc != FS_OK {
        // Best-effort cleanup of the partial destination we created.
        let _ = fs::remove_dir_all(&dst);
        let _ = fs::remove_file(&dst);
    }
    rc
}

pub fn move_path(src: &str, dst: &str) -> c_int {
    clear_error();
    let (src, dst) = match validate_paths(src, dst) {
        Ok(p) => p,
        Err(code) => return code,
    };
    // Never move a directory into itself.
    if let (Ok(a), Ok(b)) = (fs::canonicalize(&src), fs::canonicalize(dst.parent().unwrap_or(Path::new("/")))) {
        if b.starts_with(&a) {
            return fail(FS_ERR_UNSAFE, "destination is inside the source");
        }
    }
    match fs::rename(&src, &dst) {
        Ok(()) => return FS_OK,
        Err(e) if e.raw_os_error() == Some(18) => {
            // EXDEV: copy first; only remove the source after a full success.
            let rc = copy(&src.display().to_string(), &dst.display().to_string());
            if rc != FS_OK {
                return rc;
            }
            let meta = match fs::symlink_metadata(&src) {
                Ok(m) => m,
                Err(e) => return fail(errno_code(&e), "cannot inspect source after copy"),
            };
            let removed = if meta.is_dir() {
                fs::remove_dir_all(&src)
            } else {
                fs::remove_file(&src)
            };
            match removed {
                Ok(()) => FS_OK,
                Err(e) => fail(
                    errno_code(&e),
                    &format!("copied, but the source could not be removed: {e}"),
                ),
            }
        }
        Err(e) => fail(errno_code(&e), &format!("move failed: {e}")),
    }
}

pub fn rename_path(src: &str, dst: &str) -> c_int {
    clear_error();
    let (src, dst) = match validate_paths(src, dst) {
        Ok(p) => p,
        Err(code) => return code,
    };
    match fs::rename(&src, &dst) {
        Ok(()) => FS_OK,
        Err(e) => fail(errno_code(&e), &format!("rename failed: {e}")),
    }
}

pub fn delete(path: &str, confirmed: bool) -> c_int {
    clear_error();
    if !confirmed {
        return fail(FS_ERR_ARG, "deletion requires explicit confirmation");
    }
    if path.is_empty() || path.len() >= util::PATH_MAX {
        return fail(FS_ERR_ARG, "invalid path");
    }
    let p = PathBuf::from(path);
    let Ok(meta) = fs::symlink_metadata(&p) else {
        return fail(FS_ERR_NOT_FOUND, "path does not exist");
    };
    // Refuse dangerous targets even when the UI asked for confirmation.
    let absolute = fs::canonicalize(&p).unwrap_or_else(|_| p.clone());
    let mut components = absolute.components();
    let first = components.next();
    let second = components.next();
    if first.is_none() || second.is_none() {
        return fail(FS_ERR_UNSAFE, "refusing to delete a filesystem root");
    }
    if let Some(home) = util::home() {
        if absolute == home {
            return fail(FS_ERR_UNSAFE, "refusing to delete the home directory");
        }
        if absolute == home.join(".config") || absolute == home.join(".local") {
            return fail(FS_ERR_UNSAFE, "refusing to delete a configuration directory");
        }
    }
    if meta.file_type().is_symlink() || meta.is_file() {
        match fs::remove_file(&p) {
            Ok(()) => FS_OK,
            Err(e) => fail(errno_code(&e), &format!("delete failed: {e}")),
        }
    } else if meta.is_dir() {
        // std::fs::remove_dir_all does not follow symlinks for entries.
        match fs::remove_dir_all(&p) {
            Ok(()) => FS_OK,
            Err(e) => fail(errno_code(&e), &format!("delete failed: {e}")),
        }
    } else {
        fail(FS_ERR_UNSAFE, "unsupported file type")
    }
}

/// Read the kernel mount table and Android shared storage entries.  These are
/// the devices the host actually exposes; no capacity or removability is
/// invented.  The file manager labels this view as a mount list.
pub fn devices() -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Some(text) = util::read_text(Path::new("/proc/self/mounts"), 256 * 1024) {
        for line in text.lines().take(256) {
            let mut fields = line.split_whitespace();
            let Some(device) = fields.next() else { continue };
            let Some(mount) = fields.next() else { continue };
            let Some(fstype) = fields.next() else { continue };
            let decode = |s: &str| {
                s.replace("\\040", " ").replace("\\011", "\t").replace("\\134", "\\")
            };
            let mount = decode(mount);
            if matches!(
                fstype,
                "proc" | "sysfs" | "devtmpfs" | "devpts" | "cgroup" | "cgroup2" | "securityfs"
                    | "debugfs" | "tracefs" | "pstore" | "bpf" | "configfs" | "fusectl"
                    | "mqueue" | "hugetlbfs" | "autofs" | "binfmt_misc" | "efivarfs"
            ) {
                continue;
            }
            if out.len() >= 32 {
                break;
            }
            out.push((mount, decode(device)));
            let _ = fstype;
        }
    }
    for android in ["/storage/emulated/0", "/sdcard"] {
        let p = Path::new(android);
        if p.is_dir() && !out.iter().any(|(m, _)| m == android) && out.len() < 32 {
            out.push((android.to_string(), "android-storage".to_string()));
        }
    }
    out
}

// ---------------------------------------------------------------- C ABI --

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_fs_copy(src: *const c_char, dst: *const c_char) -> c_int {
    let (Some(src), Some(dst)) = (util::cstr(src), util::cstr(dst)) else {
        return fail(FS_ERR_ARG, "invalid path");
    };
    copy(
        &String::from_utf8_lossy(src),
        &String::from_utf8_lossy(dst),
    )
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_fs_move(src: *const c_char, dst: *const c_char) -> c_int {
    let (Some(src), Some(dst)) = (util::cstr(src), util::cstr(dst)) else {
        return fail(FS_ERR_ARG, "invalid path");
    };
    move_path(
        &String::from_utf8_lossy(src),
        &String::from_utf8_lossy(dst),
    )
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_fs_rename(src: *const c_char, dst: *const c_char) -> c_int {
    let (Some(src), Some(dst)) = (util::cstr(src), util::cstr(dst)) else {
        return fail(FS_ERR_ARG, "invalid path");
    };
    rename_path(
        &String::from_utf8_lossy(src),
        &String::from_utf8_lossy(dst),
    )
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_fs_delete(path: *const c_char, confirmed: c_int) -> c_int {
    let Some(path) = util::cstr(path) else {
        return fail(FS_ERR_ARG, "invalid path");
    };
    delete(&String::from_utf8_lossy(path), confirmed != 0)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_fs_error(out: *mut c_char, out_size: usize) {
    if out.is_null() || out_size == 0 {
        return;
    }
    let message = LAST_ERROR
        .lock()
        .ok()
        .and_then(|m| m.clone())
        .unwrap_or_default();
    util::copy_cstr(
        core::slice::from_raw_parts_mut(out as *mut u8, out_size),
        message.as_bytes(),
    );
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_fs_set_progress(
    func: ProgressFn,
    user: *mut c_void,
) {
    let mut guard = PROGRESS.lock().unwrap();
    guard.func = func;
    guard.user = user as usize;
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_fs_devices(out: *mut c_char, out_size: usize) -> c_int {
    if out.is_null() || out_size == 0 {
        return -1;
    }
    let mut text = String::new();
    let devices = devices();
    for (mount, device) in &devices {
        let line = format!("{mount}\t{device}\n");
        if text.len() + line.len() >= out_size {
            break;
        }
        text.push_str(&line);
    }
    util::copy_cstr(
        core::slice::from_raw_parts_mut(out as *mut u8, out_size),
        text.as_bytes(),
    );
    devices.len() as c_int
}
