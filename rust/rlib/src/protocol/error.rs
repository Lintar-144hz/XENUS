//! X11 server error packet decoding.

use crate::error::{DecodeError, PacketKind, ServerError, ServerErrorCode};
use crate::protocol::wire::Reader;

pub fn decode_error_packet(packet: &[u8]) -> Result<ServerError, DecodeError> {
    if packet.len() < 32 {
        return Err(DecodeError::Truncated {
            packet: PacketKind::Error,
            needed: 32,
            available: packet.len(),
        });
    }
    if packet.len() != 32 {
        return Err(DecodeError::InvalidLength {
            packet: PacketKind::Error,
            expected: 32,
            actual: packet.len(),
        });
    }
    if packet[0] != 0 {
        return Err(DecodeError::InvalidPacketType {
            packet: PacketKind::Error,
            value: packet[0],
        });
    }
    let mut r = Reader::new(packet, PacketKind::Error);
    let _ = r.u8()?;
    let code = r.u8()?;
    if code == 0 {
        return Err(DecodeError::InvalidValue {
            field: "error_code",
            value: 0,
        });
    }
    let sequence = r.u16()?;
    let resource_id = r.u32()?;
    let minor_opcode = r.u16()?;
    let major_opcode = r.u8()?;
    Ok(ServerError {
        code: ServerErrorCode::from_u8(code),
        sequence,
        resource_id,
        minor_opcode,
        major_opcode,
    })
}
