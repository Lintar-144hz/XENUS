//! Plugin loader + manager (replaces `src/plugin/loader.c` + `manager.c`).
//!
//! Same lifecycle and the same fail-closed order as the C implementation:
//! the security gate (`xenus_security_check_plugin`) runs before `dlopen`, and
//! capabilities are granted only after the plugin passed ABI validation.
//!
//! The host still owns every string: entries live behind `Box` so the
//! `const xenus_plugin_info_t *` handed to C stays valid until the table is
//! reset, exactly like the static C table did.  No daemon, no thread, no
//! polling: the only I/O is reading the plugin directories when the caller
//! asks for discovery.
//!
//! `dlopen`/`dlsym`/`dlclose` stay raw because loading foreign code cannot be
//! made safe; everything around them (paths, metadata, table bounds, string
//! copies) is checked Rust.

use core::ffi::{c_char, c_int, c_void};
use core::ptr;
use std::ffi::{CStr, CString, OsStr};
use std::os::unix::ffi::OsStrExt;

const MAX_PLUGINS: usize = 32;
const PATH_LEN: usize = 512;
const NAME_LEN: usize = 64;
const VERSION_LEN: usize = 32;
const DESC_LEN: usize = 128;
const ERROR_LEN: usize = 192;

const OK: c_int = 0;
const ERR: c_int = -1;
const ERR_ARG: c_int = -2;
const ERR_STATE: c_int = -3;
const ERR_NOT_FOUND: c_int = -5;
const ERR_VERSION: c_int = -6;
const ERR_IO: c_int = -7;
const ERR_FULL: c_int = -8;

const LOG_DEBUG: c_int = 0;
const LOG_INFO: c_int = 1;
const LOG_ERROR: c_int = 3;

const EVENT_PLUGIN_LOADED: c_int = 5;
const EVENT_PLUGIN_FAILED: c_int = 6;

const AUDIT_CAPABILITY_DENIED: c_int = 6;
const AUDIT_CAPABILITY_GRANTED: c_int = 11;

const TRUST_TRUSTED: c_int = 1;
const CAP_PLUGIN_DEFAULT: u32 = (1 << 0) | (1 << 7) | (1 << 8);

const ABI_VERSION: u32 = 1;
const RTLD_NOW: c_int = 2;
const RTLD_LOCAL: c_int = 0;
const R_OK: c_int = 4;

const STATE_DISCOVERED: c_int = 1;
const STATE_LOADED: c_int = 2;
const STATE_RUNNING: c_int = 3;
const STATE_FAILED: c_int = 4;
const STATE_UNLOADED: c_int = 5;

type InitFn = unsafe extern "C" fn(*const c_void) -> c_int;
type ShutdownFn = unsafe extern "C" fn();

#[repr(C)]
pub struct PluginInfo {
    pub info_size: u32,
    pub abi_version: u32,
    pub name: *const c_char,
    pub version: *const c_char,
    pub description: *const c_char,
    pub api_major: u32,
    pub api_minor: u32,
}

#[repr(C)]
struct ScanResult {
    status: i16,
    risk: i16,
    reason: i16,
    hash_status: i16,
    trust: i16,
    flags: u32,
    detail: [c_char; 96],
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
    window: *mut c_void,
}

