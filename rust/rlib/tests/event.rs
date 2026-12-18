use xenus_rlib::error::{DecodeError, PacketKind};
use xenus_rlib::protocol::event::*;

fn p(kind: u8) -> [u8; 32] {
    let mut b = [0u8; 32];
    b[0] = kind;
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
fn key_press_decodes_wire_fields_and_send_event_bit() {
    let mut b = p(0x82);
    b[1] = 38;
    u16le(&mut b, 2, 0x1234);
    u32le(&mut b, 4, 0x1122_3344);
    u32le(&mut b, 8, 0x100);
    u32le(&mut b, 12, 0x200);
    u32le(&mut b, 16, 0x300);
    i16le(&mut b, 20, -5);
    i16le(&mut b, 22, 6);
    i16le(&mut b, 24, 7);
    i16le(&mut b, 26, -8);
    u16le(&mut b, 28, 0x0104);
    b[30] = 1;
    b[31] = 0xff; // padding is ignored
    match decode_event(&b).unwrap() {
        Event::KeyPress(ev) => {
            assert!(ev.send_event);
            assert_eq!(ev.detail, 38);
            assert_eq!(ev.sequence, 0x1234);
            assert_eq!(ev.time, 0x1122_3344);
            assert_eq!(ev.root, 0x100);
            assert_eq!(ev.event, 0x200);
            assert_eq!(ev.child, 0x300);
            assert_eq!((ev.root_x, ev.root_y), (-5, 6));
            assert_eq!((ev.event_x, ev.event_y), (7, -8));
            assert_eq!(ev.state, 0x0104);
            assert!(ev.same_screen);
        }
        other => panic!("unexpected event: {other:?}"),
    }
}

#[test]
fn key_release_button_motion_and_crossing_events_decode() {
    let mut b = p(3);
    b[1] = 9;
    assert!(matches!(
        decode_event(&b).unwrap(),
        Event::KeyRelease(KeyEvent { detail: 9, .. })
    ));

    let mut b = p(4);
    b[1] = 1;
    u32le(&mut b, 4, 99);
    assert!(matches!(
        decode_event(&b).unwrap(),
        Event::ButtonPress(ButtonEvent { detail: 1, time: 99, .. })
    ));

    let mut b = p(5);
    b[1] = 3;
    assert!(matches!(
        decode_event(&b).unwrap(),
        Event::ButtonRelease(ButtonEvent { detail: 3, .. })
    ));

    let mut b = p(6);
    b[1] = 1;
    u16le(&mut b, 28, 0x100);
    b[30] = 1;
    match decode_event(&b).unwrap() {
        Event::MotionNotify(ev) => {
            assert_eq!(ev.detail, 1);
            assert_eq!(ev.state, 0x100);
            assert!(ev.same_screen);
        }
        other => panic!("unexpected event: {other:?}"),
    }

    let mut b = p(7);
    b[1] = 5;
    u16le(&mut b, 2, 7);
    u32le(&mut b, 8, 0xabc);
    u32le(&mut b, 12, 0xdef);
    u32le(&mut b, 16, 0x111);
    i16le(&mut b, 20, 10);
    i16le(&mut b, 22, 20);
    i16le(&mut b, 24, 30);
    i16le(&mut b, 26, 40);
    u16le(&mut b, 28, 0x55);
    b[30] = 2; // normal, not while-grabbed
    b[31] = 3; // focus + same-screen
    match decode_event(&b).unwrap() {
        Event::EnterNotify(ev) => {
            assert_eq!(ev.detail, NotifyDetail::Pointer);
            assert_eq!(ev.sequence, 7);
            assert_eq!(ev.root, 0xabc);
            assert_eq!(ev.event, 0xdef);
            assert_eq!(ev.child, 0x111);
            assert_eq!(ev.mode, NotifyMode::Ungrab);
            assert!(ev.focus);
            assert!(ev.same_screen);
            assert_eq!(ev.root_x, 10);
            assert_eq!(ev.event_y, 40);
            assert_eq!(ev.state, 0x55);
        }
        other => panic!("unexpected event: {other:?}"),
    }

    let mut b = p(8);
    b[1] = 4;
    b[31] = 2;
    match decode_event(&b).unwrap() {
        Event::LeaveNotify(ev) => {
            assert_eq!(ev.detail, NotifyDetail::NonlinearVirtual);
            assert!(!ev.focus);
            assert!(ev.same_screen);
        }
        other => panic!("unexpected event: {other:?}"),
    }
}

#[test]
fn focus_keymap_and_expose_events_decode() {
    let mut b = p(9);
    b[1] = 7;
    u16le(&mut b, 2, 1);
    u32le(&mut b, 4, 0x222);
    b[8] = 3;
    match decode_event(&b).unwrap() {
        Event::FocusIn(ev) => {
            assert_eq!(ev.detail, NotifyDetail::None);
            assert_eq!(ev.event, 0x222);
            assert_eq!(ev.mode, NotifyMode::WhileGrabbed);
        }
        other => panic!("unexpected event: {other:?}"),
    }

    let mut b = p(10);
    b[8] = 0xff;
    assert!(matches!(
        decode_event(&b).unwrap(),
        Event::FocusOut(FocusEvent {
            mode: NotifyMode::Unknown(255),
            ..
        })
    ));

    let mut b = p(0x8b); // sent KeymapNotify
    for (i, slot) in b[1..].iter_mut().enumerate() {
        *slot = i as u8 + 1;
    }
    match decode_event(&b).unwrap() {
        Event::KeymapNotify(ev) => {
            assert!(ev.send_event);
            assert_eq!(ev.keys.len(), 31);
            assert_eq!(ev.keys[0], 1);
            assert_eq!(ev.keys[30], 31);
        }
        other => panic!("unexpected event: {other:?}"),
    }

    let mut b = p(12);
    u32le(&mut b, 4, 0x333);
    u16le(&mut b, 8, 1);
    u16le(&mut b, 10, 2);
    u16le(&mut b, 12, 300);
    u16le(&mut b, 14, 200);
    u16le(&mut b, 16, 4);
    match decode_event(&b).unwrap() {
        Event::Expose(ev) => {
            assert_eq!(ev.window, 0x333);
            assert_eq!((ev.x, ev.y), (1, 2));
            assert_eq!((ev.width, ev.height), (300, 200));
            assert_eq!(ev.count, 4);
        }
        other => panic!("unexpected event: {other:?}"),
    }
}

#[test]
fn graphics_noexpose_visibility_and_structural_events_decode() {
    let mut b = p(13);
    u32le(&mut b, 4, 1);
    u16le(&mut b, 8, 2);
    u16le(&mut b, 10, 3);
    u16le(&mut b, 12, 4);
    u16le(&mut b, 14, 5);
    u16le(&mut b, 16, 6);
    u16le(&mut b, 18, 7);
    b[20] = 8;
    match decode_event(&b).unwrap() {
        Event::GraphicsExpose(ev) => {
            assert_eq!(ev.drawable, 1);
            assert_eq!((ev.x, ev.y, ev.width, ev.height), (2, 3, 4, 5));
            assert_eq!(ev.minor_opcode, 6);
            assert_eq!(ev.count, 7);
            assert_eq!(ev.major_opcode, 8);
        }
        other => panic!("unexpected event: {other:?}"),
    }

    let mut b = p(14);
    u32le(&mut b, 4, 10);
    u16le(&mut b, 8, 62);
    b[10] = 66;
    match decode_event(&b).unwrap() {
        Event::NoExpose(ev) => {
            assert_eq!(ev.drawable, 10);
            assert_eq!(ev.minor_opcode, 62);
            assert_eq!(ev.major_opcode, 66);
        }
        other => panic!("unexpected event: {other:?}"),
    }

    let mut b = p(15);
    u32le(&mut b, 4, 11);
    b[8] = 1;
    match decode_event(&b).unwrap() {
        Event::VisibilityNotify(ev) => {
            assert_eq!(ev.window, 11);
            assert_eq!(ev.state, VisibilityState::PartiallyObscured);
        }
        other => panic!("unexpected event: {other:?}"),
    }

    let mut b = p(16);
    u32le(&mut b, 4, 20);
    u32le(&mut b, 8, 21);
    i16le(&mut b, 12, -1);
    i16le(&mut b, 14, 2);
    u16le(&mut b, 16, 300);
    u16le(&mut b, 18, 400);
    u16le(&mut b, 20, 3);
    b[22] = 1;
    match decode_event(&b).unwrap() {
        Event::CreateNotify(ev) => {
            assert_eq!((ev.parent, ev.window), (20, 21));
            assert_eq!((ev.x, ev.y), (-1, 2));
            assert_eq!((ev.width, ev.height, ev.border_width), (300, 400, 3));
            assert!(ev.override_redirect);
        }
        other => panic!("unexpected event: {other:?}"),
    }

    let mut b = p(17);
    u32le(&mut b, 4, 30);
    u32le(&mut b, 8, 31);
    match decode_event(&b).unwrap() {
        Event::DestroyNotify(ev) => {
            assert_eq!((ev.event, ev.window), (30, 31));
        }
        other => panic!("unexpected event: {other:?}"),
    }

    let mut b = p(18);
    u32le(&mut b, 4, 32);
    u32le(&mut b, 8, 33);
    b[12] = 1;
    match decode_event(&b).unwrap() {
        Event::UnmapNotify(ev) => {
            assert_eq!((ev.event, ev.window), (32, 33));
            assert!(ev.from_configure);
        }
        other => panic!("unexpected event: {other:?}"),
    }

    let mut b = p(19);
    u32le(&mut b, 4, 34);
    u32le(&mut b, 8, 35);
    b[12] = 1;
    match decode_event(&b).unwrap() {
        Event::MapNotify(ev) => {
            assert_eq!((ev.event, ev.window), (34, 35));
            assert!(ev.override_redirect);
        }
        other => panic!("unexpected event: {other:?}"),
    }

    let mut b = p(20);
    u32le(&mut b, 4, 36);
    u32le(&mut b, 8, 37);
    match decode_event(&b).unwrap() {
        Event::MapRequest(ev) => assert_eq!((ev.parent, ev.window), (36, 37)),
        other => panic!("unexpected event: {other:?}"),
    }

    let mut b = p(21);
    u32le(&mut b, 4, 40);
    u32le(&mut b, 8, 41);
    u32le(&mut b, 12, 42);
    i16le(&mut b, 16, -10);
    i16le(&mut b, 18, 20);
    b[20] = 1;
    match decode_event(&b).unwrap() {
        Event::ReparentNotify(ev) => {
            assert_eq!((ev.event, ev.window, ev.parent), (40, 41, 42));
            assert_eq!((ev.x, ev.y), (-10, 20));
            assert!(ev.override_redirect);
        }
        other => panic!("unexpected event: {other:?}"),
    }

    let mut b = p(22);
    u32le(&mut b, 4, 50);
    u32le(&mut b, 8, 51);
    u32le(&mut b, 12, 52);
    i16le(&mut b, 16, 1);
    i16le(&mut b, 18, 2);
    u16le(&mut b, 20, 100);
    u16le(&mut b, 22, 200);
    u16le(&mut b, 24, 3);
    b[26] = 1;
    match decode_event(&b).unwrap() {
        Event::ConfigureNotify(ev) => {
            assert_eq!((ev.event, ev.window, ev.above_sibling), (50, 51, 52));
            assert_eq!((ev.x, ev.y), (1, 2));
            assert_eq!((ev.width, ev.height, ev.border_width), (100, 200, 3));
            assert!(ev.override_redirect);
        }
        other => panic!("unexpected event: {other:?}"),
    }

    let mut b = p(23);
    b[1] = 4;
    u32le(&mut b, 4, 60);
    u32le(&mut b, 8, 61);
    u32le(&mut b, 12, 62);
    i16le(&mut b, 16, -3);
    i16le(&mut b, 18, 4);
    u16le(&mut b, 20, 640);
    u16le(&mut b, 22, 480);
    u16le(&mut b, 24, 5);
    u16le(&mut b, 26, 0x000f);
    match decode_event(&b).unwrap() {
        Event::ConfigureRequest(ev) => {
            assert_eq!(ev.stack_mode, StackMode::Opposite);
            assert_eq!((ev.parent, ev.window, ev.sibling), (60, 61, 62));
            assert_eq!((ev.x, ev.y), (-3, 4));
            assert_eq!((ev.width, ev.height, ev.border_width), (640, 480, 5));
            assert_eq!(ev.value_mask, 0x000f);
        }
        other => panic!("unexpected event: {other:?}"),
    }

    let mut b = p(24);
    u32le(&mut b, 4, 70);
    u32le(&mut b, 8, 71);
    i16le(&mut b, 12, -7);
    i16le(&mut b, 14, 8);
    match decode_event(&b).unwrap() {
        Event::GravityNotify(ev) => {
            assert_eq!((ev.event, ev.window), (70, 71));
            assert_eq!((ev.x, ev.y), (-7, 8));
        }
        other => panic!("unexpected event: {other:?}"),
    }

    let mut b = p(25);
    u32le(&mut b, 4, 80);
    u16le(&mut b, 8, 300);
    u16le(&mut b, 10, 200);
    match decode_event(&b).unwrap() {
        Event::ResizeRequest(ev) => {
            assert_eq!(ev.window, 80);
            assert_eq!((ev.width, ev.height), (300, 200));
        }
        other => panic!("unexpected event: {other:?}"),
    }

    let mut b = p(26);
    u32le(&mut b, 4, 90);
    u32le(&mut b, 8, 91);
    b[16] = 1;
    match decode_event(&b).unwrap() {
        Event::CirculateNotify(ev) => {
            assert_eq!((ev.event, ev.window), (90, 91));
            assert_eq!(ev.place, CirculatePlace::Bottom);
        }
        other => panic!("unexpected event: {other:?}"),
    }

    let mut b = p(27);
    u32le(&mut b, 4, 95);
    u32le(&mut b, 8, 96);
    b[16] = 0;
    match decode_event(&b).unwrap() {
        Event::CirculateRequest(ev) => {
            assert_eq!((ev.parent, ev.window), (95, 96));
            assert_eq!(ev.place, CirculatePlace::Top);
        }
        other => panic!("unexpected event: {other:?}"),
    }
}

#[test]
fn property_selection_colormap_client_message_and_mapping_decode() {
    let mut b = p(28);
    u32le(&mut b, 4, 100);
    u32le(&mut b, 8, 0x1f);
    u32le(&mut b, 12, 1234);
    b[16] = 1;
    match decode_event(&b).unwrap() {
        Event::PropertyNotify(ev) => {
            assert_eq!(ev.window, 100);
            assert_eq!(ev.atom, 0x1f);
            assert_eq!(ev.time, 1234);
            assert_eq!(ev.state, PropertyState::Deleted);
        }
        other => panic!("unexpected event: {other:?}"),
    }

    let mut b = p(29);
    u32le(&mut b, 4, 111);
    u32le(&mut b, 8, 112);
    u32le(&mut b, 12, 113);
    match decode_event(&b).unwrap() {
        Event::SelectionClear(ev) => {
            assert_eq!((ev.time, ev.owner, ev.selection), (111, 112, 113));
        }
        other => panic!("unexpected event: {other:?}"),
    }

    let mut b = p(30);
    u32le(&mut b, 4, 121);
    u32le(&mut b, 8, 122);
    u32le(&mut b, 12, 123);
    u32le(&mut b, 16, 124);
    u32le(&mut b, 20, 125);
    u32le(&mut b, 24, 126);
    match decode_event(&b).unwrap() {
        Event::SelectionRequest(ev) => {
            assert_eq!(
                (ev.time, ev.owner, ev.requestor, ev.selection, ev.target, ev.property),
                (121, 122, 123, 124, 125, 126)
            );
        }
        other => panic!("unexpected event: {other:?}"),
    }

    let mut b = p(31);
    u32le(&mut b, 4, 131);
    u32le(&mut b, 8, 132);
    u32le(&mut b, 12, 133);
    u32le(&mut b, 16, 134);
    u32le(&mut b, 20, 135);
    match decode_event(&b).unwrap() {
        Event::SelectionNotify(ev) => {
            assert_eq!(
                (ev.time, ev.requestor, ev.selection, ev.target, ev.property),
                (131, 132, 133, 134, 135)
            );
        }
        other => panic!("unexpected event: {other:?}"),
    }

    let mut b = p(32);
    u32le(&mut b, 4, 140);
    u32le(&mut b, 8, 141);
    b[12] = 1;
    b[13] = 1;
    match decode_event(&b).unwrap() {
        Event::ColormapNotify(ev) => {
            assert_eq!((ev.window, ev.colormap), (140, 141));
            assert!(ev.new);
            assert_eq!(ev.state, ColormapState::Installed);
        }
        other => panic!("unexpected event: {other:?}"),
    }

    let mut b = p(33);
    b[1] = 32;
    u16le(&mut b, 2, 2);
    u32le(&mut b, 4, 150);
    u32le(&mut b, 8, 151);
    u32le(&mut b, 12, 1);
    u32le(&mut b, 16, 2);
    u32le(&mut b, 20, 3);
    u32le(&mut b, 24, 4);
    u32le(&mut b, 28, 5);
    match decode_event(&b).unwrap() {
        Event::ClientMessage(ev) => {
            assert_eq!(ev.sequence, 2);
            assert_eq!(ev.window, 150);
            assert_eq!(ev.message_type, 151);
            assert_eq!(ev.data, ClientMessageData::Longs([1, 2, 3, 4, 5]));
        }
        other => panic!("unexpected event: {other:?}"),
    }

    let mut b = p(33);
    b[1] = 16;
    b[12..32].copy_from_slice(&[1, 0, 2, 0, 3, 0, 4, 0, 5, 0, 6, 0, 7, 0, 8, 0, 9, 0, 10, 0]);
    match decode_event(&b).unwrap() {
        Event::ClientMessage(ev) => {
            assert_eq!(
                ev.data,
                ClientMessageData::Shorts([1, 2, 3, 4, 5, 6, 7, 8, 9, 10])
            );
        }
        other => panic!("unexpected event: {other:?}"),
    }

    let mut b = p(33);
    b[1] = 8;
    for (i, slot) in b[12..32].iter_mut().enumerate() {
        *slot = i as u8;
    }
    match decode_event(&b).unwrap() {
        Event::ClientMessage(ev) => match ev.data {
            ClientMessageData::Bytes(bytes) => {
                assert_eq!(bytes[0], 0);
                assert_eq!(bytes[19], 19);
            }
            other => panic!("unexpected data: {other:?}"),
        },
        other => panic!("unexpected event: {other:?}"),
    }

    let mut b = p(34);
    b[1] = 2;
    b[4] = 8;
    b[5] = 4;
    b[6] = 0xff;
    match decode_event(&b).unwrap() {
        Event::MappingNotify(ev) => {
            assert_eq!(ev.request, MappingRequest::Pointer);
            assert_eq!(ev.first_keycode, 8);
            assert_eq!(ev.count, 4);
        }
        other => panic!("unexpected event: {other:?}"),
    }
}

#[test]
fn generic_event_validates_total_length_and_borrows_extra_data() {
    let mut packet = vec![0u8; 36];
    packet[0] = 35;
    packet[1] = 99;
    u16le(&mut packet, 2, 3);
    u32le(&mut packet, 4, 1);
    u16le(&mut packet, 8, 7);
    for (i, slot) in packet[10..32].iter_mut().enumerate() {
        *slot = 0x40 + i as u8;
    }
    u32le(&mut packet, 32, 0x1234_5678);
    match decode_event(&packet).unwrap() {
        Event::Generic(ev) => {
            assert!(!ev.send_event);
            assert_eq!(ev.extension, 99);
            assert_eq!(ev.sequence, 3);
            assert_eq!(ev.event_type, 7);
            assert_eq!(ev.fixed, &packet[10..32]);
            assert_eq!(ev.data.len(), 4);
            assert_eq!(ev.data, &[0x78, 0x56, 0x34, 0x12]);
        }
        other => panic!("unexpected event: {other:?}"),
    }

    let mut wrong = packet.clone();
    wrong[4..8].copy_from_slice(&2u32.to_le_bytes());
    assert_eq!(
        decode_event(&wrong).unwrap_err(),
        DecodeError::InvalidLength {
            packet: PacketKind::Event,
            expected: 40,
            actual: 36,
        }
    );

    let short_generic = [35u8; 4];
    assert_eq!(
        decode_event(&short_generic).unwrap_err(),
        DecodeError::Truncated {
            packet: PacketKind::Event,
            needed: 8,
            available: 4,
        }
    );
}

#[test]
fn unknown_extension_event_codes_are_preserved_without_payload() {
    let mut b = p(64);
    b[1] = 9;
    assert_eq!(
        decode_event(&b).unwrap(),
        Event::Unknown {
            code: 64,
            send_event: false,
        }
    );
    b[0] = 0xc0;
    assert_eq!(
        decode_event(&b).unwrap(),
        Event::Unknown {
            code: 64,
            send_event: true,
        }
    );
}

#[test]
fn malformed_events_are_rejected() {
    assert_eq!(
        decode_event(&[]).unwrap_err(),
        DecodeError::Truncated {
            packet: PacketKind::Event,
            needed: 32,
            available: 0,
        }
    );
    assert_eq!(
        decode_event(&[2u8; 31]).unwrap_err(),
        DecodeError::Truncated {
            packet: PacketKind::Event,
            needed: 32,
            available: 31,
        }
    );
    let mut long = [0u8; 33];
    long[0] = 12;
    assert_eq!(
        decode_event(&long).unwrap_err(),
        DecodeError::InvalidLength {
            packet: PacketKind::Event,
            expected: 32,
            actual: 33,
        }
    );
    assert_eq!(
        decode_event(&p(0)).unwrap_err(),
        DecodeError::InvalidPacketType {
            packet: PacketKind::Event,
            value: 0,
        }
    );
    assert_eq!(
        decode_event(&p(1)).unwrap_err(),
        DecodeError::InvalidPacketType {
            packet: PacketKind::Event,
            value: 1,
        }
    );
    for raw_type in [36u8, 63, 0xa4, 0xbf] {
        assert_eq!(
            decode_event(&p(raw_type)).unwrap_err(),
            DecodeError::InvalidPacketType {
                packet: PacketKind::Event,
                value: raw_type,
            }
        );
    }

    let mut b = p(19);
    b[12] = 2;
    assert_eq!(
        decode_event(&b).unwrap_err(),
        DecodeError::InvalidValue {
            field: "override_redirect",
            value: 2,
        }
    );

    let mut b = p(33);
    b[1] = 7;
    assert_eq!(
        decode_event(&b).unwrap_err(),
        DecodeError::InvalidValue {
            field: "format",
            value: 7,
        }
    );

    let mut b = p(7);
    b[31] = 4;
    assert_eq!(
        decode_event(&b).unwrap_err(),
        DecodeError::InvalidValue {
            field: "flags",
            value: 4,
        }
    );

    let mut b = p(2);
    b[30] = 2;
    assert_eq!(
        decode_event(&b).unwrap_err(),
        DecodeError::InvalidValue {
            field: "same_screen",
            value: 2,
        }
    );
}
