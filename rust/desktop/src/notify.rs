//! `org.freedesktop.Notifications` server over the D-Bus session bus.
//!
//! The implementation speaks the D-Bus wire protocol directly over the Unix
//! socket (no libdbus, no helper process).  It runs inside the shell event
//! loop: the poll set watches `notify_fd()` and calls `tick()` when readable.
//! Notifications are handed to the existing XENUS notification ring/UI.
//! Capabilities are limited to what is actually implemented ("body"), so
//! actions are never advertised falsely.

use core::ffi::{c_char, c_int, c_uint};
use std::io::{Read, Write};
use std::os::unix::io::AsRawFd;
use std::os::unix::net::UnixStream;
use std::sync::Mutex;
use std::time::Duration;

use crate::util;

const BUS_NAME: &str = "org.freedesktop.Notifications";
const BUS_PATH: &str = "/org/freedesktop/Notifications";
const IFACE: &str = "org.freedesktop.Notifications";

const MSG_METHOD_CALL: u8 = 1;
const MSG_METHOD_RETURN: u8 = 2;
const MSG_ERROR: u8 = 3;
const MSG_SIGNAL: u8 = 4;

const HDR_PATH: u8 = 1;
const HDR_INTERFACE: u8 = 2;
const HDR_MEMBER: u8 = 3;
const HDR_ERROR_NAME: u8 = 4;
const HDR_REPLY_SERIAL: u8 = 5;
const HDR_DESTINATION: u8 = 6;
const HDR_SENDER: u8 = 7;
const HDR_SIGNATURE: u8 = 8;

struct NotifyState {
    stream: Option<UnixStream>,
    fd: c_int,
    serial: u32,
    inbuf: Vec<u8>,
    available: bool,
    next_id: u32,
    expiry: Vec<(u32, u64)>,
    error: String,
}

static STATE: Mutex<NotifyState> = Mutex::new(NotifyState {
    stream: None,
    fd: -1,
    serial: 1,
    inbuf: Vec::new(),
    available: false,
    next_id: 1,
    expiry: Vec::new(),
    error: String::new(),
});

extern "C" {
    fn getuid() -> c_uint;
    fn xenus_notify(title: *const c_char, body: *const c_char) -> c_int;
}

#[derive(Default)]
struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    fn align(&mut self, n: usize) {
        while self.buf.len() % n != 0 {
            self.buf.push(0);
        }
    }
    fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }
    fn u32(&mut self, v: u32) {
        self.align(4);
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    fn i32(&mut self, v: i32) {
        self.align(4);
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    fn string(&mut self, value: &str) {
        self.align(4);
        self.u32(value.len() as u32);
        self.buf.extend_from_slice(value.as_bytes());
        self.buf.push(0);
    }
    fn signature(&mut self, sig: &str) {
        self.align(1);
        self.u8(sig.len() as u8);
        self.buf.extend_from_slice(sig.as_bytes());
        self.buf.push(0);
    }
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8], pos: usize) -> Self {
        Self { data, pos }
    }
    fn align(&mut self, n: usize) {
        while self.pos % n != 0 && self.pos < self.data.len() {
            self.pos += 1;
        }
    }
    fn u8(&mut self) -> Option<u8> {
        let v = *self.data.get(self.pos)?;
        self.pos += 1;
        Some(v)
    }
    fn u32(&mut self) -> Option<u32> {
        self.align(4);
        let end = self.pos.checked_add(4)?;
        let bytes: [u8; 4] = self.data.get(self.pos..end)?.try_into().ok()?;
        self.pos = end;
        Some(u32::from_le_bytes(bytes))
    }
    fn i32(&mut self) -> Option<i32> {
        self.u32().map(|v| v as i32)
    }
    fn string(&mut self) -> Option<String> {
        self.align(4);
        let len = self.u32()? as usize;
        if len > 1_048_576 {
            return None;
        }
        let end = self.pos.checked_add(len)?;
        let bytes = self.data.get(self.pos..end)?;
        self.pos = end;
        // Trailing NUL.
        if self.data.get(self.pos) == Some(&0) {
            self.pos += 1;
        }
        Some(String::from_utf8_lossy(bytes).into_owned())
    }
    fn signature(&mut self) -> Option<String> {
        let len = self.u8()? as usize;
        if len == 0 || len > 255 {
            return None;
        }
        let end = self.pos.checked_add(len)?;
        let bytes = self.data.get(self.pos..end)?;
        self.pos = end;
        if self.data.get(self.pos) == Some(&0) {
            self.pos += 1;
        }
        Some(String::from_utf8_lossy(bytes).into_owned())
    }
    fn skip(&mut self, n: usize) -> Option<()> {
        let end = self.pos.checked_add(n)?;
        if end > self.data.len() {
            return None;
        }
        self.pos = end;
        Some(())
    }
}

