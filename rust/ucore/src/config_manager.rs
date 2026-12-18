//! Typed, validated, layered configuration manager.
//!
//! Drop-in C-ABI replacement for `src/config_manager.c`.  The public struct
//! (`xenus_config_manager_t`) is owned by the caller and keeps its exact C
//! layout, so existing C callers and both config tests work unchanged.
//!
//! The Rust side fixes the parts that were easiest to get wrong in C: line
//! parsing, key validation, value normalisation and the atomic save path all
//! operate on byte slices with explicit bounds.  Storage stays fixed-size and
//! allocation-free apart from the bounded read/save buffers.

use core::ffi::{c_char, c_int};
use std::ffi::{CStr, OsStr};
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::io::FromRawFd;

const MAX_KEYS: usize = 128;
const KEY_LEN: usize = 64;
const VALUE_LEN: usize = 192;
const PATH_LEN: usize = 512;
const ERROR_LEN: usize = 192;
const CHANNEL_LEN: usize = 48;

const OK: c_int = 0;
const ERR: c_int = -1;
const ERR_ARG: c_int = -2;
const ERR_NOT_FOUND: c_int = -5;

const T_STRING: c_int = 0;
const T_INT: c_int = 1;
const T_BOOL: c_int = 2;

const SRC_NONE: c_int = -1;
const SRC_DEFAULT: c_int = 0;
const SRC_SYSTEM: c_int = 1;
const SRC_USER: c_int = 2;

const EVENT_CONFIG_CHANGED: c_int = 4;

#[repr(C)]
pub struct CfgSpec {
    pub key: *const c_char,
    pub typ: c_int,
    pub default_value: *const c_char,
    pub min_int: c_int,
    pub max_int: c_int,
    pub max_len: usize,
    pub choices: *const *const c_char,
}

#[repr(C)]
pub struct CfgEntry {
    pub key: [c_char; KEY_LEN],
    pub typ: c_int,
    pub default_value: [c_char; VALUE_LEN],
    pub system_value: [c_char; VALUE_LEN],
    pub user_value: [c_char; VALUE_LEN],
    pub has_system: c_int,
    pub has_user: c_int,
    pub min_int: c_int,
    pub max_int: c_int,
    pub max_len: usize,
    pub choices: *const *const c_char,
}

#[repr(C)]
pub struct CfgManager {
    pub entries: [CfgEntry; MAX_KEYS],
    pub count: usize,
    pub system_path: [c_char; PATH_LEN],
    pub user_path: [c_char; PATH_LEN],
    pub last_error: [c_char; ERROR_LEN],
    pub ignore_unknown: c_int,
    pub notify_changes: c_int,
}

#[repr(C)]
struct Event {
    type_: c_int,
    time_ms: u32,
    id: u64,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    state: u32,
    code: u32,
    text: [c_char; 128],
    window: *mut core::ffi::c_void,
}

extern "C" {
    fn xenus_event_post(event: *const Event) -> c_int;
    fn mkstemp(template: *mut c_char) -> c_int;
}

// ------------------------------------------------------------- byte helpers --

fn bytes_of(buf: &[c_char]) -> &[u8] {
    let p = buf.as_ptr() as *const u8;
    let mut n = 0usize;
    while n < buf.len() && unsafe { *p.add(n) } != 0 {
        n += 1;
    }
    unsafe { core::slice::from_raw_parts(p, n) }
}

fn cbytes<'a>(p: *const c_char) -> &'a [u8] {
    if p.is_null() {
        b""
    } else {
        unsafe { CStr::from_ptr(p) }.to_bytes()
    }
}

/// snprintf(dst, len, "%s", src): truncate and NUL-terminate, clear the rest
/// so stale bytes can never leak into the file format.
fn put_str(dst: &mut [c_char], src: &[u8]) {
    let n = src.len().min(dst.len() - 1);
    for b in dst.iter_mut() {
        *b = 0;
    }
    for (i, b) in src[..n].iter().enumerate() {
        dst[i] = *b as c_char;
    }
}

/// memcpy of a whole layer buffer: value plus zero padding to VALUE_LEN.
fn put_layer(dst: &mut [c_char; VALUE_LEN], src: &[u8]) {
    put_str(dst, src);
}

fn is_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

fn trim(mut s: &[u8]) -> &[u8] {
    while !s.is_empty() && is_space(s[0]) {
        s = &s[1..];
    }
    let mut end = s.len();
    while end > 0 && is_space(s[end - 1]) {
        end -= 1;
    }
    &s[..end]
}

fn lower(c: u8) -> u8 {
    if c.is_ascii_uppercase() {
        c - b'A' + b'a'
    } else {
        c
    }
}

fn ascii_ieq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).all(|(x, y)| lower(*x) == lower(*y))
}

fn valid_key(key: &[u8]) -> bool {
    if key.is_empty() || key.len() >= KEY_LEN {
        return false;
    }
    key.iter()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.'))
}

const SECRET_WORDS: [&[u8]; 14] = [
    b"password",
    b"passwd",
    b"passphrase",
    b"secret",
    b"token",
    b"api_key",
    b"apikey",
    b"access_key",
    b"private_key",
    b"credential",
    b"credentials",
    b"auth_key",
    b"session_key",
    b"cookie",
];

fn key_is_secret(key: &[u8]) -> bool {
    if key.is_empty() {
        return false;
    }
    let low: Vec<u8> = key.iter().map(|c| lower(*c)).collect();
    SECRET_WORDS
        .iter()
        .any(|w| low.windows(w.len()).any(|win| win == *w))
}

