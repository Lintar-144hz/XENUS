use xenus_rlib::error::{DecodeError, PacketKind};
use xenus_rlib::protocol::reply::*;

fn reply(words: u32) -> Vec<u8> {
    let mut b = vec![0u8; 32 + words as usize * 4];
    b[0] = 1;
    b[4..8].copy_from_slice(&words.to_le_bytes());
    b
}

fn u16le(b: &mut [u8], off: usize, v: u16) {
    b[off..off + 2].copy_from_slice(&v.to_le_bytes());
}

fn i16le(b: &mut [u8], off: usize, v: i16) {
    b[off..off + 2].copy_from_slice(&v.to_le_bytes());
}

fn u32le(b: &mut [u8], off: usize, v: u32) {
    b[off..off + 4].copy_from_slice(&v.to_le_bytes());
}

#[test]
fn query_extension_intern_atom_and_atom_name_decode() {
    let mut b = reply(0);
    b[1] = 0;
    u16le(&mut b, 2, 5);
    b[8] = 1;
    b[9] = 98;
    b[10] = 64;
    b[11] = 12;
    assert_eq!(
        decode_query_extension_reply(&b).unwrap(),
        QueryExtensionReply {
            sequence: 5,
            present: true,
            major_opcode: 98,
            first_event: 64,
            first_error: 12,
        }
    );

    let mut b = reply(0);
    b[8] = 2;
    assert_eq!(
        decode_query_extension_reply(&b).unwrap_err(),
        DecodeError::InvalidValue {
            field: "present",
            value: 2,
        }
    );

    let mut b = reply(0);
    u16le(&mut b, 2, 9);
    u32le(&mut b, 8, 0x1234_5678);
    assert_eq!(
        decode_intern_atom_reply(&b).unwrap(),
        InternAtomReply {
            sequence: 9,
            atom: 0x1234_5678,
        }
    );

    let mut b = reply(2);
    u16le(&mut b, 2, 10);
    u16le(&mut b, 8, 7);
    b[32..39].copy_from_slice(b"WM_NAME");
    b[39] = 0xff; // padding is ignored
    assert_eq!(
        decode_get_atom_name_reply(&b).unwrap(),
        GetAtomNameReply {
            sequence: 10,
            name: b"WM_NAME",
        }
    );

    b[8..10].copy_from_slice(&9u16.to_le_bytes());
    assert_eq!(
        decode_get_atom_name_reply(&b).unwrap_err(),
        DecodeError::InvalidLength {
            packet: PacketKind::Reply,
            expected: 44,
            actual: 40,
        }
    );
}

#[test]
fn geometry_and_query_tree_replies_decode() {
    let mut b = reply(0);
    b[1] = 24;
    u16le(&mut b, 2, 11);
    u32le(&mut b, 8, 0x100);
    i16le(&mut b, 12, -2);
    i16le(&mut b, 14, 3);
    u16le(&mut b, 16, 320);
    u16le(&mut b, 18, 240);
    u16le(&mut b, 20, 1);
    assert_eq!(
        decode_get_geometry_reply(&b).unwrap(),
        GetGeometryReply {
            sequence: 11,
            depth: 24,
            root: 0x100,
            x: -2,
            y: 3,
            width: 320,
            height: 240,
            border_width: 1,
        }
    );

    let mut b = reply(2);
    u16le(&mut b, 2, 12);
    u32le(&mut b, 8, 0x100);
    u32le(&mut b, 12, 0x200);
    u16le(&mut b, 16, 2);
    u32le(&mut b, 32, 0x201);
    u32le(&mut b, 36, 0x202);
    assert_eq!(
        decode_query_tree_reply(&b).unwrap(),
        QueryTreeReply {
            sequence: 12,
            root: 0x100,
            parent: 0x200,
            children: vec![0x201, 0x202],
        }
    );

    u32le(&mut b, 4, 1);
    b.truncate(36);
    assert_eq!(
        decode_query_tree_reply(&b).unwrap_err(),
        DecodeError::InvalidLength {
            packet: PacketKind::Reply,
            expected: 40,
            actual: 36,
        }
    );
}