fn encode_header_fields(fields: &[(u8, &str)]) -> Vec<u8> {
    let mut w = Writer::default();
    for (code, value) in fields {
        w.align(8);
        w.u8(*code);
        let sig = if *code == HDR_SIGNATURE { "g" } else if *code == HDR_REPLY_SERIAL { "u" } else { "s" };
        w.signature(sig);
        match sig {
            "u" => {
                w.align(4);
                w.u32(value.parse().unwrap_or(0));
            }
            "g" => w.signature(value),
            _ => w.string(value),
        }
    }
    w.buf
}

fn build_message(
    typ: u8,
    serial: u32,
    fields: &[(u8, &str)],
    body: &[u8],
) -> Vec<u8> {
    let mut w = Writer::default();
    w.u8(b'l');
    w.u8(typ);
    w.u8(0);
    w.u8(1);
    w.u32(body.len() as u32);
    w.u32(serial);
    let fields_start = w.buf.len() + 4;
    w.u32(0); // array length placeholder
    let encoded = encode_header_fields(fields);
    w.buf.extend_from_slice(&encoded);
    let fields_len = (w.buf.len() - fields_start) as u32;
    w.buf[fields_start - 4..fields_start].copy_from_slice(&fields_len.to_le_bytes());
    w.align(8);
    w.buf.extend_from_slice(body);
    w.buf
}

fn encode_string_array(values: &[&str]) -> Vec<u8> {
    let mut elements = Writer::default();
    for value in values {
        elements.string(value);
    }
    let mut w = Writer::default();
    w.u32(elements.buf.len() as u32);
    w.align(4);
    w.buf.extend_from_slice(&elements.buf);
    w.buf
}

fn send_raw(stream: &mut UnixStream, bytes: &[u8]) -> bool {
    stream.write_all(bytes).is_ok()
}

fn read_line(stream: &mut UnixStream) -> Option<String> {
    let mut out = Vec::new();
    let mut byte = [0u8; 1];
    for _ in 0..1024 {
        match stream.read(&mut byte) {
            Ok(0) => return None,
            Ok(_) => {
                if byte[0] == b'\n' {
                    if out.last() == Some(&b'\r') {
                        out.pop();
                    }
                    return String::from_utf8(out).ok();
                }
                out.push(byte[0]);
            }
            Err(_) => return None,
        }
    }
    None
}

fn connect_bus() -> Result<UnixStream, String> {
    let address = std::env::var("DBUS_SESSION_BUS_ADDRESS").ok();
    let mut path: Option<String> = None;
    if let Some(addr) = address {
        for part in addr.split(';') {
            if !part.starts_with("unix:") {
                continue;
            }
            for kv in part[5..].split(',') {
                if let Some(value) = kv.strip_prefix("path=") {
                    path = Some(value.to_string());
                }
            }
        }
    }
    if path.is_none() {
        if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR") {
            let candidate = std::path::Path::new(&runtime).join("bus");
            if candidate.exists() {
                path = Some(candidate.display().to_string());
            }
        }
    }
    let path = path.ok_or_else(|| "no D-Bus session bus address".to_string())?;
    let stream = UnixStream::connect(&path).map_err(|e| format!("cannot connect to D-Bus: {e}"))?;
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .ok();
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .ok();
    Ok(stream)
}