extern "C" {
    fn dlopen(file: *const c_char, mode: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlclose(handle: *mut c_void) -> c_int;
    fn dlerror() -> *mut c_char;
    fn access(path: *const c_char, mode: c_int) -> c_int;

    fn xenus_log(level: c_int, message: *const c_char);
    fn xenus_event_post(event: *const Event) -> c_int;
    fn xenus_api_table() -> *const c_void;
    fn xenus_api_version_check(want_major: u32, want_minor: u32) -> c_int;
    fn xenus_security_check_plugin(path: *const c_char, result: *mut ScanResult)
        -> c_int;
    fn xenus_trust_get(path: *const c_char) -> c_int;
    fn xenus_security_grant(subject: *const c_char, caps: u32) -> c_int;
    fn xenus_security_revoke(subject: *const c_char, caps: u32) -> c_int;
    fn xenus_audit_log(event: c_int, subject: *const c_char, risk: c_int,
                       detail: *const c_char);
}

struct Entry {
    in_use: bool,
    state: c_int,
    path: CString,
    error: CString,
    dl: *mut c_void,
    name: CString,
    version: CString,
    description: CString,
    abi_version: u32,
    api_major: u32,
    api_minor: u32,
    init: Option<InitFn>,
    shutdown: Option<ShutdownFn>,
    view: PluginInfo,
}

impl Entry {
    fn empty() -> Entry {
        let empty = CString::default();
        Entry {
            in_use: false,
            state: 0,
            path: empty.clone(),
            error: empty.clone(),
            dl: ptr::null_mut(),
            name: empty.clone(),
            version: empty.clone(),
            description: empty,
            abi_version: 0,
            api_major: 0,
            api_minor: 0,
            init: None,
            shutdown: None,
            view: PluginInfo {
                info_size: core::mem::size_of::<PluginInfo>() as u32,
                abi_version: 0,
                name: ptr::null(),
                version: ptr::null(),
                description: ptr::null(),
                api_major: 0,
                api_minor: 0,
            },
        }
    }

    fn refresh_view(&mut self) {
        self.view.info_size = core::mem::size_of::<PluginInfo>() as u32;
        self.view.abi_version = self.abi_version;
        self.view.name = self.name.as_ptr();
        self.view.version = self.version.as_ptr();
        self.view.description = self.description.as_ptr();
        self.view.api_major = self.api_major;
        self.view.api_minor = self.api_minor;
    }

    fn set_error(&mut self, msg: &str) {
        let bytes: Vec<u8> = msg
            .as_bytes()
            .iter()
            .copied()
            .take(ERROR_LEN - 1)
            .filter(|b| *b != 0)
            .collect();
        self.error = CString::new(bytes).unwrap_or_default();
    }

    fn name_or_path(&self) -> *const c_char {
        if self.name.as_bytes().is_empty() {
            self.path.as_ptr()
        } else {
            self.name.as_ptr()
        }
    }
}

struct Manager {
    initialized: bool,
    search_path: CString,
    entries: Vec<Box<Entry>>,
}

impl Manager {
    fn new() -> Manager {
        Manager {
            initialized: false,
            search_path: CString::default(),
            entries: Vec::new(),
        }
    }

    fn clear(&mut self) {
        self.entries.clear();
    }

    fn subject(name: &CStr) -> CString {
        let mut buf = [0u8; 80];
        let prefix = b"plugin:";
        buf[..prefix.len()].copy_from_slice(prefix);
        let n = name.to_bytes().len().min(buf.len() - prefix.len() - 1);
        buf[prefix.len()..prefix.len() + n].copy_from_slice(&name.to_bytes()[..n]);
        let end = prefix.len() + n;
        CString::new(buf[..end].to_vec()).unwrap_or_default()
    }

    fn post_event(type_: c_int, index: usize, text: *const c_char) {
        let mut ev: Event = unsafe { core::mem::zeroed() };
        ev.type_ = type_;
        ev.id = index as u64;
        let n = if text.is_null() {
            0
        } else {
            unsafe { CStr::from_ptr(text) }.to_bytes().len()
        };
        let text_len = n.min(ev.text.len() - 1);
        for i in 0..text_len {
            ev.text[i] = unsafe { *text.add(i) } as c_char;
        }
        unsafe {
            xenus_event_post(&ev);
        }
    }

    fn drop_caps(&mut self, idx: usize) {
        let name = self.entries[idx].name.clone();
        if name.as_bytes().is_empty() {
            return;
        }
        let subject = Manager::subject(&name);
        let rc = unsafe { xenus_security_revoke(subject.as_ptr(), 0xffff_ffff) };
        if rc == OK {
            let detail = CString::new("capabilities revoked on unload").unwrap();
            unsafe {
                xenus_audit_log(
                    AUDIT_CAPABILITY_DENIED,
                    subject.as_ptr(),
                    0,
                    detail.as_ptr(),
                );
            }
        }
    }

    fn close_entry(&mut self, idx: usize) {
        let e = &mut self.entries[idx];
        if !e.dl.is_null() {
            unsafe {
                dlclose(e.dl);
            }
        }
        e.dl = ptr::null_mut();
        e.init = None;
        e.shutdown = None;
    }

    fn stop_entry(&mut self, idx: usize) {
        {
            let e = &mut self.entries[idx];
            if !e.dl.is_null() {
                if let Some(f) = e.shutdown {
                    unsafe { f() };
                }
            }
        }
        self.close_entry(idx);
    }

    fn unload_all(&mut self) -> c_int {
        if !self.initialized {
            return ERR_STATE;
        }
        let mut n = 0;
        for i in 0..self.entries.len() {
            if !self.entries[i].in_use {
                continue;
            }
            let state = self.entries[i].state;
            if state == STATE_RUNNING || state == STATE_LOADED {
                self.drop_caps(i);
                if state == STATE_RUNNING {
                    self.stop_entry(i);
                } else {
                    self.close_entry(i);
                }
                self.entries[i].state = STATE_UNLOADED;
                n += 1;
            }
        }
        if n > 0 {
            logf(LOG_INFO, format_args!("plugins: unloaded {}", n));
        }
        OK
    }

    fn find_path(&self, path: &str) -> (isize, isize) {
        let mut free_slot: isize = -1;
        for (i, e) in self.entries.iter().enumerate() {
            if !e.in_use {
                if free_slot < 0 {
                    free_slot = i as isize;
                }
                continue;
            }
            if e.path.to_bytes() == path.as_bytes() {
                return (i as isize, free_slot);
            }
        }
        (-1, free_slot)
    }

    fn fail_entry(&mut self, idx: usize, msg: &str, fallback: &str) {
        let e = &mut self.entries[idx];
        e.state = STATE_FAILED;
        let text = if msg.is_empty() { fallback } else { msg };
        e.set_error(text);
        let shown = e.name_or_path();
        logf(
            LOG_ERROR,
            format_args!("plugins: {}: {}", unsafe { CStr::from_ptr(shown) }
                .to_string_lossy(), text),
        );
        Manager::post_event(EVENT_PLUGIN_FAILED, idx, shown);
    }

    fn load_index(&mut self, idx: usize) -> c_int {
        let e = &mut self.entries[idx];
        if e.state == STATE_LOADED || e.state == STATE_RUNNING {
            return ERR_STATE;
        }

        let path_bytes = e.path.to_bytes().to_vec();
        let path_c = match CString::new(path_bytes) {
            Ok(v) => v,
            Err(_) => return ERR_ARG,
        };
        let gpath = realpath(&path_c);

        // security gate: path safety -> scan -> trust -> policy, before dlopen
        let mut sres: ScanResult = unsafe { core::mem::zeroed() };
        if unsafe { xenus_security_check_plugin(gpath.as_ptr(), &mut sres) } != OK {
            let detail = unsafe {
                CStr::from_ptr(sres.detail.as_ptr()).to_string_lossy().into_owned()
            };
            let msg = if detail.is_empty() {
                "security: plugin rejected".to_string()
            } else {
                format!("security: {}", detail)
            };
            let idx2 = idx;
            self.fail_entry(idx2, &msg, "rejected by security");
            return ERR;
        }

        let mut err = String::new();
        match unsafe { open_plugin(&mut self.entries[idx], gpath.as_ptr(), &mut err) } {
            Ok(()) => {}
            Err(st) => {
                let idx2 = idx;
                self.fail_entry(idx2, &err, "invalid plugin");
                return st;
            }
        }

        self.entries[idx].state = STATE_LOADED;
        self.entries[idx].error = CString::default();

        let name = self.entries[idx].name.clone();
        let subject = Manager::subject(&name);
        let trust = unsafe { xenus_trust_get(gpath.as_ptr()) };
        if trust == TRUST_TRUSTED {
            if unsafe { xenus_security_grant(subject.as_ptr(), CAP_PLUGIN_DEFAULT) } == OK {
                let detail = CString::new("plugin defaults").unwrap();
                unsafe {
                    xenus_audit_log(AUDIT_CAPABILITY_GRANTED, subject.as_ptr(), 0,
                                    detail.as_ptr());
                }
            }
        } else {
            let detail = CString::new("untrusted plugin: no capabilities").unwrap();
            unsafe {
                xenus_audit_log(AUDIT_CAPABILITY_DENIED, subject.as_ptr(), 0,
                                detail.as_ptr());
            }
        }

        let mut err2 = String::new();
        let started = {
            let e = &mut self.entries[idx];
            match unsafe { start_plugin(e, &mut err2) } {
                Ok(()) => true,
                Err(_) => false,
            }
        };
        if !started {
            self.close_entry(idx);
            unsafe {
                xenus_security_revoke(subject.as_ptr(), 0xffff_ffff);
            }
            let idx2 = idx;
            self.fail_entry(idx2, &err2, "init failed");
            return ERR;
        }

        self.entries[idx].state = STATE_RUNNING;
        let name = self.entries[idx].name.clone();
        let version = self.entries[idx].version.clone();
        logf(
            LOG_INFO,
            format_args!(
                "plugins: {} {} running",
                name.to_string_lossy(),
                version.to_string_lossy()
            ),
        );
        let shown = self.entries[idx].name.as_ptr();
        Manager::post_event(EVENT_PLUGIN_LOADED, idx, shown);
        OK
    }
}

unsafe fn open_plugin(
    e: &mut Entry,
    gpath: *const c_char,
    err: &mut String,
) -> Result<(), c_int> {
    e.dl = ptr::null_mut();
    e.name = CString::default();
    e.version = CString::default();
    e.description = CString::default();
    e.init = None;
    e.shutdown = None;

    let dl = dlopen(gpath, RTLD_NOW | RTLD_LOCAL);
    if dl.is_null() {
        let de = dlerror();
        let text = if de.is_null() {
            "unknown error".to_string()
        } else {
            CStr::from_ptr(de).to_string_lossy().into_owned()
        };
        *err = format!("dlopen failed: {}", text);
        return Err(ERR_IO);
    }

    let sym_info = dlsym(dl, b"xenus_plugin_info\0".as_ptr() as *const c_char);
    let sym_init = dlsym(dl, b"xenus_plugin_init\0".as_ptr() as *const c_char);
    let sym_shutdown = dlsym(dl, b"xenus_plugin_shutdown\0".as_ptr() as *const c_char);
    if sym_info.is_null() || sym_init.is_null() || sym_shutdown.is_null() {
        let mut missing = String::new();
        if sym_info.is_null() {
            missing.push_str("xenus_plugin_info ");
        }
        if sym_init.is_null() {
            missing.push_str("xenus_plugin_init ");
        }
        if sym_shutdown.is_null() {
            missing.push_str("xenus_plugin_shutdown");
        }
        *err = format!("missing entry point(s): {}", missing);
        dlclose(dl);
        return Err(ERR_NOT_FOUND);
    }

    let info_fn: unsafe extern "C" fn() -> *const PluginInfo =
        core::mem::transmute(sym_info);
    let info = info_fn();
    if info.is_null() {
        *err = "xenus_plugin_info() returned NULL".to_string();
        dlclose(dl);
        return Err(ERR_VERSION);
    }

    let min_size = core::mem::size_of::<PluginInfo>() as u32;
    let info_size = ptr::read_unaligned(ptr::addr_of!((*info).info_size));
    if info_size < min_size {
        *err = format!("info_size {} too small (need >= {})", info_size, min_size);
        dlclose(dl);
        return Err(ERR_VERSION);
    }

    // v1-compatible from here: metadata is copied into host memory, so it
    // survives dlclose and is still reported for a rejected plugin.
    e.name = copy_cstr(ptr::read_unaligned(ptr::addr_of!((*info).name)), NAME_LEN);
    e.version =
        copy_cstr(ptr::read_unaligned(ptr::addr_of!((*info).version)), VERSION_LEN);
    e.description = copy_cstr(
        ptr::read_unaligned(ptr::addr_of!((*info).description)),
        DESC_LEN,
    );
    e.abi_version = ptr::read_unaligned(ptr::addr_of!((*info).abi_version));
    e.api_major = ptr::read_unaligned(ptr::addr_of!((*info).api_major));
    e.api_minor = ptr::read_unaligned(ptr::addr_of!((*info).api_minor));
    e.refresh_view();

    if e.abi_version != ABI_VERSION {
        *err = format!(
            "plugin ABI {}, host ABI {}",
            e.abi_version, ABI_VERSION
        );
        dlclose(dl);
        return Err(ERR_VERSION);
    }
    if e.name.as_bytes().is_empty() {
        *err = "plugin has no name".to_string();
        dlclose(dl);
        return Err(ERR_ARG);
    }
    if e.version.as_bytes().is_empty() {
        *err = "plugin has no version".to_string();
        dlclose(dl);
        return Err(ERR_ARG);
    }
    if xenus_api_version_check(e.api_major, e.api_minor) != OK {
        let (hm, hn) = host_api_version();
        *err = format!(
            "requires API {}.{}, host provides {}.{}",
            e.api_major, e.api_minor, hm, hn
        );
        dlclose(dl);
        return Err(ERR_VERSION);
    }

    e.init = Some(core::mem::transmute::<*mut c_void, InitFn>(sym_init));
    e.shutdown = Some(core::mem::transmute::<*mut c_void, ShutdownFn>(
        sym_shutdown,
    ));
    e.dl = dl;
    Ok(())
}

unsafe fn start_plugin(e: &mut Entry, err: &mut String) -> Result<(), c_int> {
    let init = match e.init {
        Some(f) if !e.dl.is_null() => f,
        _ => return Err(ERR_ARG),
    };
    let rc = init(xenus_api_table());
    if rc != 0 {
        *err = format!("init failed (code {})", rc);
        return Err(ERR);
    }
    Ok(())
}

fn host_api_version() -> (u32, u32) {
    // First two fields of xenus_api_t, filled from the header constants.
    unsafe {
        let api = xenus_api_table() as *const u32;
        if api.is_null() {
            (0, 0)
        } else {
            (ptr::read_unaligned(api), ptr::read_unaligned(api.add(1)))
        }
    }
}

/// Resolve symlinks like `realpath`; fall back to the given path on error.
fn realpath(path: &CString) -> CString {
    let os = OsStr::from_bytes(path.to_bytes());
    match std::fs::canonicalize(std::path::Path::new(os)) {
        Ok(p) => {
            let bytes = p.as_os_str().as_bytes();
            CString::new(bytes.to_vec()).unwrap_or_else(|_| path.clone())
        }
        Err(_) => path.clone(),
    }
}

fn copy_cstr(src: *const c_char, max: usize) -> CString {
    if src.is_null() {
        return CString::default();
    }
    let bytes = unsafe { CStr::from_ptr(src) }.to_bytes();
    let n = bytes.len().min(max - 1);
    let mut out = Vec::with_capacity(n);
    out.extend_from_slice(&bytes[..n]);
    CString::new(out).unwrap_or_default()
}

fn logf(level: c_int, args: core::fmt::Arguments<'_>) {
    let mut buf = [0u8; 256];
    let mut w = SliceWriter::new(&mut buf);
    let _ = core::fmt::write(&mut w, args);
    let n = w.len.min(buf.len() - 1);
    buf[n] = 0;
    unsafe {
        xenus_log(level, buf.as_ptr() as *const c_char);
    }
}

struct SliceWriter<'a> {
    buf: &'a mut [u8],
    len: usize,
}