#[test]
fn window_attributes_reply_decodes_all_fields() {
    let mut b = reply(3);
    b[1] = 1;
    u16le(&mut b, 2, 13);
    u32le(&mut b, 8, 0x21);
    u16le(&mut b, 12, 1);
    b[14] = 0;
    b[15] = 1;
    u32le(&mut b, 16, 0xffff_ffff);
    u32le(&mut b, 20, 0x0000_0000);
    b[24] = 1;
    b[25] = 0;
    b[26] = 2;
    b[27] = 1;
    u32le(&mut b, 28, 0x20);
    u32le(&mut b, 32, 0x000f_ffff);
    u32le(&mut b, 36, 0x0008_0000);
    u16le(&mut b, 40, 0x0003);
    assert_eq!(
        decode_get_window_attributes_reply(&b).unwrap(),
        GetWindowAttributesReply {
            sequence: 13,
            backing_store: BackingStore::WhenMapped,
            visual: 0x21,
            class: WindowClass::InputOutput,
            bit_gravity: 0,
            win_gravity: 1,
            backing_planes: 0xffff_ffff,
            backing_pixel: 0,
            save_under: true,
            map_installed: false,
            map_state: MapState::Viewable,
            override_redirect: true,
            colormap: 0x20,
            all_event_masks: 0x000f_ffff,
            your_event_mask: 0x0008_0000,
            do_not_propagate_mask: 0x0003,
        }
    );

    b[26] = 3;
    assert_eq!(
        decode_get_window_attributes_reply(&b).unwrap_err(),
        DecodeError::InvalidValue {
            field: "map_state",
            value: 3,
        }
    );

    b[26] = 0;
    b[14] = 11;
    assert_eq!(
        decode_get_window_attributes_reply(&b).unwrap_err(),
        DecodeError::InvalidValue {
            field: "bit_gravity",
            value: 11,
        }
    );
    b[14] = 0;
    b[15] = 11;
    assert_eq!(
        decode_get_window_attributes_reply(&b).unwrap_err(),
        DecodeError::InvalidValue {
            field: "win_gravity",
            value: 11,
        }
    );
}

#[test]
fn get_property_reply_decodes_formats_and_validates_lengths() {
    let mut b = reply(2);
    b[1] = 32;
    u16le(&mut b, 2, 14);
    u32le(&mut b, 8, 6);
    u32le(&mut b, 12, 4);
    u32le(&mut b, 16, 2);
    b[32..40].copy_from_slice(&[0x44, 0x33, 0x22, 0x11, 0x88, 0x77, 0x66, 0x55]);
    assert_eq!(
        decode_get_property_reply(&b).unwrap(),
        GetPropertyReply {
            sequence: 14,
            property_type: 6,
            format: PropertyFormat::Longs,
            bytes_after: 4,
            data: &[0x44, 0x33, 0x22, 0x11, 0x88, 0x77, 0x66, 0x55],
        }
    );

    let mut b = reply(0);
    b[1] = 0;
    assert_eq!(
        decode_get_property_reply(&b).unwrap(),
        GetPropertyReply {
            sequence: 0,
            property_type: 0,
            format: PropertyFormat::None,
            bytes_after: 0,
            data: &[],
        }
    );

    b[1] = 7;
    assert_eq!(
        decode_get_property_reply(&b).unwrap_err(),
        DecodeError::InvalidValue {
            field: "format",
            value: 7,
        }
    );

    let mut b = reply(1);
    b[1] = 8;
    u32le(&mut b, 16, 5);
    b[32] = 0xaa;
    assert_eq!(
        decode_get_property_reply(&b).unwrap_err(),
        DecodeError::InvalidLength {
            packet: PacketKind::Reply,
            expected: 40,
            actual: 36,
        }
    );

    let mut b = reply(0);
    b[1] = 0;
    u32le(&mut b, 16, 1);
    assert_eq!(
        decode_get_property_reply(&b).unwrap_err(),
        DecodeError::InvalidValue {
            field: "value_length",
            value: 1,
        }
    );

    let mut b = reply(0);
    b[1] = 0;
    u32le(&mut b, 8, 1);
    assert_eq!(
        decode_get_property_reply(&b).unwrap_err(),
        DecodeError::InvalidValue {
            field: "property_type",
            value: 1,
        }
    );

    let mut b = reply(0);
    b[1] = 0;
    u32le(&mut b, 12, 1);
    assert_eq!(
        decode_get_property_reply(&b).unwrap_err(),
        DecodeError::InvalidValue {
            field: "bytes_after",
            value: 1,
        }
    );
}

