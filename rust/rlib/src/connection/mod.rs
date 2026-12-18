//! Native X11 Unix-socket connection, setup handshake, and transport.

use std::collections::VecDeque;
use std::fmt;
use std::io;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, RawFd};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use crate::error::{DecodeError, EncodeError, ServerError};
use crate::resource::ConnectionId;
use crate::protocol::error::decode_error_packet;
use crate::protocol::event::decode_event;
use crate::protocol::reply::{
    decode_big_requests_enable_reply, decode_query_extension_reply, QueryExtensionReply,
};
use crate::protocol::request;
use crate::connection::transport::{BufferedIo, TransportError};

pub mod auth;
pub mod display;
pub mod setup;
mod transport;

pub use auth::{AuthError, AuthCookie, XAuthority};
pub use display::{Display, DisplayError};
pub use setup::{parse_setup_response, SetupError, SetupInfo};

/// Largest accepted runtime reply/event packet, including the 32-byte header.
pub const MAX_SERVER_PACKET_BYTES: usize = 16 * 1024 * 1024;
/// Maximum number of asynchronously queued packets held while awaiting a reply.
pub const MAX_QUEUED_PACKETS: usize = 4096;
/// Maximum aggregate bytes held in asynchronous reply/event/error queues.
pub const MAX_QUEUED_PACKET_BYTES: usize = 16 * 1024 * 1024;

const MAX_SETUP_RESPONSE_BYTES: usize = setup::MAX_SETUP_RESPONSE_BYTES;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthSource {
    Default,
    None,
    File(PathBuf),
}

impl Default for AuthSource {
    fn default() -> Self {
        Self::Default
    }
}

#[derive(Debug, Clone)]
pub struct ConnectionOptions {
    pub auth: AuthSource,
    pub read_timeout: Option<Duration>,
    pub write_timeout: Option<Duration>,
}

impl Default for ConnectionOptions {
    fn default() -> Self {
        Self {
            auth: AuthSource::Default,
            read_timeout: None,
            write_timeout: None,
        }
    }
}

#[derive(Debug)]
pub enum ConnectionError {
    Display(DisplayError),
    Auth(AuthError),
    Encode(EncodeError),
    Decode(DecodeError),
    Setup(SetupError),
    Io(io::Error),
    Connect { display: Display, source: io::Error },
    Timeout { operation: &'static str },
    Closed { needed: usize, available: usize },
    WriteZero,
    Protocol { reason: &'static str },
    Server(ServerError),
    InvalidRequest { reason: &'static str },
    RequestTooLarge { words: u32, max: u32 },
    ServerPacketTooLarge { bytes: usize },
    QueueLimitExceeded,
}

impl fmt::Display for ConnectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Display(err) => write!(f, "display error: {err}"),
            Self::Auth(err) => write!(f, "authentication error: {err}"),
            Self::Encode(err) => write!(f, "encode error: {err}"),
            Self::Decode(err) => write!(f, "decode error: {err}"),
            Self::Setup(err) => write!(f, "setup error: {err}"),
            Self::Io(err) => write!(f, "connection I/O error: {err}"),
            Self::Connect { display, source } => {
                write!(f, "failed to connect to display {display}: {source}")
            }
            Self::Timeout { operation } => {
                write!(f, "X11 {operation} timed out")
            }
            Self::Closed { needed, available } => write!(
                f,
                "X11 connection closed while reading packet: need {needed} bytes, have {available}"
            ),
            Self::WriteZero => f.write_str("X11 connection write returned zero bytes"),
            Self::Protocol { reason } => write!(f, "X11 protocol error: {reason}"),
            Self::Server(err) => write!(f, "X11 server error: {err}"),
            Self::InvalidRequest { reason } => write!(f, "invalid outgoing request: {reason}"),
            Self::RequestTooLarge { words, max } => {
                write!(f, "request is {words} words, maximum is {max}")
            }
            Self::ServerPacketTooLarge { bytes } => {
                write!(f, "server packet is {bytes} bytes, maximum is {MAX_SERVER_PACKET_BYTES}")
            }
            Self::QueueLimitExceeded => {
                f.write_str("asynchronous packet queue limit exceeded")
            }
        }
    }
}

impl std::error::Error for ConnectionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Display(err) => Some(err),
            Self::Auth(err) => Some(err),
            Self::Encode(err) => Some(err),
            Self::Decode(err) => Some(err),
            Self::Setup(err) => Some(err),
            Self::Io(err) => Some(err),
            Self::Connect { source, .. } => Some(source),
            _ => None,
        }
    }
}