impl<'a> SliceWriter<'a> {
    fn new(buf: &'a mut [u8]) -> SliceWriter<'a> {
        SliceWriter { buf, len: 0 }
    }
}

impl core::fmt::Write for SliceWriter<'_> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let room = self.buf.len() - 1 - self.len;
        let n = s.len().min(room);
        self.buf[self.len..self.len + n].copy_from_slice(&s.as_bytes()[..n]);
        self.len += n;
        Ok(())
    }
}

// ------------------------------------------------------------ global state --

static mut MGR: Option<Manager> = None;

fn mgr() -> &'static mut Manager {
    unsafe {
        let slot = ptr::addr_of_mut!(MGR);
        if (*slot).is_none() {
            *slot = Some(Manager::new());
        }
        (*slot).as_mut().unwrap()
    }
}

#[no_mangle]
pub extern "C" fn xenus_plugins_init(path: *const c_char) -> c_int {
    let m = mgr();
    if m.initialized {
        return ERR_STATE;
    }

    let explicit = if path.is_null() {
        None
    } else {
        let s = unsafe { CStr::from_ptr(path) }.to_bytes();
        if s.is_empty() { None } else { Some(s) }
    };
    let chosen: Vec<u8> = if let Some(s) = explicit {
        s.to_vec()
    } else {
        match std::env::var_os("XENUS_PLUGIN_PATH") {
            Some(v) if !v.is_empty() => v.as_bytes().to_vec(),
            _ => match std::env::var_os("HOME") {
                Some(h) if !h.is_empty() => {
                    let mut v = h.as_bytes().to_vec();
                    v.extend_from_slice(
                        b"/.local/share/xenus/plugins:/usr/local/lib/xenus/plugins:/usr/lib/xenus/plugins",
                    );
                    v
                }
                _ => b"/usr/local/lib/xenus/plugins:/usr/lib/xenus/plugins".to_vec(),
            },
        }
    };

    m.search_path = CString::new(chosen).unwrap_or_default();
    m.clear();
    m.initialized = true;
    logf(
        LOG_DEBUG,
        format_args!("plugins: search path {}", m.search_path.to_string_lossy()),
    );
    OK
}

