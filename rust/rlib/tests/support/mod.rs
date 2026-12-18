#![allow(dead_code)]

use std::fs;
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use xenus_rlib::connection::Display;

static NEXT_DISPLAY: AtomicU64 = AtomicU64::new(0);
static NEXT_PATH: AtomicU64 = AtomicU64::new(0);

pub fn unique_work_path(label: &str) -> PathBuf {
    let n = NEXT_PATH.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "xenus-rlib-{}-{}-{label}",
        std::process::id(),
        n
    ))
}

pub fn alloc_display(base: u16) -> Display {
    let pid = std::process::id() as u64;
    loop {
        let n = NEXT_DISPLAY.fetch_add(1, Ordering::Relaxed);
        let number = u32::from(base) + ((pid * 13 + n * 7) % 20000) as u32;
        if number > u32::from(u16::MAX) {
            continue;
        }
        let display = Display {
            number: number as u16,
            screen: 0,
        };
        let lock = PathBuf::from(format!("/tmp/.X{}-lock", display.number));
        if !display.socket_path().exists() && !lock.exists() {
            return display;
        }
    }
}

pub struct MockHandle {
    pub display: Display,
    path: Option<PathBuf>,
    join: Option<JoinHandle<()>>,
}

impl MockHandle {
    pub fn finish(mut self) {
        if let Some(handle) = self.join.take() {
            handle.join().expect("mock server thread panicked");
        }
    }
}

impl Drop for MockHandle {
    fn drop(&mut self) {
        if let Some(path) = self.path.take() {
            let _ = fs::remove_file(path);
        }
    }
}

fn ensure_x11_socket_dir() {
    let dir = Path::new("/tmp/.X11-unix");
    if dir.is_dir() {
        return;
    }
    match fs::read_link(dir) {
        Ok(target) => {
            let target = if target.is_absolute() {
                target
            } else {
                Path::new("/tmp").join(target)
            };
            fs::create_dir_all(&target).expect("create symlinked X11 socket directory");
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir_all(dir).expect("create X11 socket directory");
        }
        Err(err) => panic!("inspect /tmp/.X11-unix: {err}"),
    }
}

pub fn spawn_mock_server<F>(f: F) -> MockHandle
where
    F: FnOnce(UnixStream) + Send + 'static,
{
    let display = alloc_display(10000);
    let path = display.socket_path();
    ensure_x11_socket_dir();
    let _ = fs::remove_file(&path);
    let listener = UnixListener::bind(&path).expect("bind mock X11 socket");
    let handle = thread::spawn(move || {
        let (stream, _) = listener.accept().expect("accept mock client");
        f(stream);
    });
    MockHandle {
        display,
        path: Some(path),
        join: Some(handle),
    }
}

#[cfg(target_os = "linux")]
pub fn spawn_abstract_mock_server<F>(f: F) -> MockHandle
where
    F: FnOnce(UnixStream) + Send + 'static,
{
    use std::os::linux::net::SocketAddrExt;
    use std::os::unix::net::SocketAddr;

    for _ in 0..32 {
        let display = alloc_display(32000);
        let addr = SocketAddr::from_abstract_name(display.abstract_socket_name())
            .expect("abstract socket address");
        if let Ok(listener) = UnixListener::bind_addr(&addr) {
            let handle = thread::spawn(move || {
                let (stream, _) = listener.accept().expect("accept mock client");
                f(stream);
            });
            return MockHandle {
                display,
                path: None,
                join: Some(handle),
            };
        }
    }
    panic!("could not bind abstract mock X11 socket");
}

#[derive(Debug)]
pub struct SetupRequest {
    pub raw: Vec<u8>,
    pub byte_order: u8,
    pub major: u16,
    pub minor: u16,
    pub auth_name: Vec<u8>,
    pub auth_data: Vec<u8>,
}

pub fn read_client_setup(stream: &mut UnixStream) -> SetupRequest {
    let mut head = [0u8; 12];
    stream.read_exact(&mut head).expect("read setup header");
    let byte_order = head[0];
    let major = u16::from_le_bytes([head[2], head[3]]);
    let minor = u16::from_le_bytes([head[4], head[5]]);
    let name_len = usize::from(u16::from_le_bytes([head[6], head[7]]));
    let data_len = usize::from(u16::from_le_bytes([head[8], head[9]]));
    let name_padded = (name_len + 3) & !3;
    let data_padded = (data_len + 3) & !3;

    let mut body = vec![0u8; name_padded + data_padded];
    stream.read_exact(&mut body).expect("read setup auth body");
    let mut raw = head.to_vec();
    raw.extend_from_slice(&body);
    SetupRequest {
        raw,
        byte_order,
        major,
        minor,
        auth_name: body[..name_len].to_vec(),
        auth_data: body[name_padded..name_padded + data_len].to_vec(),
    }
}

pub fn read_request(stream: &mut UnixStream) -> Vec<u8> {
    let mut header = [0u8; 4];
    stream.read_exact(&mut header).expect("read request header");
    let length_field = u16::from_le_bytes([header[2], header[3]]);
    let (total_words, mut raw) = if length_field == 0 {
        let mut ext = [0u8; 4];
        stream.read_exact(&mut ext).expect("read extended request length");
        let words = u32::from_le_bytes(ext);
        let mut raw = header.to_vec();
        raw.extend_from_slice(&ext);
        (words, raw)
    } else {
        (u32::from(length_field), header.to_vec())
    };
    if length_field == 0 {
        assert!(total_words >= 2, "extended request must contain at least two words");
    } else {
        assert!(total_words >= 1, "request must contain at least one word");
    }
    let total_bytes = usize::try_from(total_words).unwrap() * 4;
    let mut rest = vec![0u8; total_bytes - raw.len()];
    stream.read_exact(&mut rest).expect("read request body");
    raw.extend_from_slice(&rest);
    raw
}