impl From<DisplayError> for ConnectionError {
    fn from(err: DisplayError) -> Self {
        Self::Display(err)
    }
}

impl From<AuthError> for ConnectionError {
    fn from(err: AuthError) -> Self {
        Self::Auth(err)
    }
}

impl From<EncodeError> for ConnectionError {
    fn from(err: EncodeError) -> Self {
        Self::Encode(err)
    }
}

impl From<DecodeError> for ConnectionError {
    fn from(err: DecodeError) -> Self {
        Self::Decode(err)
    }
}

impl From<SetupError> for ConnectionError {
    fn from(err: SetupError) -> Self {
        Self::Setup(err)
    }
}

enum DeferredPacket {
    Error(ServerError),
    Reply(Vec<u8>),
    Event(Vec<u8>),
}

/// A connected and negotiated X11 transport.
pub struct Connection {
    id: ConnectionId,
    io: BufferedIo<UnixStream>,
    setup: SetupInfo,
    big_requests: bool,
    max_request_length: u32,
    next_sequence: u16,
    pending_replies: VecDeque<Vec<u8>>,
    events: VecDeque<Vec<u8>>,
    errors: VecDeque<ServerError>,
    queued_packets: usize,
    queued_bytes: usize,
    deferred_packet: Option<DeferredPacket>,
}

impl Connection {
    pub fn connect(display: &Display) -> Result<Self, ConnectionError> {
        Self::connect_with_options(display, ConnectionOptions::default())
    }

    pub fn connect_default() -> Result<Self, ConnectionError> {
        let display = Display::from_env()?;
        Self::connect(&display)
    }

    pub fn connect_with_options(
        display: &Display,
        options: ConnectionOptions,
    ) -> Result<Self, ConnectionError> {
        let authority = match &options.auth {
            AuthSource::Default => XAuthority::load_default()?,
            AuthSource::None => XAuthority::empty(),
            AuthSource::File(path) => XAuthority::from_file(path)?,
        };
        let cookie = authority.cookie_for_display(display);

        let stream = connect_unix_stream(display)?;
        stream
            .set_read_timeout(options.read_timeout)
            .map_err(ConnectionError::Io)?;
        stream
            .set_write_timeout(options.write_timeout)
            .map_err(ConnectionError::Io)?;

        let mut io = BufferedIo::new(stream);
        let setup_request = build_setup_request(cookie.as_ref());
        io.queue(&setup_request);
        io.flush().map_err(map_write_error)?;

        let setup_packet = read_setup_packet(&mut io)?;
        let setup = parse_setup_response(&setup_packet)?;

        let mut connection = Self {
            id: ConnectionId::new(),
            io,
            max_request_length: u32::from(setup.maximum_request_length),
            setup,
            big_requests: false,
            next_sequence: 1,
            pending_replies: VecDeque::new(),
            events: VecDeque::new(),
            errors: VecDeque::new(),
            queued_packets: 0,
            queued_bytes: 0,
            deferred_packet: None,
        };
        connection.negotiate_big_requests()?;
        Ok(connection)
    }

    pub fn setup(&self) -> &SetupInfo {
        &self.setup
    }

    /// Identity carried by every resource handle issued on this connection.
    pub fn id(&self) -> ConnectionId {
        self.id
    }

    /// Borrowed descriptor for readiness integration with `poll()`/`select()`.
    ///
    /// The connection retains ownership and closes the descriptor on drop.
    /// Callers must not close it or read/write it directly; they may only poll
    /// it for readiness, then call the non-blocking event APIs.
    pub fn fd(&self) -> RawFd {
        self.io.inner().as_raw_fd()
    }