#[no_mangle]
pub extern "C" fn xenus_plugins_shutdown() {
    let m = mgr();
    if !m.initialized {
        return;
    }
    m.unload_all();
    m.clear();
    m.search_path = CString::default();
    m.initialized = false;
    logf(LOG_DEBUG, format_args!("plugins: manager shut down"));
}

#[no_mangle]
pub extern "C" fn xenus_plugins_unload_all() -> c_int {
    mgr().unload_all()
}

#[no_mangle]
pub extern "C" fn xenus_plugins_discover() -> c_int {
    let m = mgr();
    if !m.initialized {
        return ERR_STATE;
    }
    for e in m.entries.iter() {
        if e.in_use && (e.state == STATE_LOADED || e.state == STATE_RUNNING) {
            return ERR_STATE; // never drop a live plugin
        }
    }

    let mut found: Vec<String> = Vec::new();
    for dir in m.search_path.to_bytes().split(|b| *b == b':') {
        if dir.is_empty() || dir.len() >= PATH_LEN {
            continue;
        }
        let os = OsStr::from_bytes(dir);
        let rd = match std::fs::read_dir(std::path::Path::new(os)) {
            Ok(v) => v,
            Err(_) => continue,
        };
        for ent in rd.flatten() {
            let name = ent.file_name();
            let name = name.as_bytes();
            if name.len() < 4 || &name[name.len() - 3..] != b".so" {
                continue;
            }
            let mut full = Vec::with_capacity(dir.len() + 1 + name.len());
            full.extend_from_slice(dir);
            full.push(b'/');
            full.extend_from_slice(name);
            if full.len() >= PATH_LEN {
                continue;
            }
            let text = match String::from_utf8(full) {
                Ok(v) => v,
                Err(_) => continue,
            };
            if !found.iter().any(|f| f == &text) {
                found.push(text);
            }
            if found.len() >= MAX_PLUGINS {
                break;
            }
        }
        if found.len() >= MAX_PLUGINS {
            break;
        }
    }

    found.sort_unstable();

    m.clear();
    for path in found {
        let mut e = Box::new(Entry::empty());
        e.in_use = true;
        e.state = STATE_DISCOVERED;
        e.path = CString::new(path).unwrap_or_default();
        m.entries.push(e);
    }
    logf(
        LOG_INFO,
        format_args!("plugins: discovered {}", m.entries.len()),
    );
    OK
}

