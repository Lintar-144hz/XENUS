use std::fmt;

/// Which part of the wire protocol produced an error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketKind {
    Request,
    Reply,
    Event,
    Error,
}

impl PacketKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Request => "request",
            Self::Reply => "reply",
            Self::Event => "event",
            Self::Error => "error",
        }
    }
}

impl fmt::Display for PacketKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Failure while encoding a client request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EncodeError {
    FieldTooLong {
        field: &'static str,
        length: usize,
        max: usize,
    },
    InvalidValue {
        field: &'static str,
        value: u64,
    },
    ValueCountMismatch {
        field: &'static str,
        expected: usize,
        actual: usize,
    },
    InvalidFormat {
        format: u8,
    },
    InvalidDataLength {
        format: u8,
        length: usize,
    },
    UnalignedRequest {
        bytes: usize,
    },
    BigRequestsRequired {
        words: u32,
    },
    LengthOverflow,
}

impl fmt::Display for EncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FieldTooLong {
                field,
                length,
                max,
            } => write!(f, "{field} is {length} bytes, maximum is {max}"),
            Self::InvalidValue { field, value } => {
                write!(f, "invalid value for {field}: {value}")
            }
            Self::ValueCountMismatch {
                field,
                expected,
                actual,
            } => write!(
                f,
                "{field} has {actual} entries, value mask requires {expected}"
            ),
            Self::InvalidFormat { format } => write!(f, "invalid property format: {format}"),
            Self::InvalidDataLength { format, length } => {
                write!(f, "property data length {length} is invalid for format {format}")
            }
            Self::UnalignedRequest { bytes } => {
                write!(f, "request body is not 4-byte aligned: {bytes} bytes")
            }
            Self::BigRequestsRequired { words } => write!(
                f,
                "request needs {words} words, which requires BIG-REQUESTS"
            ),
            Self::LengthOverflow => f.write_str("request length overflows 32-bit wire length"),
        }
    }
}

impl std::error::Error for EncodeError {}

/// Failure while decoding a server reply, event, or error packet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    Truncated {
        packet: PacketKind,
        needed: usize,
        available: usize,
    },
    InvalidPacketType {
        packet: PacketKind,
        value: u8,
    },
    InvalidLength {
        packet: PacketKind,
        expected: usize,
        actual: usize,
    },
    InvalidValue {
        field: &'static str,
        value: u64,
    },
    LengthOverflow {
        packet: PacketKind,
    },
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated {
                packet,
                needed,
                available,
            } => write!(
                f,
                "truncated {packet}: need {needed} bytes, have {available}"
            ),
            Self::InvalidPacketType { packet, value } => {
                write!(f, "invalid {packet} type byte: {value}")
            }
            Self::InvalidLength {
                packet,
                expected,
                actual,
            } => write!(
                f,
                "invalid {packet} length: expected {expected} bytes, have {actual}"
            ),
            Self::InvalidValue { field, value } => {
                write!(f, "invalid value for {field}: {value}")
            }
            Self::LengthOverflow { packet } => {
                write!(f, "{packet} length overflows address space")
            }
        }
    }
}

impl std::error::Error for DecodeError {}

/// Core protocol error codes carried by an X11 error packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerErrorCode {
    BadRequest,
    BadValue,
    BadWindow,
    BadPixmap,
    BadAtom,
    BadCursor,
    BadFont,
    BadMatch,
    BadDrawable,
    BadAccess,
    BadAlloc,
    BadColormap,
    BadGContext,
    BadIdChoice,
    BadName,
    BadLength,
    BadImplementation,
    Unknown(u8),
}

impl ServerErrorCode {
    pub const fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::BadRequest,
            2 => Self::BadValue,
            3 => Self::BadWindow,
            4 => Self::BadPixmap,
            5 => Self::BadAtom,
            6 => Self::BadCursor,
            7 => Self::BadFont,
            8 => Self::BadMatch,
            9 => Self::BadDrawable,
            10 => Self::BadAccess,
            11 => Self::BadAlloc,
            12 => Self::BadColormap,
            13 => Self::BadGContext,
            14 => Self::BadIdChoice,
            15 => Self::BadName,
            16 => Self::BadLength,
            17 => Self::BadImplementation,
            other => Self::Unknown(other),
        }
    }

    pub const fn as_u8(self) -> u8 {
        match self {
            Self::BadRequest => 1,
            Self::BadValue => 2,
            Self::BadWindow => 3,
            Self::BadPixmap => 4,
            Self::BadAtom => 5,
            Self::BadCursor => 6,
            Self::BadFont => 7,
            Self::BadMatch => 8,
            Self::BadDrawable => 9,
            Self::BadAccess => 10,
            Self::BadAlloc => 11,
            Self::BadColormap => 12,
            Self::BadGContext => 13,
            Self::BadIdChoice => 14,
            Self::BadName => 15,
            Self::BadLength => 16,
            Self::BadImplementation => 17,
            Self::Unknown(value) => value,
        }
    }
}

impl fmt::Display for ServerErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadRequest => f.write_str("BadRequest"),
            Self::BadValue => f.write_str("BadValue"),
            Self::BadWindow => f.write_str("BadWindow"),
            Self::BadPixmap => f.write_str("BadPixmap"),
            Self::BadAtom => f.write_str("BadAtom"),
            Self::BadCursor => f.write_str("BadCursor"),
            Self::BadFont => f.write_str("BadFont"),
            Self::BadMatch => f.write_str("BadMatch"),
            Self::BadDrawable => f.write_str("BadDrawable"),
            Self::BadAccess => f.write_str("BadAccess"),
            Self::BadAlloc => f.write_str("BadAlloc"),
            Self::BadColormap => f.write_str("BadColormap"),
            Self::BadGContext => f.write_str("BadGContext"),
            Self::BadIdChoice => f.write_str("BadIdChoice"),
            Self::BadName => f.write_str("BadName"),
            Self::BadLength => f.write_str("BadLength"),
            Self::BadImplementation => f.write_str("BadImplementation"),
            Self::Unknown(value) => write!(f, "Unknown({value})"),
        }
    }
}

/// Decoded 32-byte X11 error packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerError {
    pub code: ServerErrorCode,
    pub sequence: u16,
    pub resource_id: u32,
    pub minor_opcode: u16,
    pub major_opcode: u8,
}

impl fmt::Display for ServerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "X11 {} (major {}, minor {}), sequence {}, resource 0x{:08x}",
            self.code, self.major_opcode, self.minor_opcode, self.sequence, self.resource_id
        )
    }
}

/// Crate-level error.
#[derive(Debug)]
pub enum Error {
    Encode(EncodeError),
    Decode(DecodeError),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Encode(err) => write!(f, "encode error: {err}"),
            Self::Decode(err) => write!(f, "decode error: {err}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Encode(err) => Some(err),
            Self::Decode(err) => Some(err),
        }
    }
}

impl From<EncodeError> for Error {
    fn from(err: EncodeError) -> Self {
        Self::Encode(err)
    }
}

impl From<DecodeError> for Error {
    fn from(err: DecodeError) -> Self {
        Self::Decode(err)
    }
}
