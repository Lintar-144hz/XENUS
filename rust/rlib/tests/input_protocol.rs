use xenus_rlib::error::{DecodeError, EncodeError, PacketKind};
use xenus_rlib::input::*;
use xenus_rlib::protocol::event::{decode_event, Event};
use xenus_rlib::protocol::reply::*;
use xenus_rlib::protocol::request;

fn words(bytes: &[u8]) -> u16 {
    u16::from_le_bytes([bytes[2], bytes[3]])
}

#[test]
fn keyboard_mapping_requests_have_exact_wire_bytes() {
    let mut out = Vec::new();
    request::get_keyboard_mapping(&mut out, 38, 2, false).unwrap();
    assert_eq!(out, [101, 0, 2, 0, 38, 2, 0, 0]);

    out.clear();
    request::change_keyboard_mapping(&mut out, 38, 2, &[0x61, 0x41, 0x73, 0x53], false).unwrap();
    assert_eq!(words(&out), 6);
    assert_eq!(
        out,
        [
            100, 2, 6, 0, 38, 2, 0, 0, 0x61, 0, 0, 0, 0x41, 0, 0, 0, 0x73, 0, 0, 0, 0x53, 0, 0, 0,
        ]
    );

    out.clear();
    let err = request::get_keyboard_mapping(&mut out, 38, 0, false).unwrap_err();
    assert_eq!(
        err,
        EncodeError::InvalidValue {
            field: "count",
            value: 0
        }
    );
    assert!(out.is_empty());

    let err = request::change_keyboard_mapping(&mut out, 38, 0, &[0x61], false).unwrap_err();
    assert_eq!(
        err,
        EncodeError::InvalidValue {
            field: "keysyms_per_keycode",
            value: 0
        }
    );
    assert!(out.is_empty());

    let err =
        request::change_keyboard_mapping(&mut out, 38, 2, &[0x61, 0x41, 0x73], false).unwrap_err();
    assert!(matches!(
        err,
        EncodeError::ValueCountMismatch { field: "keysyms", .. }
    ));
    assert!(out.is_empty());

    let err = request::get_keyboard_mapping(&mut out, 255, 2, false).unwrap_err();
    assert_eq!(
        err,
        EncodeError::InvalidValue {
            field: "first_keycode",
            value: 255
        }
    );

    let err =
        request::change_keyboard_mapping(&mut out, 255, 1, &[0x61, 0x41], false).unwrap_err();
    assert_eq!(
        err,
        EncodeError::InvalidValue {
            field: "first_keycode",
            value: 255
        }
    );
    assert!(out.is_empty());
}

#[test]
fn modifier_mapping_requests_have_exact_wire_bytes() {
    let mut out = Vec::new();
    request::get_modifier_mapping(&mut out, false).unwrap();
    assert_eq!(out, [119, 0, 1, 0]);

    out.clear();
    request::set_modifier_mapping(&mut out, 1, &[50, 66, 37, 64, 113, 133, 0, 0], false).unwrap();
    assert_eq!(
        out,
        [118, 1, 3, 0, 50, 66, 37, 64, 113, 133, 0, 0]
    );

    out.clear();
    let err = request::set_modifier_mapping(&mut out, 1, &[50, 66], false).unwrap_err();
    assert!(matches!(
        err,
        EncodeError::ValueCountMismatch {
            field: "keycodes",
            ..
        }
    ));
    assert!(out.is_empty());
}

#[test]
fn grab_keyboard_and_pointer_requests_have_exact_wire_bytes() {
    let mut out = Vec::new();
    request::grab_keyboard(&mut out, true, 0x1122_3344, 0x5566_7788, 1, 0, false).unwrap();
    assert_eq!(
        out,
        [
            31, 1, 4, 0, 0x44, 0x33, 0x22, 0x11, 0x88, 0x77, 0x66, 0x55, 1, 0, 0, 0,
        ]
    );

    out.clear();
    request::ungrab_keyboard(&mut out, 0x5566_7788, false).unwrap();
    assert_eq!(
        out,
        [32, 0, 2, 0, 0x88, 0x77, 0x66, 0x55]
    );

    out.clear();
    request::grab_pointer(
        &mut out,
        false,
        0x1122_3344,
        0x1234,
        0,
        1,
        0x5566_7788,
        0x99aa_bbcc,
        0xdead_beef,
        false,
    )
    .unwrap();
    assert_eq!(
        out,
        [
            26, 0, 6, 0, 0x44, 0x33, 0x22, 0x11, 0x34, 0x12, 0, 1, 0x88, 0x77, 0x66, 0x55, 0xcc,
            0xbb, 0xaa, 0x99, 0xef, 0xbe, 0xad, 0xde,
        ]
    );

    out.clear();
    request::ungrab_pointer(&mut out, 0xdead_beef, false).unwrap();
    assert_eq!(
        out,
        [27, 0, 2, 0, 0xef, 0xbe, 0xad, 0xde]
    );

    out.clear();
    let err =
        request::grab_keyboard(&mut out, false, 1, 0, 2, 0, false).unwrap_err();
    assert_eq!(
        err,
        EncodeError::InvalidValue {
            field: "pointer_mode",
            value: 2
        }
    );
    assert!(out.is_empty());

    let err = request::grab_pointer(
        &mut out,
        false,
        1,
        0x4000,
        0,
        0,
        0,
        0,
        0,
        false,
    )
    .unwrap_err();
    assert_eq!(
        err,
        EncodeError::InvalidValue {
            field: "event_mask",
            value: 0x4000
        }
    );
    assert!(out.is_empty());
}