#[no_mangle]
pub extern "C" fn xenus_plugins_load(path: *const c_char) -> c_int {
    let m = mgr();
    if !m.initialized {
        return ERR_STATE;
    }
    if path.is_null() {
        return ERR_ARG;
    }
    let bytes = unsafe { CStr::from_ptr(path) }.to_bytes();
    if bytes.is_empty() {
        return ERR_ARG;
    }
    let cpath = CString::new(bytes.to_vec()).unwrap_or_default();
    if unsafe { access(cpath.as_ptr(), R_OK) } != 0 {
        return ERR_NOT_FOUND;
    }

    let key = match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => return ERR_ARG,
    };
    let (idx, slot) = m.find_path(&key);
    let idx = if idx < 0 {
        if slot < 0 && m.entries.len() >= MAX_PLUGINS {
            return ERR_FULL;
        }
        let mut e = Box::new(Entry::empty());
        e.in_use = true;
        e.state = STATE_DISCOVERED;
        e.path = CString::new(bytes.to_vec()).unwrap_or_default();
        m.entries.push(e);
        m.entries.len() - 1
    } else {
        idx as usize
    };

    m.load_index(idx)
}

#[no_mangle]
pub extern "C" fn xenus_plugins_load_all() -> c_int {
    let m = mgr();
    if !m.initialized {
        return ERR_STATE;
    }
    let mut ok = 0;
    let mut bad = 0;
    let mut i = 0;
    while i < m.entries.len() {
        if !m.entries[i].in_use || m.entries[i].state != STATE_DISCOVERED {
            i += 1;
            continue;
        }
        if m.load_index(i) == OK {
            ok += 1;
        } else {
            bad += 1;
        }
        i += 1;
    }
    logf(
        LOG_INFO,
        format_args!("plugins: {} started, {} failed", ok, bad),
    );
    OK
}