pub fn write_chunked(stream: &mut UnixStream, bytes: &[u8], chunk: usize, delay: Duration) {
    for part in bytes.chunks(chunk) {
        stream.write_all(part).expect("write mock bytes");
        if !delay.is_zero() {
            thread::sleep(delay);
        }
    }
}

pub fn setup_success(max_request_length: u16, root: u32, width: u16, height: u16) -> Vec<u8> {
    let mut data = Vec::new();
    push_u32(&mut data, 0x1234_5678);
    push_u32(&mut data, 0x0040_0000);
    push_u32(&mut data, 0x003f_ffff);
    push_u32(&mut data, 1024);
    push_u16(&mut data, 5);
    push_u16(&mut data, max_request_length);
    data.extend_from_slice(&[1, 1, 0, 0, 32, 32, 8, 255]);
    push_u32(&mut data, 0);

    data.extend_from_slice(b"MockX");
    data.extend_from_slice(&[0, 0, 0]);
    data.extend_from_slice(&[24, 32, 32, 0]);
    push_u32(&mut data, 0);

    push_u32(&mut data, root);
    push_u32(&mut data, 0x20);
    push_u32(&mut data, 0x00ff_ffff);
    push_u32(&mut data, 0);
    push_u32(&mut data, 0x1f);
    push_u16(&mut data, width);
    push_u16(&mut data, height);
    push_u16(&mut data, 271);
    push_u16(&mut data, 203);
    push_u16(&mut data, 1);
    push_u16(&mut data, 1);
    push_u32(&mut data, 0x21);
    data.extend_from_slice(&[0, 0, 24, 1]);
    data.extend_from_slice(&[24, 0]);
    push_u16(&mut data, 1);
    push_u32(&mut data, 0);
    push_u32(&mut data, 0x21);
    data.extend_from_slice(&[4, 8]);
    push_u16(&mut data, 256);
    push_u32(&mut data, 0x00ff_0000);
    push_u32(&mut data, 0x0000_ff00);
    push_u32(&mut data, 0x0000_00ff);
    push_u32(&mut data, 0);

    let mut packet = Vec::new();
    packet.extend_from_slice(&[1, 0]);
    push_u16(&mut packet, 11);
    push_u16(&mut packet, 0);
    push_u16(&mut packet, (data.len() / 4) as u16);
    packet.extend_from_slice(&data);
    packet
}

pub fn setup_failure(status: u8, reason: &str) -> Vec<u8> {
    assert!(reason.len() <= 255);
    let mut payload = reason.as_bytes().to_vec();
    while payload.len() % 4 != 0 {
        payload.push(0);
    }
    let mut packet = vec![status, reason.len() as u8];
    push_u16(&mut packet, 11);
    push_u16(&mut packet, 0);
    push_u16(&mut packet, (payload.len() / 4) as u16);
    packet.extend_from_slice(&payload);
    packet
}

pub fn query_extension_reply(sequence: u16, present: bool, major_opcode: u8) -> Vec<u8> {
    let mut packet = vec![0u8; 32];
    packet[0] = 1;
    packet[2..4].copy_from_slice(&sequence.to_le_bytes());
    packet[8] = u8::from(present);
    packet[9] = major_opcode;
    packet
}

pub fn big_requests_enable_reply(sequence: u16, maximum_request_length: u32) -> Vec<u8> {
    let mut packet = vec![0u8; 32];
    packet[0] = 1;
    packet[2..4].copy_from_slice(&sequence.to_le_bytes());
    packet[8..12].copy_from_slice(&maximum_request_length.to_le_bytes());
    packet
}

pub fn simple_reply(sequence: u16, data_byte: u8) -> Vec<u8> {
    let mut packet = vec![0u8; 32];
    packet[0] = 1;
    packet[1] = data_byte;
    packet[2..4].copy_from_slice(&sequence.to_le_bytes());
    packet
}

pub fn server_error(
    sequence: u16,
    code: u8,
    resource_id: u32,
    minor_opcode: u16,
    major_opcode: u8,
) -> Vec<u8> {
    let mut packet = vec![0u8; 32];
    packet[0] = 0;
    packet[1] = code;
    packet[2..4].copy_from_slice(&sequence.to_le_bytes());
    packet[4..8].copy_from_slice(&resource_id.to_le_bytes());
    packet[8..10].copy_from_slice(&minor_opcode.to_le_bytes());
    packet[10] = major_opcode;
    packet
}

pub fn event_packet(base_type: u8, sequence: u16) -> Vec<u8> {
    let mut packet = vec![0u8; 32];
    packet[0] = base_type;
    packet[2..4].copy_from_slice(&sequence.to_le_bytes());
    packet
}

pub fn write_xauthority_file(
    path: &Path,
    family: u16,
    address: &[u8],
    number: &[u8],
    name: &[u8],
    data: &[u8],
) {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&family.to_be_bytes());
    for field in [address, number, name, data] {
        bytes.extend_from_slice(&(field.len() as u16).to_be_bytes());
        bytes.extend_from_slice(field);
    }
    fs::write(path, bytes).expect("write Xauthority test file");
}

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}