#[test]
fn keyboard_mapping_and_grab_replies_decode_and_validate() {
    let mut b = vec![0u8; 32 + 16];
    b[0] = 1;
    b[1] = 2;
    b[2..4].copy_from_slice(&7u16.to_le_bytes());
    b[4..8].copy_from_slice(&4u32.to_le_bytes());
    for (i, value) in [0x61u32, 0x41, 0x73, 0x53].iter().enumerate() {
        b[32 + i * 4..36 + i * 4].copy_from_slice(&value.to_le_bytes());
    }
    let reply = decode_get_keyboard_mapping_reply(&b).unwrap();
    assert_eq!(reply.sequence, 7);
    assert_eq!(reply.keysyms_per_keycode, 2);
    assert_eq!(reply.keysyms, &b[32..]);

    b[1] = 0;
    assert!(matches!(
        decode_get_keyboard_mapping_reply(&b),
        Err(DecodeError::InvalidValue {
            field: "keysyms_per_keycode",
            value: 0
        })
    ));

    b[1] = 2;
    b[4..8].copy_from_slice(&3u32.to_le_bytes());
    let odd = vec![0u8; 32 + 12];
    let mut odd = odd;
    odd[0] = 1;
    odd[1] = 2;
    odd[4..8].copy_from_slice(&3u32.to_le_bytes());
    assert!(matches!(
        decode_get_keyboard_mapping_reply(&odd),
        Err(DecodeError::InvalidValue {
            field: "length_words",
            value: 3
        })
    ));
    let empty = vec![0u8; 32].into_iter().enumerate().map(|(i, _)| if i == 0 { 1 } else if i == 1 { 2 } else { 0 }).collect::<Vec<u8>>();
    assert!(matches!(
        decode_get_keyboard_mapping_reply(&empty),
        Err(DecodeError::InvalidValue {
            field: "length_words",
            value: 0
        })
    ));

    for (status, expected) in [
        (0, GrabStatus::Success),
        (1, GrabStatus::AlreadyGrabbed),
        (2, GrabStatus::InvalidTime),
        (3, GrabStatus::NotViewable),
        (4, GrabStatus::Frozen),
    ] {
        let packet = grab_reply(9, status);
        assert_eq!(decode_grab_keyboard_reply(&packet).unwrap(), GrabReply { sequence: 9, status: expected });
        assert_eq!(decode_grab_pointer_reply(&packet).unwrap(), GrabReply { sequence: 9, status: expected });
    }
    assert!(matches!(
        decode_grab_keyboard_reply(&grab_reply(9, 5)),
        Err(DecodeError::InvalidValue {
            field: "status",
            value: 5
        })
    ));
    let mut bad_len = grab_reply(9, 0);
    bad_len[4..8].copy_from_slice(&1u32.to_le_bytes());
    bad_len.resize(36, 0);
    assert!(matches!(
        decode_grab_pointer_reply(&bad_len),
        Err(DecodeError::InvalidLength { packet: PacketKind::Reply, .. })
    ));

    for (status, expected) in [
        (0, MappingStatus::Success),
        (1, MappingStatus::Busy),
        (2, MappingStatus::Failed),
    ] {
        assert_eq!(
            decode_set_modifier_mapping_reply(&grab_reply(11, status)).unwrap(),
            SetModifierMappingReply { sequence: 11, status: expected }
        );
    }
    assert!(matches!(
        decode_set_modifier_mapping_reply(&grab_reply(11, 3)),
        Err(DecodeError::InvalidValue {
            field: "status",
            value: 3
        })
    ));
}