fn parse_int(s: &[u8], out: &mut i32) -> bool {
    let mut i = 0usize;
    while i < s.len() && matches!(s[i], b' ' | b'\t') {
        i += 1;
    }
    let mut neg = false;
    if i < s.len() {
        match s[i] {
            b'+' => i += 1,
            b'-' => {
                neg = true;
                i += 1;
            }
            _ => {}
        }
    }
    let start = i;
    let mut value: i64 = 0;
    while i < s.len() && s[i].is_ascii_digit() {
        value = value * 10 + (s[i] - b'0') as i64;
        if value > i32::MAX as i64 + 1 {
            return false;
        }
        i += 1;
    }
    if i == start {
        return false;
    }
    while i < s.len() && matches!(s[i], b' ' | b'\t') {
        i += 1;
    }
    if i != s.len() {
        return false;
    }
    let value = if neg { -value } else { value };
    if value < i32::MIN as i64 || value > i32::MAX as i64 {
        return false;
    }
    *out = value as i32;
    true
}

fn parse_bool(s: &[u8], out: &mut i32) -> bool {
    if s == b"1"
        || ascii_ieq(s, b"true")
        || ascii_ieq(s, b"yes")
        || ascii_ieq(s, b"on")
        || ascii_ieq(s, b"light")
    {
        *out = 1;
        return true;
    }
    if s == b"0"
        || ascii_ieq(s, b"false")
        || ascii_ieq(s, b"no")
        || ascii_ieq(s, b"off")
        || ascii_ieq(s, b"dark")
    {
        *out = 0;
        return true;
    }
    false
}

fn normalise(e: &CfgEntry, value: &[u8], out: &mut [u8; VALUE_LEN]) -> bool {
    let mut buf = [0u8; 32];
    match e.typ {
        T_STRING => {
            let max = if e.max_len != 0 {
                e.max_len
            } else {
                VALUE_LEN - 1
            };
            if value.len() > max || value.len() >= VALUE_LEN {
                return false;
            }
            if value.iter().any(|c| matches!(c, b'\n' | b'\r' | 0)) {
                return false;
            }
            if !e.choices.is_null() {
                let mut i = 0usize;
                let mut found = false;
                loop {
                    let p = unsafe { *e.choices.add(i) };
                    if p.is_null() {
                        break;
                    }
                    if cbytes(p) == value {
                        found = true;
                        break;
                    }
                    i += 1;
                }
                if !found {
                    return false;
                }
            }
            *out = [0; VALUE_LEN];
            out[..value.len()].copy_from_slice(value);
            true
        }
        T_INT => {
            let mut n = 0i32;
            if !parse_int(value, &mut n) || n < e.min_int || n > e.max_int {
                return false;
            }
            let s = fmt_int(&mut buf, n);
            out[..s.len()].copy_from_slice(s);
            true
        }
        T_BOOL => {
            let mut b = 0i32;
            if !parse_bool(value, &mut b) {
                return false;
            }
            out[0] = if b != 0 { b'1' } else { b'0' };
            true
        }
        _ => false,
    }
}

fn fmt_int(buf: &mut [u8; 32], value: i32) -> &[u8] {
    let mut n = value as i64;
    let mut i = buf.len();
    let neg = n < 0;
    if n == 0 {
        i -= 1;
        buf[i] = b'0';
    }
    while n != 0 {
        i -= 1;
        buf[i] = b'0' + (n % 10).unsigned_abs() as u8;
        n /= 10;
    }
    if neg {
        i -= 1;
        buf[i] = b'-';
    }
    &buf[i..]
}

fn fmt_int32(value: i32) -> ([u8; 32], usize) {
    let mut b = [0u8; 32];
    let s = fmt_int(&mut b, value);
    let n = s.len();
    // move to the front
    let mut out = [0u8; 32];
    out[..n].copy_from_slice(&b[32 - n..]);
    (out, n)
}

// --------------------------------------------------------------- manager --

impl CfgManager {
    fn find(&self, key: &[u8]) -> Option<usize> {
        for i in 0..self.count.min(MAX_KEYS) {
            if bytes_of(&self.entries[i].key) == key {
                return Some(i);
            }
        }
        None
    }

    fn set_error(&mut self, msg: &str) {
        put_str(&mut self.last_error, msg.as_bytes());
    }
}

unsafe fn mref<'a>(m: *mut CfgManager) -> Option<&'a mut CfgManager> {
    if m.is_null() {
        None
    } else {
        Some(&mut *m)
    }
}

fn effective(e: &CfgEntry) -> &[u8] {
    if e.has_user != 0 {
        bytes_of(&e.user_value)
    } else if e.has_system != 0 {
        bytes_of(&e.system_value)
    } else {
        bytes_of(&e.default_value)
    }
}

fn post_change(key: &[u8], value: &[u8]) {
    let mut ev: Event = unsafe { core::mem::zeroed() };
    ev.type_ = EVENT_CONFIG_CHANGED;
    let mut n = 0usize;
    for b in key.iter().take(64) {
        if n + 1 >= ev.text.len() {
            break;
        }
        ev.text[n] = *b as c_char;
        n += 1;
    }
    if n + 1 < ev.text.len() {
        ev.text[n] = b'=' as c_char;
        n += 1;
    }
    for b in value {
        if n + 1 >= ev.text.len() {
            break;
        }
        ev.text[n] = *b as c_char;
        n += 1;
    }
    unsafe {
        xenus_event_post(&ev);
    }
}