#[no_mangle]
pub extern "C" fn xenus_plugins_unload(name: *const c_char) -> c_int {
    let m = mgr();
    if !m.initialized {
        return ERR_STATE;
    }
    if name.is_null() {
        return ERR_ARG;
    }
    let want = unsafe { CStr::from_ptr(name) };
    if want.to_bytes().is_empty() {
        return ERR_ARG;
    }

    for i in 0..m.entries.len() {
        let e = &m.entries[i];
        if !e.in_use || e.name.as_bytes().is_empty() {
            continue;
        }
        if e.name.as_bytes() != want.to_bytes() {
            continue;
        }
        let state = e.state;
        if state == STATE_RUNNING || state == STATE_LOADED {
            m.drop_caps(i);
            if state == STATE_RUNNING {
                m.stop_entry(i);
                logf(
                    LOG_INFO,
                    format_args!("plugins: {} unloaded", want.to_string_lossy()),
                );
            } else {
                m.close_entry(i);
            }
            m.entries[i].state = STATE_UNLOADED;
            return OK;
        }
        return ERR_STATE;
    }
    ERR_NOT_FOUND
}

#[no_mangle]
pub extern "C" fn xenus_plugins_count() -> c_int {
    let m = mgr();
    m.entries.iter().filter(|e| e.in_use).count() as c_int
}