#[test]
fn selection_pointer_focus_and_modifier_replies_decode() {
    let mut b = reply(0);
    u16le(&mut b, 2, 20);
    u32le(&mut b, 8, 0x999);
    assert_eq!(
        decode_get_selection_owner_reply(&b).unwrap(),
        GetSelectionOwnerReply {
            sequence: 20,
            owner: 0x999,
        }
    );

    let mut b = reply(0);
    b[1] = 1;
    u16le(&mut b, 2, 21);
    u32le(&mut b, 8, 0x100);
    u32le(&mut b, 12, 0x200);
    i16le(&mut b, 16, 10);
    i16le(&mut b, 18, 20);
    i16le(&mut b, 20, 30);
    i16le(&mut b, 22, 40);
    u16le(&mut b, 24, 0x0104);
    assert_eq!(
        decode_query_pointer_reply(&b).unwrap(),
        QueryPointerReply {
            sequence: 21,
            same_screen: true,
            root: 0x100,
            child: 0x200,
            root_x: 10,
            root_y: 20,
            win_x: 30,
            win_y: 40,
            mask: 0x0104,
        }
    );

    let mut b = reply(0);
    b[1] = 0;
    u16le(&mut b, 2, 22);
    u32le(&mut b, 8, 0x300);
    i16le(&mut b, 12, -10);
    i16le(&mut b, 14, 20);
    assert_eq!(
        decode_translate_coords_reply(&b).unwrap(),
        TranslateCoordsReply {
            sequence: 22,
            same_screen: false,
            child: 0x300,
            dst_x: -10,
            dst_y: 20,
        }
    );

    let mut b = reply(0);
    b[1] = 1;
    u16le(&mut b, 2, 23);
    u32le(&mut b, 8, 0x400);
    assert_eq!(
        decode_get_input_focus_reply(&b).unwrap(),
        GetInputFocusReply {
            sequence: 23,
            revert_to: 1,
            focus: 0x400,
        }
    );
    b[1] = 3;
    assert_eq!(
        decode_get_input_focus_reply(&b).unwrap_err(),
        DecodeError::InvalidValue {
            field: "revert_to",
            value: 3,
        }
    );

    let mut b = reply(4);
    b[1] = 2;
    u16le(&mut b, 2, 24);
    for (i, slot) in b[32..48].iter_mut().enumerate() {
        *slot = i as u8 + 1;
    }
    match decode_get_modifier_mapping_reply(&b).unwrap() {
        GetModifierMappingReply { sequence: 24, keycodes } => {
            assert_eq!(keycodes.len(), 16);
            assert_eq!(keycodes[0], 1);
            assert_eq!(keycodes[15], 16);
        }
        other => panic!("unexpected reply: {other:?}"),
    }
}

#[test]
fn malformed_reply_headers_are_rejected() {
    assert_eq!(
        decode_intern_atom_reply(&[1u8; 31]).unwrap_err(),
        DecodeError::Truncated {
            packet: PacketKind::Reply,
            needed: 32,
            available: 31,
        }
    );
    let mut b = reply(0);
    b[0] = 0;
    assert_eq!(
        decode_intern_atom_reply(&b).unwrap_err(),
        DecodeError::InvalidPacketType {
            packet: PacketKind::Reply,
            value: 0,
        }
    );
    b[0] = 1;
    u32le(&mut b, 4, 2);
    assert_eq!(
        decode_intern_atom_reply(&b).unwrap_err(),
        DecodeError::InvalidLength {
            packet: PacketKind::Reply,
            expected: 40,
            actual: 32,
        }
    );

    let b = reply(1);
    assert_eq!(
        decode_intern_atom_reply(&b).unwrap_err(),
        DecodeError::InvalidLength {
            packet: PacketKind::Reply,
            expected: 32,
            actual: 36,
        }
    );

    let mut b = reply(0);
    b.push(0);
    assert_eq!(
        decode_intern_atom_reply(&b).unwrap_err(),
        DecodeError::InvalidLength {
            packet: PacketKind::Reply,
            expected: 32,
            actual: 33,
        }
    );
}

#[test]
fn big_requests_enable_reply_decodes_dmax_and_validates() {
    let mut b = reply(0);
    b[0] = 1;
    u16le(&mut b, 2, 2);
    u32le(&mut b, 8, 0x0010_0000);
    assert_eq!(
        decode_big_requests_enable_reply(&b).unwrap(),
        BigRequestsEnableReply {
            sequence: 2,
            maximum_request_length: 0x0010_0000,
        }
    );

    let mut bad = reply(1);
    u16le(&mut bad, 2, 2);
    u32le(&mut bad, 8, 100);
    assert!(matches!(
        decode_big_requests_enable_reply(&bad),
        Err(DecodeError::InvalidLength { .. })
    ));

    let mut zero = reply(0);
    u32le(&mut zero, 8, 0);
    assert!(matches!(
        decode_big_requests_enable_reply(&zero),
        Err(DecodeError::InvalidValue { .. })
    ));
}