fn store_user(m: &mut CfgManager, idx: usize, value: &[u8]) -> c_int {
    let mut norm = [0u8; VALUE_LEN];
    let before = effective(&m.entries[idx]).to_vec();
    if !normalise(&m.entries[idx], value, &mut norm) {
        let typ = type_name(m.entries[idx].typ);
        let key = bytes_of(&m.entries[idx].key).to_vec();
        let msg = format!(
            "set: invalid {} value for '{}'",
            typ,
            String::from_utf8_lossy(&key)
        );
        m.set_error(&msg);
        return ERR_ARG;
    }
    put_layer(&mut m.entries[idx].user_value, trim_cstr(&norm));
    m.entries[idx].has_user = 1;
    if m.notify_changes != 0 {
        let now = effective(&m.entries[idx]).to_vec();
        if now != before {
            let key = bytes_of(&m.entries[idx].key).to_vec();
            post_change(&key, &now);
        }
    }
    OK
}

fn trim_cstr(buf: &[u8; VALUE_LEN]) -> &[u8] {
    let mut n = 0usize;
    while n < buf.len() && buf[n] != 0 {
        n += 1;
    }
    &buf[..n]
}

fn type_name(t: c_int) -> &'static str {
    match t {
        T_STRING => "string",
        T_INT => "int",
        T_BOOL => "bool",
        _ => "unknown",
    }
}

fn channel_key(chan: &[u8], key: &[u8], out: &mut [u8; KEY_LEN]) -> bool {
    if !valid_key(chan) || !valid_key(key) {
        return false;
    }
    let n = chan.len() + 1 + key.len();
    if n >= out.len() {
        return false;
    }
    out[..chan.len()].copy_from_slice(chan);
    out[chan.len()] = b'.';
    out[chan.len() + 1..n].copy_from_slice(key);
    true
}

// ------------------------------------------------------------ file helpers --

fn os_path(bytes: &[u8]) -> &std::path::Path {
    std::path::Path::new(OsStr::from_bytes(bytes))
}

fn ensure_parent(path: &[u8]) -> bool {
    let p = os_path(path);
    let parent = match p.parent() {
        Some(v) if !v.as_os_str().is_empty() => v,
        _ => return true,
    };
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(parent)
        .is_ok()
        || parent.exists()
}

struct TempFile {
    file: File,
    path: Vec<u8>,
}

fn make_temp(user_path: &[u8]) -> Option<TempFile> {
    let mut t = user_path.to_vec();
    t.extend_from_slice(b".tmp.XXXXXX\0");
    let fd = unsafe { mkstemp(t.as_mut_ptr() as *mut c_char) };
    if fd < 0 {
        return None;
    }
    let file = unsafe { File::from_raw_fd(fd) };
    let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
    t.pop(); // drop the NUL for rename/unlink
    Some(TempFile { file, path: t })
}

fn commit(mut tmp: TempFile, user_path: &[u8]) -> bool {
    if tmp.file.flush().is_err() || tmp.file.sync_all().is_err() {
        let _ = std::fs::remove_file(os_path(&tmp.path));
        return false;
    }
    drop(tmp.file);
    if std::fs::rename(os_path(&tmp.path), os_path(user_path)).is_err() {
        let _ = std::fs::remove_file(os_path(&tmp.path));
        return false;
    }
    tmp.path.clear();
    true
}

fn io_message(path: &[u8], e: &std::io::Error) -> String {
    format!(
        "{}: {}",
        String::from_utf8_lossy(path),
        e.to_string()
    )
}