#[no_mangle]
pub extern "C" fn xenus_plugins_running() -> c_int {
    let m = mgr();
    m.entries
        .iter()
        .filter(|e| e.in_use && e.state == STATE_RUNNING)
        .count() as c_int
}

#[no_mangle]
pub extern "C" fn xenus_plugins_info(index: c_int) -> *const PluginInfo {
    let m = mgr();
    if index < 0 || index as usize >= m.entries.len() {
        return ptr::null();
    }
    let e = &m.entries[index as usize];
    if !e.in_use || e.name.as_bytes().is_empty() {
        return ptr::null();
    }
    &e.view as *const PluginInfo
}

#[no_mangle]
pub extern "C" fn xenus_plugins_state(index: c_int) -> c_int {
    let m = mgr();
    if index < 0 || index as usize >= m.entries.len() {
        return 0;
    }
    let e = &m.entries[index as usize];
    if !e.in_use { 0 } else { e.state }
}

#[no_mangle]
pub extern "C" fn xenus_plugins_error(index: c_int) -> *const c_char {
    let m = mgr();
    if index < 0 || index as usize >= m.entries.len() {
        return empty_cstr();
    }
    let e = &m.entries[index as usize];
    if !e.in_use {
        return empty_cstr();
    }
    e.error.as_ptr()
}

#[no_mangle]
pub extern "C" fn xenus_plugins_file(index: c_int) -> *const c_char {
    let m = mgr();
    if index < 0 || index as usize >= m.entries.len() {
        return empty_cstr();
    }
    let e = &m.entries[index as usize];
    if !e.in_use {
        return empty_cstr();
    }
    e.path.as_ptr()
}

#[no_mangle]
pub extern "C" fn xenus_plugins_search_path() -> *const c_char {
    mgr().search_path.as_ptr()
}

static EMPTY: [u8; 1] = [0];

fn empty_cstr() -> *const c_char {
    EMPTY.as_ptr() as *const c_char
}

#[no_mangle]
pub extern "C" fn xenus_plugin_state_name(state: c_int) -> *const c_char {
    static DISCOVERED: [u8; 11] = *b"discovered\0";
    static LOADED: [u8; 7] = *b"loaded\0";
    static RUNNING: [u8; 8] = *b"running\0";
    static FAILED: [u8; 7] = *b"failed\0";
    static UNLOADED: [u8; 9] = *b"unloaded\0";
    static UNKNOWN: [u8; 8] = *b"unknown\0";
    let s: &[u8] = match state {
        STATE_DISCOVERED => &DISCOVERED,
        STATE_LOADED => &LOADED,
        STATE_RUNNING => &RUNNING,
        STATE_FAILED => &FAILED,
        STATE_UNLOADED => &UNLOADED,
        _ => &UNKNOWN,
    };
    s.as_ptr() as *const c_char
}
