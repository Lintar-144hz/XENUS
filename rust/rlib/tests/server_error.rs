use xenus_rlib::error::{DecodeError, PacketKind, ServerError, ServerErrorCode};
use xenus_rlib::protocol::error::decode_error_packet;

#[test]
fn decodes_core_and_unknown_error_packets() {
    let mut b = [0u8; 32];
    b[0] = 0;
    b[1] = 3;
    b[2..4].copy_from_slice(&0x1234u16.to_le_bytes());
    b[4..8].copy_from_slice(&0x2000_0001u32.to_le_bytes());
    b[8..10].copy_from_slice(&0x0010u16.to_le_bytes());
    b[10] = 12;
    assert_eq!(
        decode_error_packet(&b).unwrap(),
        ServerError {
            code: ServerErrorCode::BadWindow,
            sequence: 0x1234,
            resource_id: 0x2000_0001,
            minor_opcode: 0x0010,
            major_opcode: 12,
        }
    );

    b[1] = 140;
    assert_eq!(
        decode_error_packet(&b).unwrap().code,
        ServerErrorCode::Unknown(140)
    );
}

#[test]
fn rejects_malformed_error_packets() {
    assert_eq!(
        decode_error_packet(&[0u8; 31]).unwrap_err(),
        DecodeError::Truncated {
            packet: PacketKind::Error,
            needed: 32,
            available: 31,
        }
    );
    let mut b = vec![0u8; 33];
    assert_eq!(
        decode_error_packet(&b).unwrap_err(),
        DecodeError::InvalidLength {
            packet: PacketKind::Error,
            expected: 32,
            actual: 33,
        }
    );
    b.truncate(32);
    b[0] = 1;
    assert_eq!(
        decode_error_packet(&b).unwrap_err(),
        DecodeError::InvalidPacketType {
            packet: PacketKind::Error,
            value: 1,
        }
    );
    b[0] = 0;
    assert_eq!(
        decode_error_packet(&b).unwrap_err(),
        DecodeError::InvalidValue {
            field: "error_code",
            value: 0,
        }
    );
}