fn authenticate(stream: &mut UnixStream) -> Result<(), String> {
    let uid = unsafe { getuid() };
    let hex: String = format!("{uid:x}");
    stream
        .write_all(format!("\0AUTH EXTERNAL {hex}\r\n").as_bytes())
        .map_err(|e| e.to_string())?;
    let line = read_line(stream).ok_or_else(|| "D-Bus authentication failed".to_string())?;
    if !line.starts_with("OK ") {
        return Err(format!("D-Bus authentication rejected: {}", line.chars().take(80).collect::<String>()));
    }
    stream
        .write_all(b"BEGIN\r\n")
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn next_serial(serial: &mut u32) -> u32 {
    let value = *serial;
    *serial = serial.wrapping_add(1).max(1);
    value
}

fn call_blocking(
    stream: &mut UnixStream,
    serial: u32,
    path: &str,
    dest: &str,
    iface: &str,
    member: &str,
    body: &[u8],
    signature: &str,
) -> Result<(Vec<u8>, Vec<u8>), String> {
    let fields = [
        (HDR_PATH, path),
        (HDR_INTERFACE, iface),
        (HDR_MEMBER, member),
        (HDR_DESTINATION, dest),
        (HDR_SIGNATURE, signature),
    ];
    let msg = build_message(MSG_METHOD_CALL, serial, &fields, body);
    stream.write_all(&msg).map_err(|e| e.to_string())?;

    loop {
        let mut head = [0u8; 16];
        stream.read_exact(&mut head).map_err(|e| e.to_string())?;
        if head[0] != b'l' {
            return Err("unsupported D-Bus byte order".into());
        }
        let body_len = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        let _msg_serial = u32::from_le_bytes([head[8], head[9], head[10], head[11]]);
        let fields_len = u32::from_le_bytes([head[12], head[13], head[14], head[15]]) as usize;
        let mut rest = vec![0u8; fields_len + 7 + body_len];
        stream.read_exact(&mut rest).map_err(|e| e.to_string())?;
        let mut full = Vec::with_capacity(16 + rest.len());
        full.extend_from_slice(&head);
        full.extend_from_slice(&rest);
        let mut reader = Reader::new(&full, 16);
        let mut reply_serial = None;
        for _ in 0..64 {
            reader.align(8);
            if reader.pos >= 16 + fields_len {
                break;
            }
            let Some(code) = reader.u8() else { break };
            let Some(_sig) = reader.signature() else { break };
            match code {
                HDR_REPLY_SERIAL => reply_serial = reader.u32(),
                HDR_SIGNATURE => {
                    let _ = reader.signature();
                }
                _ => {
                    let _ = reader.string();
                }
            }
        }
        let body_start = ((16 + fields_len + 7) / 8) * 8;
        let body = full
            .get(body_start..body_start + body_len)
            .unwrap_or(&[])
            .to_vec();
        if reply_serial == Some(serial) {
            return Ok((full, body));
        }
    }
}

fn setup() -> Result<(UnixStream, bool), String> {
    let mut stream = connect_bus()?;
    authenticate(&mut stream)?;
    let mut state_serial = 1u32;
    let _ = call_blocking(
        &mut stream,
        state_serial,
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "org.freedesktop.DBus",
        "Hello",
        &[],
        "",
    )?;
    state_serial += 1;

    let mut body = Writer::default();
    body.string(BUS_NAME);
    body.u32(0); // flags: no replacement, no queue override
    let (_, reply) = call_blocking(
        &mut stream,
        state_serial,
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "org.freedesktop.DBus",
        "RequestName",
        &body.buf,
        "su",
    )?;
    let mut reader = Reader::new(&reply, 0);
    let result = reader.u32().unwrap_or(0);
    // 1 = primary owner, 4 = already owner.  Anything else means another
    // notification server is in charge.
    let owned = result == 1 || result == 4;
    if !owned {
        let mut rel = Writer::default();
        rel.string(BUS_NAME);
        let _ = call_blocking(
            &mut stream,
            state_serial + 1,
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "org.freedesktop.DBus",
            "ReleaseName",
            &rel.buf,
            "s",
        );
    }
    Ok((stream, owned))
}

fn truncate(value: &str, max: usize) -> String {
    value.chars().take(max).collect()
}

fn emit_signal(stream: &mut UnixStream, serial: u32, member: &str, body: &[u8]) -> bool {
    let fields = [
        (HDR_PATH, BUS_PATH),
        (HDR_INTERFACE, IFACE),
        (HDR_MEMBER, member),
        (HDR_SIGNATURE, "uu"),
    ];
    let msg = build_message(MSG_SIGNAL, serial, &fields, body);
    stream.write_all(&msg).is_ok()
}

fn method_return(stream: &mut UnixStream, serial: u32, reply_to: u32, dest: &str, sig: &str, body: &[u8]) {
    let serial_field = reply_to.to_string();
    let fields = [
        (HDR_REPLY_SERIAL, serial_field.as_str()),
        (HDR_DESTINATION, dest),
        (HDR_SIGNATURE, sig),
    ];
    let msg = build_message(MSG_METHOD_RETURN, serial, &fields, body);
    let _ = stream.write_all(&msg);
}

fn method_error(stream: &mut UnixStream, serial: u32, reply_to: u32, dest: &str, name: &str, text: &str) {
    let serial_field = reply_to.to_string();
    let fields = [
        (HDR_REPLY_SERIAL, serial_field.as_str()),
        (HDR_DESTINATION, dest),
        (HDR_ERROR_NAME, name),
        (HDR_SIGNATURE, "s"),
    ];
    let mut body = Writer::default();
    body.string(text);
    let msg = build_message(MSG_ERROR, serial, &fields, &body.buf);
    let _ = stream.write_all(&msg);
}

fn handle_method(state: &mut NotifyState, msg: &[u8], body_start: usize, body_len: usize) {
    let mut header = Reader::new(msg, 16);
    let fields_len = u32::from_le_bytes([
        msg[12], msg[13], msg[14], msg[15],
    ]) as usize;
    let mut member = String::new();
    let mut iface = String::new();
    let mut path = String::new();
    let mut sender = String::new();
    let mut signature = String::new();
    for _ in 0..64 {
        header.align(8);
        if header.pos >= 16 + fields_len {
            break;
        }
        let Some(code) = header.u8() else { break };
        let Some(sig) = header.signature() else { break };
        let value = match sig.as_str() {
            "g" => header.signature().unwrap_or_default(),
            "u" => header.u32().unwrap_or(0).to_string(),
            _ => header.string().unwrap_or_default(),
        };
        match code {
            HDR_MEMBER => member = value,
            HDR_INTERFACE => iface = value,
            HDR_PATH => path = value,
            HDR_SENDER => sender = value,
            HDR_SIGNATURE => signature = value,
            _ => {}
        }
    }
    let _ = path;
    let body = msg.get(body_start..body_start + body_len).unwrap_or(&[]);
    if iface != IFACE {
        return;
    }
    let Some(stream) = state.stream.as_mut() else {
        return;
    };
    match member.as_str() {
        "GetCapabilities" => {
            let caps = encode_string_array(&["body"]);
            let serial = next_serial(&mut state.serial);
            let reply_to = u32::from_le_bytes([
                msg[8], msg[9], msg[10], msg[11],
            ]);
            method_return(stream, serial, reply_to, &sender, "as", &caps);
        }
        "GetServerInformation" => {
            let mut w = Writer::default();
            w.string("XENUS");
            w.string("xenus");
            w.string("1.0");
            w.string("1.2");
            let serial = next_serial(&mut state.serial);
            let reply_to = u32::from_le_bytes([
                msg[8], msg[9], msg[10], msg[11],
            ]);
            method_return(stream, serial, reply_to, &sender, "ssss", &w.buf);
        }
        "Notify" => {
            let mut reader = Reader::new(body, 0);
            let _app_name = reader.string().unwrap_or_default();
            let replaces_id = reader.u32().unwrap_or(0);
            let _icon = reader.string().unwrap_or_default();
            let summary = reader.string().unwrap_or_default();
            let text = reader.string().unwrap_or_default();
            let actions_len = reader.u32().unwrap_or(0) as usize;
            let _ = reader.align(4);
            let _ = reader.skip(actions_len);
            let hints_len = reader.u32().unwrap_or(0) as usize;
            reader.align(8);
            let _ = reader.skip(hints_len);
            let expire = reader.i32().unwrap_or(0);
            let id = if replaces_id != 0 {
                replaces_id
            } else {
                let id = state.next_id.max(1);
                state.next_id = state.next_id.wrapping_add(1);
                if state.next_id == 0 {
                    state.next_id = 1;
                }
                id
            };
            let title = truncate(&summary, 63);
            let body_text = truncate(&text, 191);
            let title_c = std::ffi::CString::new(title).unwrap_or_default();
            let body_c = std::ffi::CString::new(body_text).unwrap_or_default();
            unsafe {
                xenus_notify(title_c.as_ptr(), body_c.as_ptr());
            }
            if expire > 0 {
                let at = util::now_ms() + expire as u64;
                if let Some(entry) = state.expiry.iter_mut().find(|(eid, _)| *eid == id) {
                    entry.1 = at;
                } else if state.expiry.len() < 128 {
                    state.expiry.push((id, at));
                }
            } else {
                state.expiry.retain(|(eid, _)| *eid != id);
            }
            let mut w = Writer::default();
            w.u32(id);
            let serial = next_serial(&mut state.serial);
            let reply_to = u32::from_le_bytes([
                msg[8], msg[9], msg[10], msg[11],
            ]);
            method_return(stream, serial, reply_to, &sender, "u", &w.buf);
        }
        "CloseNotification" => {
            let mut reader = Reader::new(body, 0);
            let id = reader.u32().unwrap_or(0);
            state.expiry.retain(|(eid, _)| *eid != id);
            let mut w = Writer::default();
            w.u32(id);
            w.u32(3); // closed by CloseNotification
            let serial = next_serial(&mut state.serial);
            let _ = emit_signal(stream, serial, "NotificationClosed", &w.buf);
            let serial = next_serial(&mut state.serial);
            let reply_to = u32::from_le_bytes([
                msg[8], msg[9], msg[10], msg[11],
            ]);
            method_return(stream, serial, reply_to, &sender, "", &[]);
        }
        _ => {
            let serial = next_serial(&mut state.serial);
            let reply_to = u32::from_le_bytes([
                msg[8], msg[9], msg[10], msg[11],
            ]);
            method_error(
                stream,
                serial,
                reply_to,
                &sender,
                "org.freedesktop.DBus.Error.UnknownMethod",
                "method not implemented",
            );
        }
    }
}

fn process_buffer(state: &mut NotifyState) {
    loop {
        if state.inbuf.len() < 16 {
            return;
        }
        if state.inbuf[0] != b'l' {
            state.error = "unsupported D-Bus byte order".into();
            state.available = false;
            return;
        }
        let body_len = u32::from_le_bytes([
            state.inbuf[4],
            state.inbuf[5],
            state.inbuf[6],
            state.inbuf[7],
        ]) as usize;
        let fields_len = u32::from_le_bytes([
            state.inbuf[12],
            state.inbuf[13],
            state.inbuf[14],
            state.inbuf[15],
        ]) as usize;
        if body_len > 8 * 1024 * 1024 || fields_len > 64 * 1024 {
            state.error = "D-Bus message too large".into();
            state.inbuf.clear();
            return;
        }
        let header_end = ((16 + fields_len + 7) / 8) * 8;
        let total = header_end + body_len;
        if state.inbuf.len() < total {
            return;
        }
        let msg = state.inbuf[..total].to_vec();
        state.inbuf.drain(..total);
        let typ = msg[1];
        if typ == MSG_METHOD_CALL {
            handle_method(state, &msg, header_end, body_len);
        }
    }
}

pub fn init() -> bool {
    let mut state = STATE.lock().unwrap();
    if state.available {
        return true;
    }
    match setup() {
        Ok((stream, owned)) => {
            if !owned {
                state.error = "another notification server owns org.freedesktop.Notifications".into();
                return false;
            }
            if stream.set_nonblocking(true).is_err() {
                state.error = "cannot configure D-Bus socket".into();
                return false;
            }
            state.fd = stream.as_raw_fd();
            state.stream = Some(stream);
            state.serial = 4;
            state.available = true;
            state.inbuf.clear();
            state.expiry.clear();
            state.error.clear();
            true
        }
        Err(e) => {
            state.error = e;
            false
        }
    }
}

pub fn fd() -> c_int {
    STATE.lock().map(|s| s.fd).unwrap_or(-1)
}

pub fn available() -> bool {
    STATE.lock().map(|s| s.available).unwrap_or(false)
}

pub fn tick() {
    let mut state = match STATE.lock() {
        Ok(s) => s,
        Err(_) => return,
    };
    if !state.available {
        return;
    }
    let Some(stream) = state.stream.as_mut() else {
        return;
    };
    let mut buf = [0u8; 16 * 1024];
    match stream.read(&mut buf) {
        Ok(0) => {
            state.available = false;
            state.fd = -1;
            state.stream = None;
            return;
        }
        Ok(n) => {
            if state.inbuf.len() + n > 1024 * 1024 {
                state.inbuf.clear();
            }
            state.inbuf.extend_from_slice(&buf[..n]);
            process_buffer(&mut state);
        }
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
        Err(_) => {
            state.available = false;
            state.fd = -1;
            state.stream = None;
            return;
        }
    }

    // Expire notifications for which the client asked for a timeout.
    if !state.expiry.is_empty() {
        let now = util::now_ms();
        let expired: Vec<u32> = state
            .expiry
            .iter()
            .filter(|(_, at)| *at <= now)
            .map(|(id, _)| *id)
            .collect();
        for id in expired {
            state.expiry.retain(|(eid, _)| *eid != id);
            let mut body = Writer::default();
            body.u32(id);
            body.u32(1); // expired
            let serial = next_serial(&mut state.serial);
            if let Some(stream) = state.stream.as_mut() {
                let _ = emit_signal(stream, serial, "NotificationClosed", &body.buf);
            }
        }
    }
}

pub fn shutdown() {
    let mut state = STATE.lock().unwrap();
    state.available = false;
    state.fd = -1;
    state.stream = None;
    state.inbuf.clear();
    state.expiry.clear();
}

pub fn error() -> String {
    STATE.lock().map(|s| s.error.clone()).unwrap_or_default()
}

// ---------------------------------------------------------------- C ABI --

#[no_mangle]
pub extern "C" fn xenus_desktop_notify_init() -> c_int {
    if init() {
        1
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn xenus_desktop_notify_fd() -> c_int {
    fd()
}

#[no_mangle]
pub extern "C" fn xenus_desktop_notify_tick() {
    tick();
}

#[no_mangle]
pub extern "C" fn xenus_desktop_notify_available() -> c_int {
    if available() {
        1
    } else {
        0
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_notify_error(out: *mut c_char, out_size: usize) {
    if out.is_null() || out_size == 0 {
        return;
    }
    let text = error();
    util::copy_cstr(
        core::slice::from_raw_parts_mut(out as *mut u8, out_size),
        text.as_bytes(),
    );
}

#[no_mangle]
pub extern "C" fn xenus_desktop_notify_shutdown() {
    shutdown();
}

#[no_mangle]
pub extern "C" fn xenus_desktop_notify_now_ms() -> u64 {
    util::now_ms()
}