// --------------------------------------------------------------- C ABI ----

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_init(m: *mut CfgManager) {
    if let Some(m) = mref(m) {
        for e in m.entries.iter_mut() {
            e.key = [0; KEY_LEN];
            e.typ = 0;
            e.default_value = [0; VALUE_LEN];
            e.system_value = [0; VALUE_LEN];
            e.user_value = [0; VALUE_LEN];
            e.has_system = 0;
            e.has_user = 0;
            e.min_int = 0;
            e.max_int = 0;
            e.max_len = 0;
            e.choices = core::ptr::null();
        }
        m.count = 0;
        m.system_path = [0; PATH_LEN];
        m.user_path = [0; PATH_LEN];
        m.last_error = [0; ERROR_LEN];
        m.ignore_unknown = 0;
        m.notify_changes = 0;
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_set_ignore_unknown(m: *mut CfgManager, ignore: c_int) {
    if let Some(m) = mref(m) {
        m.ignore_unknown = if ignore != 0 { 1 } else { 0 };
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_key_is_secret(key: *const c_char) -> c_int {
    if key.is_null() {
        return 0;
    }
    if key_is_secret(cbytes(key)) {
        1
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn xenus_cfg_type_name(t: c_int) -> *const c_char {
    static STRING: [u8; 7] = *b"string\0";
    static INT: [u8; 4] = *b"int\0";
    static BOOL: [u8; 5] = *b"bool\0";
    static UNKNOWN: [u8; 8] = *b"unknown\0";
    let s: &[u8] = match t {
        T_STRING => &STRING,
        T_INT => &INT,
        T_BOOL => &BOOL,
        _ => &UNKNOWN,
    };
    s.as_ptr() as *const c_char
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_define(
    m: *mut CfgManager,
    spec: *const CfgSpec,
) -> c_int {
    let m = match mref(m) {
        Some(v) => v,
        None => return ERR_ARG,
    };
    if spec.is_null() {
        m.set_error("define: missing manager or spec");
        return ERR_ARG;
    }
    let spec = &*spec;
    let key = cbytes(spec.key);
    if !valid_key(key) {
        let shown = if spec.key.is_null() {
            "(null)".to_string()
        } else {
            String::from_utf8_lossy(key).into_owned()
        };
        m.set_error(&format!("define: invalid key '{}'", shown));
        return ERR_ARG;
    }
    if key_is_secret(key) {
        m.set_error(&format!(
            "define: refusing secret-like key '{}'",
            String::from_utf8_lossy(key)
        ));
        return ERR_ARG;
    }
    if m.find(key).is_some() {
        m.set_error(&format!(
            "define: duplicate key '{}'",
            String::from_utf8_lossy(key)
        ));
        return ERR_ARG;
    }
    if m.count >= MAX_KEYS {
        m.set_error(&format!("define: schema full ({} keys)", MAX_KEYS));
        return -8; // XENUS_ERR_FULL
    }
    if !(spec.typ == T_STRING || spec.typ == T_INT || spec.typ == T_BOOL) {
        m.set_error(&format!(
            "define: bad type for '{}'",
            String::from_utf8_lossy(key)
        ));
        return ERR_ARG;
    }
    if spec.typ == T_INT && spec.min_int > spec.max_int {
        m.set_error(&format!(
            "define: inverted range for '{}'",
            String::from_utf8_lossy(key)
        ));
        return ERR_ARG;
    }
    if spec.typ != T_STRING && !spec.choices.is_null() {
        m.set_error(&format!(
            "define: choices need a string key ('{}')",
            String::from_utf8_lossy(key)
        ));
        return ERR_ARG;
    }
    if spec.max_len >= VALUE_LEN {
        m.set_error(&format!(
            "define: max_len too large for '{}'",
            String::from_utf8_lossy(key)
        ));
        return ERR_ARG;
    }

    let idx = m.count;
    {
        let e = &mut m.entries[idx];
        *e = CfgEntry {
            key: [0; KEY_LEN],
            typ: spec.typ,
            default_value: [0; VALUE_LEN],
            system_value: [0; VALUE_LEN],
            user_value: [0; VALUE_LEN],
            has_system: 0,
            has_user: 0,
            min_int: spec.min_int,
            max_int: spec.max_int,
            max_len: spec.max_len,
            choices: spec.choices,
        };
        put_str(&mut e.key, key);
    }

    let mut norm = [0u8; VALUE_LEN];
    let default = cbytes(spec.default_value);
    if !normalise(&m.entries[idx], default, &mut norm) {
        m.set_error(&format!(
            "define: invalid default for '{}'",
            String::from_utf8_lossy(key)
        ));
        return ERR_ARG;
    }
    put_layer(&mut m.entries[idx].default_value, trim_cstr(&norm));
    m.count += 1;
    OK
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_define_all(
    m: *mut CfgManager,
    specs: *const CfgSpec,
    count: usize,
) -> c_int {
    let m = match mref(m) {
        Some(v) => v,
        None => return ERR_ARG,
    };
    if specs.is_null() && count != 0 {
        m.set_error("define_all: missing manager or specs");
        return ERR_ARG;
    }
    let saved = m.count;
    for i in 0..count {
        let rc = xenus_cfg_define(m as *mut CfgManager, specs.add(i));
        if rc != OK {
            rollback(m, saved);
            return rc;
        }
    }
    OK
}

fn rollback(m: &mut CfgManager, saved: usize) {
    for i in saved..m.count {
        m.entries[i] = CfgEntry {
            key: [0; KEY_LEN],
            typ: 0,
            default_value: [0; VALUE_LEN],
            system_value: [0; VALUE_LEN],
            user_value: [0; VALUE_LEN],
            has_system: 0,
            has_user: 0,
            min_int: 0,
            max_int: 0,
            max_len: 0,
            choices: core::ptr::null(),
        };
    }
    m.count = saved;
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_define_channel(
    m: *mut CfgManager,
    channel: *const c_char,
    specs: *const CfgSpec,
    count: usize,
) -> c_int {
    let m = match mref(m) {
        Some(v) => v,
        None => return ERR_ARG,
    };
    let chan = cbytes(channel);
    if channel.is_null() || !valid_key(chan) || (specs.is_null() && count != 0) {
        m.set_error("define_channel: missing manager, channel or specs");
        return ERR_ARG;
    }
    if chan.len() >= CHANNEL_LEN || key_is_secret(chan) {
        m.set_error(&format!(
            "define_channel: invalid channel '{}'",
            String::from_utf8_lossy(chan)
        ));
        return ERR_ARG;
    }
    let saved = m.count;
    for i in 0..count {
        let spec = &*specs.add(i);
        let mut full = [0u8; KEY_LEN];
        if !channel_key(chan, cbytes(spec.key), &mut full) {
            let shown = if spec.key.is_null() {
                "(null)".to_string()
            } else {
                String::from_utf8_lossy(cbytes(spec.key)).into_owned()
            };
            m.set_error(&format!("define_channel: invalid key '{}'", shown));
            rollback(m, saved);
            return ERR_ARG;
        }
        let prefixed = CfgSpec {
            key: full.as_ptr() as *const c_char,
            typ: spec.typ,
            default_value: spec.default_value,
            min_int: spec.min_int,
            max_int: spec.max_int,
            max_len: spec.max_len,
            choices: spec.choices,
        };
        if xenus_cfg_define(m as *mut CfgManager, &prefixed as *const CfgSpec) != OK {
            rollback(m, saved);
            return ERR_ARG;
        }
    }
    OK
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_channel_get(
    m: *const CfgManager,
    channel: *const c_char,
    key: *const c_char,
) -> *const c_char {
    let mut full = [0u8; KEY_LEN];
    if !channel_key(cbytes(channel), cbytes(key), &mut full) {
        return core::ptr::null();
    }
    xenus_cfg_get(m, full.as_ptr() as *const c_char)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_channel_get_string(
    m: *const CfgManager,
    channel: *const c_char,
    key: *const c_char,
    out: *mut c_char,
    out_size: usize,
) -> c_int {
    let mut full = [0u8; KEY_LEN];
    if !channel_key(cbytes(channel), cbytes(key), &mut full) {
        return ERR_ARG;
    }
    xenus_cfg_get_string(m, full.as_ptr() as *const c_char, out, out_size)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_channel_get_int(
    m: *const CfgManager,
    channel: *const c_char,
    key: *const c_char,
    out: *mut c_int,
) -> c_int {
    let mut full = [0u8; KEY_LEN];
    if !channel_key(cbytes(channel), cbytes(key), &mut full) {
        return ERR_ARG;
    }
    xenus_cfg_get_int(m, full.as_ptr() as *const c_char, out)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_channel_get_bool(
    m: *const CfgManager,
    channel: *const c_char,
    key: *const c_char,
    out: *mut c_int,
) -> c_int {
    let mut full = [0u8; KEY_LEN];
    if !channel_key(cbytes(channel), cbytes(key), &mut full) {
        return ERR_ARG;
    }
    xenus_cfg_get_bool(m, full.as_ptr() as *const c_char, out)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_channel_set_string(
    m: *mut CfgManager,
    channel: *const c_char,
    key: *const c_char,
    value: *const c_char,
) -> c_int {
    let mut full = [0u8; KEY_LEN];
    if !channel_key(cbytes(channel), cbytes(key), &mut full) {
        return ERR_ARG;
    }
    xenus_cfg_set_string(m, full.as_ptr() as *const c_char, value)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_channel_set_int(
    m: *mut CfgManager,
    channel: *const c_char,
    key: *const c_char,
    value: c_int,
) -> c_int {
    let mut full = [0u8; KEY_LEN];
    if !channel_key(cbytes(channel), cbytes(key), &mut full) {
        return ERR_ARG;
    }
    xenus_cfg_set_int(m, full.as_ptr() as *const c_char, value)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_channel_set_bool(
    m: *mut CfgManager,
    channel: *const c_char,
    key: *const c_char,
    value: c_int,
) -> c_int {
    let mut full = [0u8; KEY_LEN];
    if !channel_key(cbytes(channel), cbytes(key), &mut full) {
        return ERR_ARG;
    }
    xenus_cfg_set_bool(m, full.as_ptr() as *const c_char, value)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_channel_reset_user(
    m: *mut CfgManager,
    channel: *const c_char,
    key: *const c_char,
) -> c_int {
    let mut full = [0u8; KEY_LEN];
    if !channel_key(cbytes(channel), cbytes(key), &mut full) {
        return ERR_ARG;
    }
    xenus_cfg_reset_user(m, full.as_ptr() as *const c_char)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_set_paths(
    m: *mut CfgManager,
    system_path: *const c_char,
    user_path: *const c_char,
) -> c_int {
    let m = match mref(m) {
        Some(v) => v,
        None => return ERR_ARG,
    };
    let sys = if system_path.is_null() {
        None
    } else {
        Some(cbytes(system_path))
    };
    let user = if user_path.is_null() {
        None
    } else {
        Some(cbytes(user_path))
    };
    if sys.map_or(false, |s| s.len() >= PATH_LEN) || user.map_or(false, |s| s.len() >= PATH_LEN)
    {
        m.set_error("set_paths: path too long");
        return ERR_ARG;
    }
    put_str(&mut m.system_path, sys.unwrap_or(b""));
    put_str(&mut m.user_path, user.unwrap_or(b""));
    OK
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_default_paths(m: *mut CfgManager) -> c_int {
    let m = match mref(m) {
        Some(v) => v,
        None => return ERR_ARG,
    };
    let system = match std::env::var_os("XENUS_SYSTEM_CONFIG") {
        Some(v) if !v.is_empty() => v.as_bytes().to_vec(),
        _ => b"/etc/xenus/config".to_vec(),
    };
    let user = if let Some(v) = std::env::var_os("XENUS_CONFIG") {
        if v.is_empty() {
            None
        } else {
            Some(v.as_bytes().to_vec())
        }
    } else if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        let b = xdg.as_bytes();
        if b.first() == Some(&b'/') {
            let mut v = b.to_vec();
            v.extend_from_slice(b"/xenus/config");
            Some(v)
        } else {
            home_config()
        }
    } else {
        home_config()
    };
    let sys_c = std::ffi::CString::new(system).unwrap_or_default();
    let user_c = user
        .as_ref()
        .and_then(|u| std::ffi::CString::new(u.clone()).ok());
    xenus_cfg_set_paths(
        m,
        sys_c.as_ptr(),
        user_c.as_ref().map_or(core::ptr::null(), |c| c.as_ptr()),
    )
}

fn home_config() -> Option<Vec<u8>> {
    match std::env::var_os("HOME") {
        Some(h) if !h.is_empty() => {
            let mut v = h.as_bytes().to_vec();
            v.extend_from_slice(b"/.config/xenus/config");
            Some(v)
        }
        _ => None,
    }
}

fn read_layer(m: &mut CfgManager, path: &[u8], user: bool, saw_error: &mut bool) -> c_int {
    if path.is_empty() {
        return OK;
    }
    let file = match File::open(os_path(path)) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return OK,
        Err(e) => {
            m.set_error(&io_message(path, &e));
            return -7; // XENUS_ERR_IO
        }
    };
    let mut reader = BufReader::new(file);
    let mut line: Vec<u8> = Vec::new();
    let mut lineno = 0; // 0-based -> displayed as +1
    loop {
        line.clear();
        let n = {
            let mut capped = (&mut reader).take(1023);
            match capped.read_until(b'\n', &mut line) {
                Ok(n) => n,
                Err(_) => {
                    m.set_error(&format!(
                        "{}: read error",
                        String::from_utf8_lossy(path)
                    ));
                    return -7;
                }
            }
        };
        if n == 0 {
            break;
        }
        lineno += 1;
        if let Some(z) = line.iter().position(|&b| b == 0) {
            line.truncate(z);
        }
        let s = trim(&line);
        if s.is_empty() || s[0] == b'#' {
            continue;
        }
        let eq = match s.iter().position(|&b| b == b'=') {
            Some(p) => p,
            None => {
                if !*saw_error {
                    m.set_error(&format!(
                        "{}:{}: missing '='",
                        String::from_utf8_lossy(path),
                        lineno
                    ));
                }
                *saw_error = true;
                continue;
            }
        };
        let key = trim(&s[..eq]);
        let val = trim(&s[eq + 1..]);

        if !valid_key(key) {
            if m.ignore_unknown != 0 {
                continue;
            }
            if !*saw_error {
                m.set_error(&format!(
                    "{}:{}: invalid key",
                    String::from_utf8_lossy(path),
                    lineno
                ));
            }
            *saw_error = true;
            continue;
        }
        if key_is_secret(key) {
            if m.ignore_unknown != 0 {
                continue;
            }
            if !*saw_error {
                m.set_error(&format!(
                    "{}:{}: secret-like keys are not allowed",
                    String::from_utf8_lossy(path),
                    lineno
                ));
            }
            *saw_error = true;
            continue;
        }
        let idx = match m.find(key) {
            Some(i) => i,
            None => {
                if m.ignore_unknown != 0 {
                    continue;
                }
                if !*saw_error {
                    m.set_error(&format!(
                        "{}:{}: unknown key '{}'",
                        String::from_utf8_lossy(path),
                        lineno,
                        String::from_utf8_lossy(key)
                    ));
                }
                *saw_error = true;
                continue;
            }
        };
        let mut norm = [0u8; VALUE_LEN];
        if !normalise(&m.entries[idx], val, &mut norm) {
            if !*saw_error {
                m.set_error(&format!(
                    "{}:{}: invalid value for '{}'",
                    String::from_utf8_lossy(path),
                    lineno,
                    String::from_utf8_lossy(key)
                ));
            }
            *saw_error = true;
            continue;
        }
        let value = trim_cstr(&norm).to_vec();
        if user {
            put_layer(&mut m.entries[idx].user_value, &value);
            m.entries[idx].has_user = 1;
        } else {
            put_layer(&mut m.entries[idx].system_value, &value);
            m.entries[idx].has_system = 1;
        }
    }
    OK
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_load(m: *mut CfgManager) -> c_int {
    let m = match mref(m) {
        Some(v) => v,
        None => return ERR_ARG,
    };
    for i in 0..m.count {
        m.entries[i].has_system = 0;
        m.entries[i].has_user = 0;
        m.entries[i].system_value[0] = 0;
        m.entries[i].user_value[0] = 0;
    }
    m.last_error[0] = 0;

    let system = bytes_of(&m.system_path).to_vec();
    let user = bytes_of(&m.user_path).to_vec();
    let mut saw_error = false;
    let rc = read_layer(m, &system, false, &mut saw_error);
    if rc != OK {
        return rc;
    }
    let rc = read_layer(m, &user, true, &mut saw_error);
    if rc != OK {
        return rc;
    }
    if saw_error {
        ERR
    } else {
        OK
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_last_error(m: *const CfgManager) -> *const c_char {
    if m.is_null() {
        return b"\0".as_ptr() as *const c_char;
    }
    (*m).last_error.as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_get(
    m: *const CfgManager,
    key: *const c_char,
) -> *const c_char {
    if m.is_null() || key.is_null() {
        return core::ptr::null();
    }
    let m = &*m;
    match m.find(cbytes(key)) {
        Some(i) => effective(&m.entries[i]).as_ptr() as *const c_char,
        None => core::ptr::null(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_source(
    m: *const CfgManager,
    key: *const c_char,
) -> c_int {
    if m.is_null() || key.is_null() {
        return SRC_NONE;
    }
    let m = &*m;
    match m.find(cbytes(key)) {
        Some(i) => {
            if m.entries[i].has_user != 0 {
                SRC_USER
            } else if m.entries[i].has_system != 0 {
                SRC_SYSTEM
            } else {
                SRC_DEFAULT
            }
        }
        None => SRC_NONE,
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_get_string(
    m: *const CfgManager,
    key: *const c_char,
    out: *mut c_char,
    out_size: usize,
) -> c_int {
    let p = xenus_cfg_get(m, key);
    if p.is_null() || out.is_null() || out_size == 0 {
        return ERR_ARG;
    }
    let v = CStr::from_ptr(p).to_bytes();
    if v.len() >= out_size {
        return ERR_ARG;
    }
    let dst = core::slice::from_raw_parts_mut(out as *mut u8, out_size);
    dst[..v.len()].copy_from_slice(v);
    dst[v.len()] = 0;
    OK
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_get_int(
    m: *const CfgManager,
    key: *const c_char,
    out: *mut c_int,
) -> c_int {
    let p = xenus_cfg_get(m, key);
    if p.is_null() || out.is_null() {
        return ERR_ARG;
    }
    let mut v = 0i32;
    if !parse_int(CStr::from_ptr(p).to_bytes(), &mut v) {
        return ERR_ARG;
    }
    *out = v;
    OK
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_get_bool(
    m: *const CfgManager,
    key: *const c_char,
    out: *mut c_int,
) -> c_int {
    let p = xenus_cfg_get(m, key);
    if p.is_null() || out.is_null() {
        return ERR_ARG;
    }
    let mut v = 0i32;
    if !parse_bool(CStr::from_ptr(p).to_bytes(), &mut v) {
        return ERR_ARG;
    }
    *out = v;
    OK
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_set_string(
    m: *mut CfgManager,
    key: *const c_char,
    value: *const c_char,
) -> c_int {
    set_typed(m, key, value, T_STRING)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_set_int(
    m: *mut CfgManager,
    key: *const c_char,
    value: c_int,
) -> c_int {
    let (buf, n) = fmt_int32(value);
    set_typed(m, key, buf[..n].as_ptr() as *const c_char, T_INT)
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_set_bool(
    m: *mut CfgManager,
    key: *const c_char,
    value: c_int,
) -> c_int {
    static ONE: [u8; 2] = *b"1\0";
    static ZERO: [u8; 2] = *b"0\0";
    let s = if value != 0 { &ONE } else { &ZERO };
    set_typed(m, key, s.as_ptr() as *const c_char, T_BOOL)
}

unsafe fn set_typed(
    m: *mut CfgManager,
    key: *const c_char,
    value: *const c_char,
    want: c_int,
) -> c_int {
    let m = match mref(m) {
        Some(v) => v,
        None => return ERR_ARG,
    };
    let keyb = cbytes(key);
    let idx = match m.find(keyb) {
        Some(i) => i,
        None => {
            let shown = if key.is_null() {
                "(null)".to_string()
            } else {
                String::from_utf8_lossy(keyb).into_owned()
            };
            m.set_error(&format!("set: unknown key '{}'", shown));
            return ERR_NOT_FOUND;
        }
    };
    if m.entries[idx].typ != want {
        m.set_error(&format!(
            "set: '{}' is not a {}",
            String::from_utf8_lossy(keyb),
            type_name(want)
        ));
        return ERR_ARG;
    }
    store_user(m, idx, cbytes(value))
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_reset_user(
    m: *mut CfgManager,
    key: *const c_char,
) -> c_int {
    let m = match mref(m) {
        Some(v) => v,
        None => return ERR_ARG,
    };
    let keyb = cbytes(key);
    let idx = match m.find(keyb) {
        Some(i) => i,
        None => {
            let shown = if key.is_null() {
                "(null)".to_string()
            } else {
                String::from_utf8_lossy(keyb).into_owned()
            };
            m.set_error(&format!("reset: unknown key '{}'", shown));
            return ERR_NOT_FOUND;
        }
    };
    let before = effective(&m.entries[idx]).to_vec();
    put_layer(&mut m.entries[idx].user_value, b"");
    m.entries[idx].has_user = 0;
    if m.notify_changes != 0 {
        let now = effective(&m.entries[idx]).to_vec();
        if now != before {
            let k = bytes_of(&m.entries[idx].key).to_vec();
            post_change(&k, &now);
        }
    }
    OK
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_set_notify(m: *mut CfgManager, enabled: c_int) {
    if let Some(m) = mref(m) {
        m.notify_changes = if enabled != 0 { 1 } else { 0 };
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_validate(m: *const CfgManager) -> c_int {
    let mm = match mref(m as *mut CfgManager) {
        Some(v) => v,
        None => return ERR_ARG,
    };
    for i in 0..mm.count {
        let key = bytes_of(&mm.entries[i].key).to_vec();
        if !valid_key(&key) || key_is_secret(&key) {
            mm.set_error("validate: invalid or secret-like key");
            return ERR;
        }
        let e = &mm.entries[i];
        if !(e.typ == T_STRING || e.typ == T_INT || e.typ == T_BOOL) {
            let msg = format!(
                "validate: bad type for '{}'",
                String::from_utf8_lossy(&key)
            );
            mm.set_error(&msg);
            return ERR;
        }
        let mut scratch = [0u8; VALUE_LEN];
        if !normalise(e, bytes_of(&e.default_value), &mut scratch) {
            let msg = format!(
                "validate: invalid default for '{}'",
                String::from_utf8_lossy(&key)
            );
            mm.set_error(&msg);
            return ERR;
        }
        if e.has_system != 0 && !normalise(e, bytes_of(&e.system_value), &mut scratch) {
            let msg = format!(
                "validate: invalid system value for '{}'",
                String::from_utf8_lossy(&key)
            );
            mm.set_error(&msg);
            return ERR;
        }
        if e.has_user != 0 && !normalise(e, bytes_of(&e.user_value), &mut scratch) {
            let msg = format!(
                "validate: invalid user value for '{}'",
                String::from_utf8_lossy(&key)
            );
            mm.set_error(&msg);
            return ERR;
        }
    }
    OK
}

fn save_precheck(m: &mut CfgManager) -> Result<(), c_int> {
    if bytes_of(&m.user_path).is_empty() {
        m.set_error("save: no user config path");
        return Err(ERR_ARG);
    }
    if unsafe { xenus_cfg_validate(m as *const CfgManager) } != OK {
        let err = String::from_utf8_lossy(bytes_of(&m.last_error)).into_owned();
        m.set_error(&format!("save: refusing invalid configuration: {}", err));
        return Err(ERR);
    }
    let user_path = bytes_of(&m.user_path).to_vec();
    if !ensure_parent(&user_path) {
        m.set_error(&format!(
            "save: cannot create directory for '{}'",
            String::from_utf8_lossy(&user_path)
        ));
        return Err(-7);
    }
    if user_path.len() + b".tmp.XXXXXX".len() >= PATH_LEN + 16 {
        m.set_error("save: user path too long");
        return Err(ERR_ARG);
    }
    Ok(())
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_save_user(m: *mut CfgManager) -> c_int {
    let m = match mref(m) {
        Some(v) => v,
        None => return ERR_ARG,
    };
    if let Err(rc) = save_precheck(m) {
        return rc;
    }
    let user_path = bytes_of(&m.user_path).to_vec();
    let mut tmp = match make_temp(&user_path) {
        Some(t) => t,
        None => {
            m.set_error("save: mkstemp failed");
            return -7;
        }
    };
    let mut out = Vec::with_capacity(256);
    out.extend_from_slice(
        b"# XENUS user configuration - generated by the Config Manager.\n# Only user overrides are stored here.\n",
    );
    for i in 0..m.count {
        let e = &m.entries[i];
        if e.has_user == 0 {
            continue;
        }
        out.extend_from_slice(bytes_of(&e.key));
        out.push(b'=');
        out.extend_from_slice(bytes_of(&e.user_value));
        out.push(b'\n');
    }
    if tmp.file.write_all(&out).is_err() {
        let _ = std::fs::remove_file(os_path(&tmp.path));
        m.set_error("save: write error");
        return -7;
    }
    if !commit(tmp, &user_path) {
        m.set_error("save: flush or rename failed");
        return -7;
    }
    OK
}

fn line_key(line: &[u8]) -> Option<&[u8]> {
    let mut i = 0usize;
    while i < line.len() && matches!(line[i], b' ' | b'\t') {
        i += 1;
    }
    if i >= line.len() || matches!(line[i], b'\n' | b'\r' | b'#') {
        return None;
    }
    let rest = &line[i..];
    let eq = rest.iter().position(|&b| b == b'=')?;
    let mut end = eq;
    while end > 0 && matches!(rest[end - 1], b' ' | b'\t') {
        end -= 1;
    }
    if end == 0 || end >= KEY_LEN {
        return None;
    }
    Some(&rest[..end])
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cfg_save_user_merge(m: *mut CfgManager) -> c_int {
    let m = match mref(m) {
        Some(v) => v,
        None => return ERR_ARG,
    };
    if let Err(rc) = save_precheck(m) {
        return rc;
    }
    let user_path = bytes_of(&m.user_path).to_vec();

    let existing = match std::fs::read(os_path(&user_path)) {
        Ok(v) => Some(v),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            m.set_error(&io_message(&user_path, &e));
            return -7;
        }
    };

    let mut tmp = match make_temp(&user_path) {
        Some(t) => t,
        None => {
            m.set_error("save: mkstemp failed");
            return -7;
        }
    };
    let mut out: Vec<u8> = Vec::with_capacity(512);

    if existing.is_none() {
        out.extend_from_slice(
            b"# XENUS user configuration - generated by the Config Manager.\n",
        );
    }
    if let Some(data) = &existing {
        for line in split_fgets(data) {
            if let Some(k) = line_key(line) {
                if m.find(k).is_some() {
                    continue;
                }
            }
            out.extend_from_slice(line);
            if !line.is_empty() && line[line.len() - 1] != b'\n' {
                out.push(b'\n');
            }
        }
    }
    for i in 0..m.count {
        let e = &m.entries[i];
        if e.has_user == 0 {
            continue;
        }
        out.extend_from_slice(bytes_of(&e.key));
        out.push(b'=');
        out.extend_from_slice(bytes_of(&e.user_value));
        out.push(b'\n');
    }
    if tmp.file.write_all(&out).is_err() {
        let _ = std::fs::remove_file(os_path(&tmp.path));
        m.set_error("save: write error");
        return -7;
    }
    if !commit(tmp, &user_path) {
        m.set_error("save: flush or rename failed");
        return -7;
    }
    OK
}

/// Split a file into fgets(1023)-sized chunks, matching the C reader.
fn split_fgets(data: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < data.len() {
        let end = (i + 1023).min(data.len());
        let chunk = &data[i..end];
        match chunk.iter().position(|&b| b == b'\n') {
            Some(p) => {
                out.push(&data[i..i + p + 1]);
                i = i + p + 1;
            }
            None => {
                out.push(chunk);
                i = end;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_matches_c() {
        assert_eq!(core::mem::size_of::<CfgEntry>(), 680);
        assert_eq!(core::mem::size_of::<CfgManager>(), 88272);
    }

    #[test]
    fn key_validation() {
        assert!(valid_key(b"ui.theme"));
        assert!(!valid_key(b""));
        assert!(!valid_key(b"bad key"));
        assert!(key_is_secret(b"db.password"));
        assert!(!key_is_secret(b"ui.theme"));
    }
}