    /// Lifetime-checked borrowed descriptor for Rust poll loops; it cannot be
    /// closed through the borrowed handle and expires with `&self`.
    pub fn as_fd(&self) -> BorrowedFd<'_> {
        self.io.inner().as_fd()
    }

    pub fn big_requests_enabled(&self) -> bool {
        self.big_requests
    }

    /// Negotiated maximum request length in 32-bit words (Dmax).
    pub fn max_request_length(&self) -> u32 {
        self.max_request_length
    }

    pub fn set_read_timeout(&mut self, timeout: Option<Duration>) -> Result<(), ConnectionError> {
        self.io
            .inner_mut()
            .set_read_timeout(timeout)
            .map_err(ConnectionError::Io)
    }

    pub fn set_write_timeout(&mut self, timeout: Option<Duration>) -> Result<(), ConnectionError> {
        self.io
            .inner_mut()
            .set_write_timeout(timeout)
            .map_err(ConnectionError::Io)
    }

    /// Validate and append one complete wire request to the output buffer.
    /// Returns the sequence number assigned to this request.
    pub fn queue_request(&mut self, request: &[u8]) -> Result<u16, ConnectionError> {
        self.validate_request(request)?;
        let sequence = self.next_sequence;
        self.next_sequence = self.next_sequence.wrapping_add(1);
        self.io.queue(request);
        Ok(sequence)
    }

    pub fn flush(&mut self) -> Result<(), ConnectionError> {
        self.io.flush().map_err(map_write_error)
    }

    /// Explicitly close the connection by dropping its owned stream.
    pub fn close(self) {}

    /// Alias for `close` from the disconnect side of the lifecycle.
    pub fn disconnect(self) {
        self.close();
    }

    pub fn send_request(&mut self, request: &[u8]) -> Result<u16, ConnectionError> {
        let sequence = self.queue_request(request)?;
        self.flush()?;
        Ok(sequence)
    }

    pub fn send_request_and_wait(&mut self, request: &[u8]) -> Result<Vec<u8>, ConnectionError> {
        let sequence = self.queue_request(request)?;
        self.flush()?;
        self.wait_for_reply(sequence)
    }

    /// Read until the reply (or matching error) for `sequence` arrives.
    /// Asynchronous events and errors for other sequences are queued.
    pub fn wait_for_reply(&mut self, sequence: u16) -> Result<Vec<u8>, ConnectionError> {
        if let Some(reply) = self.remove_pending_reply(sequence) {
            return Ok(reply);
        }
        if let Some(error) = self.remove_pending_error(sequence) {
            return Err(ConnectionError::Server(error));
        }

        loop {
            if let Some(deferred) = self.deferred_packet.take() {
                if let Some(reply) = self.route_deferred_for_reply(sequence, deferred)? {
                    return Ok(reply);
                }
                continue;
            }
            let packet = self.read_packet()?;
            let deferred = Self::classify_packet(packet)?;
            if let Some(reply) = self.route_deferred_for_reply(sequence, deferred)? {
                return Ok(reply);
            }
        }
    }

    pub fn take_event(&mut self) -> Option<Vec<u8>> {
        let packet = self.events.pop_front()?;
        self.queued_packets -= 1;
        self.queued_bytes -= packet.len();
        Some(packet)
    }

    pub fn take_error(&mut self) -> Option<ServerError> {
        let error = self.errors.pop_front()?;
        self.queued_packets -= 1;
        self.queued_bytes -= 32;
        Some(error)
    }

    pub fn pending_events(&self) -> usize {
        self.events.len()
    }

    pub fn pending_errors(&self) -> usize {
        self.errors.len()
    }

    /// Return the next asynchronous event without blocking, if one is already
    /// queued or immediately readable from the socket.
    pub fn poll_event(&mut self) -> Result<Option<Vec<u8>>, ConnectionError> {
        if let Some(event) = self.take_event() {
            return Ok(Some(event));
        }
        if let Some(deferred) = self.deferred_packet.take() {
            if let Some(event) = self.route_unsolicited_token(deferred)? {
                return Ok(Some(event));
            }
        }
        self.io
            .inner_mut()
            .set_nonblocking(true)
            .map_err(ConnectionError::Io)?;
        let result = self.poll_event_from_socket();
        let restore = self
            .io
            .inner_mut()
            .set_nonblocking(false)
            .map_err(ConnectionError::Io);
        match (result, restore) {
            (Err(err), _) => Err(err),
            (Ok(_), Err(err)) => Err(err),
            (Ok(value), Ok(())) => Ok(value),
        }
    }

    /// Block until the next asynchronous event arrives. Errors and replies
    /// for other requests are preserved in their queues.
    pub fn wait_event(&mut self) -> Result<Vec<u8>, ConnectionError> {
        if let Some(event) = self.take_event() {
            return Ok(event);
        }
        loop {
            if let Some(deferred) = self.deferred_packet.take() {
                if let Some(event) = self.route_unsolicited_token(deferred)? {
                    return Ok(event);
                }
                continue;
            }
            let packet = self.read_packet()?;
            if let Some(event) = self.route_unsolicited_packet(packet)? {
                return Ok(event);
            }
        }
    }

    fn poll_event_from_socket(&mut self) -> Result<Option<Vec<u8>>, ConnectionError> {
        for _ in 0..64 {
            match self.read_packet() {
                Ok(packet) => {
                    if let Some(event) = self.route_unsolicited_packet(packet)? {
                        return Ok(Some(event));
                    }
                }
                Err(ConnectionError::Timeout { .. }) => return Ok(None),
                Err(err) => return Err(err),
            }
        }
        Ok(None)
    }

    fn classify_packet(packet: Vec<u8>) -> Result<DeferredPacket, ConnectionError> {
        match packet[0] {
            0 => Ok(DeferredPacket::Error(decode_error_packet(&packet)?)),
            1 => Ok(DeferredPacket::Reply(packet)),
            _ => {
                decode_event(&packet)?;
                Ok(DeferredPacket::Event(packet))
            }
        }
    }

    fn route_deferred_for_reply(
        &mut self,
        target: u16,
        deferred: DeferredPacket,
    ) -> Result<Option<Vec<u8>>, ConnectionError> {
        match deferred {
            DeferredPacket::Error(error) => {
                if error.sequence == target {
                    return Err(ConnectionError::Server(error));
                }
                if let Err((err, error)) = self.push_error_recoverable(error) {
                    self.deferred_packet = Some(DeferredPacket::Error(error));
                    return Err(err);
                }
                Ok(None)
            }
            DeferredPacket::Reply(packet) => {
                if u16::from_le_bytes([packet[2], packet[3]]) == target {
                    return Ok(Some(packet));
                }
                if let Err((err, packet)) = self.push_pending_reply_recoverable(packet) {
                    self.deferred_packet = Some(DeferredPacket::Reply(packet));
                    return Err(err);
                }
                Ok(None)
            }
            DeferredPacket::Event(packet) => {
                if let Err((err, packet)) = self.push_event_recoverable(packet) {
                    self.deferred_packet = Some(DeferredPacket::Event(packet));
                    return Err(err);
                }
                Ok(None)
            }
        }
    }

    fn route_unsolicited_token(
        &mut self,
        deferred: DeferredPacket,
    ) -> Result<Option<Vec<u8>>, ConnectionError> {
        match deferred {
            DeferredPacket::Error(error) => {
                if let Err((err, error)) = self.push_error_recoverable(error) {
                    self.deferred_packet = Some(DeferredPacket::Error(error));
                    return Err(err);
                }
                Ok(None)
            }
            DeferredPacket::Reply(packet) => {
                if let Err((err, packet)) = self.push_pending_reply_recoverable(packet) {
                    self.deferred_packet = Some(DeferredPacket::Reply(packet));
                    return Err(err);
                }
                Ok(None)
            }
            DeferredPacket::Event(packet) => Ok(Some(packet)),
        }
    }

    fn route_unsolicited_packet(
        &mut self,
        packet: Vec<u8>,
    ) -> Result<Option<Vec<u8>>, ConnectionError> {
        let token = Self::classify_packet(packet)?;
        self.route_unsolicited_token(token)
    }

    fn validate_request(&self, request: &[u8]) -> Result<(), ConnectionError> {
        if request.len() < 4 || request.len() % 4 != 0 {
            return Err(ConnectionError::InvalidRequest {
                reason: "request must be at least one aligned 32-bit word",
            });
        }
        let words = request.len() / 4;
        let word_count = u32::try_from(words).map_err(|_| ConnectionError::InvalidRequest {
            reason: "request exceeds 32-bit word count",
        })?;
        let length_field = u16::from_le_bytes([request[2], request[3]]);
        if length_field == 0 {
            if request.len() < 8 {
                return Err(ConnectionError::InvalidRequest {
                    reason: "extended request is shorter than its header",
                });
            }
            if !self.big_requests {
                return Err(ConnectionError::InvalidRequest {
                    reason: "extended request requires negotiated BIG-REQUESTS",
                });
            }
            let extended_words = u32::from_le_bytes([request[4], request[5], request[6], request[7]]);
            if extended_words < 2 || extended_words != word_count {
                return Err(ConnectionError::InvalidRequest {
                    reason: "extended request length mismatch",
                });
            }
        } else if u32::from(length_field) != word_count {
            return Err(ConnectionError::InvalidRequest {
                reason: "standard request length mismatch",
            });
        }
        if word_count > self.max_request_length {
            return Err(ConnectionError::RequestTooLarge {
                words: word_count,
                max: self.max_request_length,
            });
        }
        Ok(())
    }

    fn negotiate_big_requests(&mut self) -> Result<(), ConnectionError> {
        let mut query = Vec::new();
        request::query_extension(&mut query, b"BIG-REQUESTS", self.big_requests)?;
        let raw = self.send_request_and_wait(&query)?;
        let reply: QueryExtensionReply = decode_query_extension_reply(&raw)?;
        if !reply.present {
            return Ok(());
        }
        if reply.major_opcode == 0 {
            return Err(ConnectionError::Protocol {
                reason: "BIG-REQUESTS extension reported opcode 0",
            });
        }
        // BIG-REQUESTS minor opcode 0 (`X_BigReqEnable`) is a one-word request.
        let enable = [reply.major_opcode, 0, 1, 0];
        let raw = self.send_request_and_wait(&enable)?;
        let enabled = decode_big_requests_enable_reply(&raw)?;
        self.big_requests = true;
        self.max_request_length = enabled.maximum_request_length;
        Ok(())
    }

    fn read_packet(&mut self) -> Result<Vec<u8>, ConnectionError> {
        self.io.fill_to(32).map_err(map_read_error)?;
        let mut header = [0u8; 32];
        header.copy_from_slice(self.io.peek(32));
        let total = match header[0] {
            0 => 32,
            1 => packet_length_with_extra(header[4..8].try_into().expect("slice length"))?,
            kind => {
                if kind & 0x7f == 35 {
                    packet_length_with_extra(header[4..8].try_into().expect("slice length"))?
                } else {
                    32
                }
            }
        };
        if total > MAX_SERVER_PACKET_BYTES {
            return Err(ConnectionError::ServerPacketTooLarge { bytes: total });
        }
        if total > 32 {
            self.io.fill_to(total).map_err(map_read_error)?;
        }
        Ok(self.io.take(total))
    }

    fn remove_pending_reply(&mut self, sequence: u16) -> Option<Vec<u8>> {
        let index = self.pending_replies.iter().position(|packet| {
            packet.len() >= 4 && u16::from_le_bytes([packet[2], packet[3]]) == sequence
        })?;
        let packet = self.pending_replies.remove(index)?;
        self.queued_packets -= 1;
        self.queued_bytes -= packet.len();
        Some(packet)
    }

    fn remove_pending_error(&mut self, sequence: u16) -> Option<ServerError> {
        let index = self.errors.iter().position(|err| err.sequence == sequence)?;
        let error = self.errors.remove(index)?;
        self.queued_packets -= 1;
        self.queued_bytes -= 32;
        Some(error)
    }

    fn check_queue_capacity(&self, bytes: usize) -> Result<(), ConnectionError> {
        let new_bytes = self
            .queued_bytes
            .checked_add(bytes)
            .ok_or(ConnectionError::QueueLimitExceeded)?;
        if self.queued_packets >= MAX_QUEUED_PACKETS || new_bytes > MAX_QUEUED_PACKET_BYTES {
            return Err(ConnectionError::QueueLimitExceeded);
        }
        Ok(())
    }

    fn push_pending_reply_recoverable(
        &mut self,
        packet: Vec<u8>,
    ) -> Result<(), (ConnectionError, Vec<u8>)> {
        if let Err(err) = self.check_queue_capacity(packet.len()) {
            return Err((err, packet));
        }
        self.queued_packets += 1;
        self.queued_bytes += packet.len();
        self.pending_replies.push_back(packet);
        Ok(())
    }

    fn push_error_recoverable(
        &mut self,
        error: ServerError,
    ) -> Result<(), (ConnectionError, ServerError)> {
        if let Err(err) = self.check_queue_capacity(32) {
            return Err((err, error));
        }
        self.queued_packets += 1;
        self.queued_bytes += 32;
        self.errors.push_back(error);
        Ok(())
    }

    fn push_event_recoverable(
        &mut self,
        packet: Vec<u8>,
    ) -> Result<(), (ConnectionError, Vec<u8>)> {
        if let Err(err) = self.check_queue_capacity(packet.len()) {
            return Err((err, packet));
        }
        self.queued_packets += 1;
        self.queued_bytes += packet.len();
        self.events.push_back(packet);
        Ok(())
    }
}