#[test]
fn keyboard_and_modifier_mappings_track_keysyms_and_modifiers() {
    let mapping = KeyboardMapping::from_parts(
        Keycode(38),
        2,
        vec![Keysym(0x61), Keysym(0x41), Keysym(0x73), Keysym(0x53)],
    )
    .unwrap();
    assert_eq!(mapping.first_keycode(), Keycode(38));
    assert_eq!(mapping.keysyms_per_keycode(), 2);
    assert_eq!(mapping.keycode_count(), 2);
    assert_eq!(mapping.keysyms_for(Keycode(38)), Some(&[Keysym(0x61), Keysym(0x41)][..]));
    assert_eq!(mapping.keysym_for_modifiers(Keycode(38), SHIFT_MASK), Some(Keysym(0x41)));
    assert_eq!(mapping.keysym_for_modifiers(Keycode(38), 0), Some(Keysym(0x61)));
    assert_eq!(mapping.keysym_for_modifiers(Keycode(39), SHIFT_MASK), Some(Keysym(0x53)));
    assert_eq!(mapping.keysyms_for(Keycode(40)), None);
    assert!(KeyboardMapping::from_parts(Keycode(38), 2, vec![Keysym(0x61)]).is_err());

    let modifiers = ModifierMapping::from_keycodes(1, vec![50, 66, 37, 64, 113, 133, 0, 0]).unwrap();
    assert_eq!(modifiers.keycodes_per_modifier(), 1);
    assert_eq!(modifiers.modifiers_for_keycode(50), SHIFT_MASK);
    assert_eq!(modifiers.modifiers_for_keycode(66), LOCK_MASK);
    assert_eq!(modifiers.modifiers_for_keycode(37), CONTROL_MASK);
    assert_eq!(modifiers.modifiers_for_keycode(64), MOD1_MASK);
    assert_eq!(modifiers.modifiers_for_keycode(113), MOD2_MASK);
    assert_eq!(modifiers.modifiers_for_keycode(0), 0);
    assert_eq!(modifiers.keycodes_for(Modifier::Shift), &[50][..]);
    assert!(ModifierMapping::from_keycodes(1, vec![50]).is_err());

    let mut state = ModifierState::new();
    state.apply_key_event(true, 50, 0, &modifiers);
    assert_eq!(state.state(), SHIFT_MASK);
    state.apply_key_event(true, 38, SHIFT_MASK, &modifiers);
    assert_eq!(state.state(), SHIFT_MASK);
    assert!(state.is_key_pressed(38));
    state.apply_key_event(false, 50, SHIFT_MASK, &modifiers);
    assert_eq!(state.state(), 0);
    assert!(!state.is_key_pressed(50));

    state.apply_key_event(true, 66, 0, &modifiers);
    assert_eq!(state.state(), LOCK_MASK);
    state.apply_key_event(false, 66, LOCK_MASK, &modifiers);
    assert_eq!(state.state(), LOCK_MASK);
    state.apply_key_event(true, 66, LOCK_MASK, &modifiers);
    assert_eq!(state.state(), 0);
    state.apply_key_event(false, 66, 0, &modifiers);

    state.apply_button_event(true, 1, 0);
    assert_eq!(state.state(), BUTTON_1_MASK);
    state.apply_button_event(true, 3, BUTTON_1_MASK);
    assert_eq!(state.state(), BUTTON_1_MASK | BUTTON_3_MASK);
    state.apply_button_event(false, 1, BUTTON_1_MASK | BUTTON_3_MASK);
    assert_eq!(state.state(), BUTTON_3_MASK);
    state.apply_pointer_state(BUTTON_1_MASK | SHIFT_MASK);
    assert_eq!(state.state(), BUTTON_1_MASK | SHIFT_MASK);
}

#[test]
fn focus_state_and_events_follow_transition_semantics() {
    let mut focus = FocusState::new();
    focus.apply_set(FocusTarget::Window(0x100), RevertTo::Parent);
    assert_eq!(focus.focus(), Some(FocusTarget::Window(0x100)));
    assert_eq!(focus.revert_to(), Some(RevertTo::Parent));

    let mut packet = [0u8; 32];
    packet[0] = 10; // FocusOut
    packet[1] = 3; // Nonlinear
    packet[4..8].copy_from_slice(&0x100u32.to_le_bytes());
    packet[8] = 0; // Normal
    let Event::FocusOut(out) = decode_event(&packet).unwrap() else {
        panic!("expected FocusOut");
    };
    assert!(focus.apply_event(false, &out));
    assert_eq!(focus.focus(), None);
    assert_eq!(focus.last_event(), Some(out));

    packet[0] = 9; // FocusIn
    packet[1] = 0; // Ancestor
    packet[4..8].copy_from_slice(&0x200u32.to_le_bytes());
    packet[8] = 1; // Grab
    let Event::FocusIn(input) = decode_event(&packet).unwrap() else {
        panic!("expected FocusIn");
    };
    assert!(focus.apply_event(true, &input));
    assert_eq!(focus.focus(), Some(FocusTarget::Window(0x200)));
    assert_eq!(focus.last_event(), Some(input));

    let reply = GetInputFocusReply {
        sequence: 3,
        revert_to: RevertTo::PointerRoot as u8,
        focus: 1,
    };
    focus.apply_get(&reply);
    assert_eq!(focus.focus(), Some(FocusTarget::PointerRoot));
    assert_eq!(focus.revert_to(), Some(RevertTo::PointerRoot));
    let reply = GetInputFocusReply {
        sequence: 4,
        revert_to: RevertTo::None as u8,
        focus: 0,
    };
    focus.apply_get(&reply);
    assert_eq!(focus.focus(), Some(FocusTarget::None));
    assert_eq!(focus.revert_to(), Some(RevertTo::None));
}