fn connect_unix_stream(display: &Display) -> Result<UnixStream, ConnectionError> {
    let path = display.socket_path();
    match UnixStream::connect(&path) {
        Ok(stream) => Ok(stream),
        Err(file_system_error) => {
            #[cfg(target_os = "linux")]
            {
                use std::os::linux::net::SocketAddrExt;
                use std::os::unix::net::SocketAddr;
                let name = display.abstract_socket_name();
                if let Ok(address) = SocketAddr::from_abstract_name(&name) {
                    if let Ok(stream) = UnixStream::connect_addr(&address) {
                        return Ok(stream);
                    }
                }
            }
            Err(ConnectionError::Connect {
                display: display.clone(),
                source: file_system_error,
            })
        }
    }
}

fn build_setup_request(cookie: Option<&AuthCookie>) -> Vec<u8> {
    const AUTH_NAME: &[u8] = b"MIT-MAGIC-COOKIE-1";
    let auth_name = if cookie.is_some() { AUTH_NAME } else { &[] };
    let auth_data = cookie.map(|c| c.as_bytes().as_slice()).unwrap_or(&[]);

    let mut request = Vec::with_capacity(12 + 20 + 16);
    request.push(b'l');
    request.push(0);
    request.extend_from_slice(&11u16.to_le_bytes());
    request.extend_from_slice(&0u16.to_le_bytes());
    request.extend_from_slice(&(auth_name.len() as u16).to_le_bytes());
    request.extend_from_slice(&(auth_data.len() as u16).to_le_bytes());
    request.extend_from_slice(&0u16.to_le_bytes());
    request.extend_from_slice(auth_name);
    request.resize(request.len() + (4 - auth_name.len() % 4) % 4, 0);
    request.extend_from_slice(auth_data);
    request.resize(request.len() + (4 - auth_data.len() % 4) % 4, 0);
    request
}