#[test]
fn malformed_truncated_and_boundary_input_packets_are_rejected() {
    let mut out = Vec::new();
    request::grab_pointer(
        &mut out,
        false,
        1,
        0x3fff,
        0,
        1,
        0,
        0,
        0,
        false,
    )
    .unwrap();
    assert_eq!(out.len(), 24);
    out.clear();
    assert!(matches!(
        request::grab_keyboard(&mut out, false, 1, 0, 0, 2, false),
        Err(EncodeError::InvalidValue {
            field: "keyboard_mode",
            value: 2
        })
    ));
    assert!(matches!(
        request::set_modifier_mapping(&mut out, 0, &[], false),
        Err(EncodeError::InvalidValue {
            field: "keycodes_per_modifier",
            value: 0
        })
    ));
    assert!(matches!(
        request::get_keyboard_mapping(&mut out, 0, 1, false),
        Err(EncodeError::InvalidValue {
            field: "first_keycode",
            value: 0
        })
    ));
    out.clear();
    request::get_keyboard_mapping(&mut out, 1, 255, false).unwrap();
    assert_eq!(out, [101, 0, 2, 0, 1, 255, 0, 0]);

    let full_query = {
        let mut b = vec![0u8; 32];
        b[0] = 1;
        b[1] = 1;
        b[2..4].copy_from_slice(&5u16.to_le_bytes());
        b[8..12].copy_from_slice(&0x100u32.to_le_bytes());
        b[24..26].copy_from_slice(&0xffffu16.to_le_bytes());
        b
    };
    assert!(matches!(
        decode_query_pointer_reply(&full_query[..31]),
        Err(DecodeError::Truncated {
            packet: PacketKind::Reply,
            needed: 32,
            available: 31
        })
    ));
    let mut bad_mask = full_query;
    bad_mask[24..26].copy_from_slice(&0x2000u16.to_le_bytes());
    assert!(matches!(
        decode_query_pointer_reply(&bad_mask),
        Err(DecodeError::InvalidValue {
            field: "mask",
            value: 0x2000
        })
    ));

    let mut focus = vec![0u8; 32];
    focus[0] = 1;
    focus[1] = 3;
    assert!(matches!(
        decode_get_input_focus_reply(&focus),
        Err(DecodeError::InvalidValue {
            field: "revert_to",
            value: 3
        })
    ));

    let mut grab = grab_reply(9, 0);
    assert!(matches!(
        decode_grab_keyboard_reply(&grab[..31]),
        Err(DecodeError::Truncated {
            packet: PacketKind::Reply,
            needed: 32,
            available: 31
        })
    ));
    grab[0] = 2;
    assert!(matches!(
        decode_grab_pointer_reply(&grab),
        Err(DecodeError::InvalidPacketType {
            packet: PacketKind::Reply,
            value: 2
        })
    ));
    grab[0] = 1;
    grab[4..8].copy_from_slice(&1u32.to_le_bytes());
    grab.resize(36, 0);
    assert!(matches!(
        decode_set_modifier_mapping_reply(&grab),
        Err(DecodeError::InvalidLength {
            packet: PacketKind::Reply,
            ..
        })
    ));

    let mut modifier = vec![0u8; 32];
    modifier[0] = 1;
    modifier[1] = 1;
    modifier[4..8].copy_from_slice(&1u32.to_le_bytes());
    modifier.resize(36, 0);
    assert!(matches!(
        decode_get_modifier_mapping_reply(&modifier),
        Err(DecodeError::InvalidLength {
            packet: PacketKind::Reply,
            ..
        })
    ));

    let too_many_rows = vec![0u8; 32 + 1024];
    let mut rows = too_many_rows;
    rows[0] = 1;
    rows[1] = 1;
    rows[4..8].copy_from_slice(&256u32.to_le_bytes());
    assert!(matches!(
        decode_get_keyboard_mapping_reply(&rows),
        Err(DecodeError::InvalidValue {
            field: "length_words",
            value: 256
        })
    ));
}

fn grab_reply(sequence: u16, status: u8) -> Vec<u8> {
    let mut packet = vec![0u8; 32];
    packet[0] = 1;
    packet[1] = status;
    packet[2..4].copy_from_slice(&sequence.to_le_bytes());
    packet
}