fn read_setup_packet(io: &mut BufferedIo<UnixStream>) -> Result<Vec<u8>, ConnectionError> {
    io.fill_to(8).map_err(map_read_error)?;
    let mut prefix = [0u8; 8];
    prefix.copy_from_slice(io.peek(8));
    let major_le = u16::from_le_bytes([prefix[2], prefix[3]]);
    let major_be = u16::from_be_bytes([prefix[2], prefix[3]]);
    if major_le != 11 {
        if major_be == 11 {
            return Err(ConnectionError::Setup(SetupError::ByteOrderMismatch));
        }
        return Err(ConnectionError::Setup(SetupError::InvalidPacket {
            reason: "unsupported protocol major version",
        }));
    }
    let words = u16::from_le_bytes([prefix[6], prefix[7]]);
    let extra = usize::from(words)
        .checked_mul(4)
        .ok_or(ConnectionError::Setup(SetupError::InvalidPacket {
            reason: "setup length overflow",
        }))?;
    let total = 8usize
        .checked_add(extra)
        .ok_or(ConnectionError::Setup(SetupError::InvalidPacket {
            reason: "setup length overflow",
        }))?;
    if total > MAX_SETUP_RESPONSE_BYTES {
        return Err(ConnectionError::Setup(SetupError::InvalidPacket {
            reason: "setup response exceeds size limit",
        }));
    }
    if total > 8 {
        io.fill_to(total).map_err(map_read_error)?;
    }
    Ok(io.take(total))
}

fn packet_length_with_extra(words: [u8; 4]) -> Result<usize, ConnectionError> {
    let words = u32::from_le_bytes(words);
    let extra = usize::try_from(words)
        .ok()
        .and_then(|value| value.checked_mul(4))
        .ok_or(ConnectionError::Protocol {
            reason: "server packet length overflow",
        })?;
    32usize.checked_add(extra).ok_or(ConnectionError::Protocol {
        reason: "server packet length overflow",
    })
}

fn map_read_error(err: TransportError) -> ConnectionError {
    match err {
        TransportError::Io(err) => ConnectionError::Io(err),
        TransportError::Timeout => ConnectionError::Timeout { operation: "read" },
        TransportError::Closed { needed, available } => {
            ConnectionError::Closed { needed, available }
        }
        TransportError::WriteZero => ConnectionError::WriteZero,
    }
}

fn map_write_error(err: TransportError) -> ConnectionError {
    match err {
        TransportError::Io(err) => ConnectionError::Io(err),
        TransportError::Timeout => ConnectionError::Timeout { operation: "write" },
        TransportError::Closed { needed, available } => {
            ConnectionError::Closed { needed, available }
        }
        TransportError::WriteZero => ConnectionError::WriteZero,
    }
}
