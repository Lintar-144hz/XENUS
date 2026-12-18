use xenus_rlib::error::EncodeError;
use xenus_rlib::protocol::request::*;

fn words(bytes: &[u8]) -> u16 {
    u16::from_le_bytes([bytes[2], bytes[3]])
}

#[test]
fn intern_atom_encodes_padded_name_and_data_byte() {
    let mut out = vec![0xaa, 0xbb];
    intern_atom(&mut out, b"WM_NAME", true, true).unwrap();
    assert_eq!(
        &out[2..],
        &[
            0x10, 0x01, 0x04, 0x00, 0x07, 0x00, 0x00, 0x00, b'W', b'M', b'_', b'N', b'A', b'M',
            b'E', 0x00,
        ]
    );
}

#[test]
fn intern_atom_rejects_an_overlong_name_without_touching_output() {
    let name = vec![b'a'; usize::from(u16::MAX) + 1];
    let mut out = vec![1, 2, 3];
    let err = intern_atom(&mut out, &name, false, true).unwrap_err();
    assert_eq!(
        err,
        EncodeError::FieldTooLong {
            field: "name",
            length: name.len(),
            max: usize::from(u16::MAX),
        }
    );
    assert_eq!(out, vec![1, 2, 3]);
}

#[test]
fn query_extension_uses_opcode_98_and_length_prefix() {
    let mut out = Vec::new();
    query_extension(&mut out, b"BIG-REQUESTS", true).unwrap();
    assert_eq!(out[0], 98);
    assert_eq!(out[1], 0);
    assert_eq!(words(&out), 5);
    assert_eq!(&out[4..6], &12u16.to_le_bytes());
    assert_eq!(&out[8..20], b"BIG-REQUESTS");
    assert_eq!(out.len(), 20);
}

#[test]
fn get_atom_name_and_geometry_are_two_word_requests() {
    let mut out = Vec::new();
    get_atom_name(&mut out, 0x1234_5678, true).unwrap();
    assert_eq!(out, [17, 0, 2, 0, 0x78, 0x56, 0x34, 0x12]);

    out.clear();
    get_geometry(&mut out, 0x0102_0304, true).unwrap();
    assert_eq!(out, [14, 0, 2, 0, 0x04, 0x03, 0x02, 0x01]);
}

#[test]
fn create_window_checks_value_mask_and_encodes_values() {
    let mut out = Vec::new();
    create_window(
        &mut out,
        CreateWindow {
            depth: 0,
            window: 1,
            parent: 0x100,
            x: -2,
            y: 3,
            width: 320,
            height: 240,
            border_width: 1,
            class: 1,
            visual: 0x21,
            value_mask: 0x0003,
            values: &[0x44, 0x1234_5678],
        },
        true,
    )
    .unwrap();
    assert_eq!(out[0], 1);
    assert_eq!(out[1], 0);
    assert_eq!(words(&out), 10);
    assert_eq!(
        &out[..40],
        &[
            1, 0, 10, 0, // opcode, depth, length
            1, 0, 0, 0, // window
            0, 1, 0, 0, // parent
            0xfe, 0xff, 3, 0, // x, y
            0x40, 0x01, 0xf0, 0x00, // width, height
            1, 0, 1, 0, // border, class
            0x21, 0, 0, 0, // visual
            3, 0, 0, 0, // value mask
            0x44, 0, 0, 0, // backing pixmap
            0x78, 0x56, 0x34, 0x12, // backing pixel
        ]
    );
    assert_eq!(out.len(), 40);

    out.clear();
    let err = create_window(
        &mut out,
        CreateWindow {
            depth: 0,
            window: 1,
            parent: 2,
            x: 0,
            y: 0,
            width: 1,
            height: 1,
            border_width: 0,
            class: 1,
            visual: 0,
            value_mask: 0x8000,
            values: &[],
        },
        true,
    )
    .unwrap_err();
    assert_eq!(
        err,
        EncodeError::InvalidValue {
            field: "value_mask",
            value: 0x8000,
        }
    );
    assert!(out.is_empty());

    let err = create_window(
        &mut out,
        CreateWindow {
            depth: 0,
            window: 1,
            parent: 2,
            x: 0,
            y: 0,
            width: 1,
            height: 1,
            border_width: 0,
            class: 1,
            visual: 0,
            value_mask: 0x0003,
            values: &[1],
        },
        true,
    )
    .unwrap_err();
    assert_eq!(
        err,
        EncodeError::ValueCountMismatch {
            field: "values",
            expected: 2,
            actual: 1,
        }
    );
}

#[test]
fn change_window_attributes_and_configure_window_validate_masks() {
    let mut out = Vec::new();
    change_window_attributes(&mut out, 7, 0x0800, &[0x0002_0401], true).unwrap();
    assert_eq!(out.len(), 16);
    assert_eq!(out[0], 2);
    assert_eq!(&out[4..8], &7u32.to_le_bytes());
    assert_eq!(&out[8..12], &0x0800u32.to_le_bytes());
    assert_eq!(&out[12..16], &0x0002_0401u32.to_le_bytes());

    out.clear();
    configure_window(&mut out, 7, 0x000f, &[1, 2, 300, 400], true).unwrap();
    assert_eq!(out[0], 12);
    assert_eq!(out[1], 0);
    assert_eq!(&out[2..4], &7u16.to_le_bytes());
    assert_eq!(&out[4..8], &7u32.to_le_bytes());
    assert_eq!(&out[8..10], &0x000fu16.to_le_bytes());
    assert_eq!(&out[10..12], &0u16.to_le_bytes());
    assert_eq!(&out[12..28], &[1, 0, 0, 0, 2, 0, 0, 0, 0x2c, 0x01, 0, 0, 0x90, 0x01, 0, 0]);

    let err = configure_window(&mut out, 7, 0x0080, &[0], true).unwrap_err();
    assert_eq!(
        err,
        EncodeError::InvalidValue {
            field: "value_mask",
            value: 0x0080,
        }
    );
    let err = change_window_attributes(&mut out, 7, 0, &[1], true).unwrap_err();
    assert_eq!(
        err,
        EncodeError::ValueCountMismatch {
            field: "values",
            expected: 0,
            actual: 1,
        }
    );
}

#[test]
fn change_property_handles_all_formats_and_padding() {
    let mut out = Vec::new();
    change_property(
        &mut out,
        10,
        11,
        12,
        0,
        32,
        &[0x44, 0x33, 0x22, 0x11, 0x88, 0x77, 0x66, 0x55],
        true,
    )
    .unwrap();
    assert_eq!(out[0], 18);
    assert_eq!(out[1], 0);
    assert_eq!(words(&out), 8);
    assert_eq!(&out[4..8], &10u32.to_le_bytes());
    assert_eq!(&out[8..12], &11u32.to_le_bytes());
    assert_eq!(&out[12..16], &12u32.to_le_bytes());
    assert_eq!(out[16], 32);
    assert_eq!(&out[20..24], &2u32.to_le_bytes());
    assert_eq!(&out[24..32], &[0x44, 0x33, 0x22, 0x11, 0x88, 0x77, 0x66, 0x55]);

    out.clear();
    change_property(&mut out, 10, 11, 12, 0, 8, &[1, 2, 3], true).unwrap();
    assert_eq!(words(&out), 7);
    assert_eq!(out[16], 8);
    assert_eq!(&out[20..24], &3u32.to_le_bytes());
    assert_eq!(&out[24..27], &[1, 2, 3]);
    assert_eq!(out[27], 0);

    let err = change_property(&mut out, 10, 11, 12, 0, 32, &[1, 2], true).unwrap_err();
    assert_eq!(
        err,
        EncodeError::InvalidDataLength {
            format: 32,
            length: 2,
        }
    );
    let err = change_property(&mut out, 10, 11, 12, 3, 8, &[1], true).unwrap_err();
    assert_eq!(err, EncodeError::InvalidValue { field: "mode", value: 3 });
    let err = change_property(&mut out, 10, 11, 12, 0, 4, &[1], true).unwrap_err();
    assert_eq!(err, EncodeError::InvalidFormat { format: 4 });
}

#[test]
fn large_property_uses_big_requests_only_when_enabled() {
    let data = vec![0x5a; 300_000];
    let mut out = vec![0xde, 0xad];
    let err = change_property(&mut out, 1, 2, 3, 0, 8, &data, false).unwrap_err();
    assert_eq!(err, EncodeError::BigRequestsRequired { words: 75_006 });
    assert_eq!(out, vec![0xde, 0xad]);

    change_property(&mut out, 1, 2, 3, 0, 8, &data, true).unwrap();
    assert_eq!(&out[..2], &[0xde, 0xad]);
    let packet = &out[2..];
    assert_eq!(packet[0], 18);
    assert_eq!(packet[1], 0);
    assert_eq!(&packet[2..4], &[0, 0]);
    assert_eq!(&packet[4..8], &75_007u32.to_le_bytes());
    assert_eq!(&packet[8..12], &1u32.to_le_bytes());
    assert_eq!(&packet[12..16], &2u32.to_le_bytes());
    assert_eq!(&packet[16..20], &3u32.to_le_bytes());
    assert_eq!(packet[20], 8);
    assert_eq!(&packet[24..28], &300_000u32.to_le_bytes());
    assert_eq!(packet.len(), 300_028);
    assert!(packet[28..].iter().all(|&b| b == 0x5a));
}

#[test]
fn property_delete_get_and_selection_requests_encode_expected_fields() {
    let mut out = Vec::new();
    delete_property(&mut out, 1, 2, true).unwrap();
    assert_eq!(out, [19, 0, 3, 0, 1, 0, 0, 0, 2, 0, 0, 0]);

    out.clear();
    get_property(&mut out, 1, 2, 3, 4, 5, true, true).unwrap();
    assert_eq!(out[0], 20);
    assert_eq!(out[1], 1);
    assert_eq!(words(&out), 6);
    assert_eq!(&out[4..8], &1u32.to_le_bytes());
    assert_eq!(&out[8..12], &2u32.to_le_bytes());
    assert_eq!(&out[12..16], &3u32.to_le_bytes());
    assert_eq!(&out[16..20], &4i32.to_le_bytes());
    assert_eq!(&out[20..24], &5i32.to_le_bytes());

    out.clear();
    set_selection_owner(&mut out, 6, 7, 8, true).unwrap();
    assert_eq!(out, [22, 0, 4, 0, 6, 0, 0, 0, 7, 0, 0, 0, 8, 0, 0, 0]);

    out.clear();
    get_selection_owner(&mut out, 7, true).unwrap();
    assert_eq!(out, [23, 0, 2, 0, 7, 0, 0, 0]);

    out.clear();
    convert_selection(&mut out, 1, 2, 3, 4, 5, true).unwrap();
    assert_eq!(out[0], 24);
    assert_eq!(words(&out), 6);
    assert_eq!(&out[4..24], &[1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 4, 0, 0, 0, 5, 0, 0, 0]);
}

#[test]
fn simple_window_and_pointer_requests_encode_headers() {
    let mut out = Vec::new();
    destroy_window(&mut out, 9, true).unwrap();
    assert_eq!(out, [4, 0, 2, 0, 9, 0, 0, 0]);

    out.clear();
    map_window(&mut out, 9, true).unwrap();
    assert_eq!(out, [8, 0, 2, 0, 9, 0, 0, 0]);

    out.clear();
    unmap_window(&mut out, 9, true).unwrap();
    assert_eq!(out, [10, 0, 2, 0, 9, 0, 0, 0]);

    out.clear();
    reparent_window(&mut out, 9, 10, -1, 2, true).unwrap();
    assert_eq!(out, [7, 0, 4, 0, 9, 0, 0, 0, 10, 0, 0, 0, 0xff, 0xff, 2, 0]);

    out.clear();
    query_tree(&mut out, 9, true).unwrap();
    assert_eq!(out, [15, 0, 2, 0, 9, 0, 0, 0]);

    out.clear();
    get_window_attributes(&mut out, 9, true).unwrap();
    assert_eq!(out, [3, 0, 2, 0, 9, 0, 0, 0]);

    out.clear();
    query_pointer(&mut out, 9, true).unwrap();
    assert_eq!(out, [38, 0, 2, 0, 9, 0, 0, 0]);

    out.clear();
    translate_coords(&mut out, 1, 2, -3, 4, true).unwrap();
    assert_eq!(out, [40, 0, 4, 0, 1, 0, 0, 0, 2, 0, 0, 0, 0xfd, 0xff, 4, 0]);

    out.clear();
    get_input_focus(&mut out, true).unwrap();
    assert_eq!(out, [43, 0, 1, 0]);

    out.clear();
    set_input_focus(&mut out, 2, 9, 123, true).unwrap();
    assert_eq!(out, [42, 2, 3, 0, 9, 0, 0, 0, 123, 0, 0, 0]);
    assert_eq!(
        set_input_focus(&mut out, 3, 9, 0, true).unwrap_err(),
        EncodeError::InvalidValue {
            field: "revert_to",
            value: 3,
        }
    );
}

#[test]
fn send_event_copies_a_full_wire_event_and_validates_type() {
    let mut event = [0u8; 32];
    event[0] = 28;
    event[8] = 0x42;
    let mut out = Vec::new();
    send_event(&mut out, true, 77, 0x1234_5678, &event, true).unwrap();
    assert_eq!(out.len(), 44);
    assert_eq!(out[0], 25);
    assert_eq!(out[1], 1);
    assert_eq!(words(&out), 11);
    assert_eq!(&out[4..8], &77u32.to_le_bytes());
    assert_eq!(&out[8..12], &0x1234_5678u32.to_le_bytes());
    assert_eq!(&out[12..44], &event);

    event[0] = 0;
    let err = send_event(&mut out, false, 77, 0, &event, true).unwrap_err();
    assert_eq!(
        err,
        EncodeError::InvalidValue {
            field: "event_type",
            value: 0,
        }
    );
}

#[test]
fn send_event_accepts_protocol_event_type_ranges_only() {
    let mut out = Vec::new();
    for raw_type in [2u8, 34, 35, 64, 127, 0x82, 0xa3, 0xc0, 0xff] {
        out.clear();
        let mut event = [0u8; 32];
        event[0] = raw_type;
        send_event(&mut out, false, 1, 0, &event, true).unwrap();
        assert_eq!(out.len(), 44);
        assert_eq!(out[12], raw_type);
    }

    for raw_type in [0u8, 1, 0x80, 0x81, 36, 63, 0xa4, 0xbf] {
        out.clear();
        let mut event = [0u8; 32];
        event[0] = raw_type;
        assert_eq!(
            send_event(&mut out, false, 1, 0, &event, true).unwrap_err(),
            EncodeError::InvalidValue {
                field: "event_type",
                value: u64::from(raw_type),
            }
        );
        assert!(out.is_empty());
    }
}

#[test]
fn create_window_validates_class_and_window_attribute_enums() {
    for class in [0u16, 1, 2] {
        let mut out = Vec::new();
        create_window(
            &mut out,
            CreateWindow {
                depth: 0,
                window: 1,
                parent: 2,
                x: 0,
                y: 0,
                width: 1,
                height: 1,
                border_width: 0,
                class,
                visual: 0,
                value_mask: 0,
                values: &[],
            },
            true,
        )
        .unwrap();
        assert_eq!(&out[22..24], &class.to_le_bytes());
    }

    for class in [3u16, u16::MAX] {
        let mut out = vec![0xaa];
        let err = create_window(
            &mut out,
            CreateWindow {
                depth: 0,
                window: 1,
                parent: 2,
                x: 0,
                y: 0,
                width: 1,
                height: 1,
                border_width: 0,
                class,
                visual: 0,
                value_mask: 0,
                values: &[],
            },
            true,
        )
        .unwrap_err();
        assert_eq!(
            err,
            EncodeError::InvalidValue {
                field: "class",
                value: u64::from(class),
            }
        );
        assert_eq!(out, vec![0xaa]);
    }

    let mut out = vec![0xaa];
    let err = create_window(
        &mut out,
        CreateWindow {
            depth: 0,
            window: 1,
            parent: 2,
            x: 0,
            y: 0,
            width: 1,
            height: 1,
            border_width: 0,
            class: 1,
            visual: 0,
            value_mask: 0x0010,
            values: &[11],
        },
        true,
    )
    .unwrap_err();
    assert_eq!(
        err,
        EncodeError::InvalidValue {
            field: "bit_gravity",
            value: 11,
        }
    );
    assert_eq!(out, vec![0xaa]);
}

#[test]
fn configure_window_validates_stack_mode_value() {
    let mut out = Vec::new();
    configure_window(&mut out, 7, 0x0041, &[5, 4], true).unwrap();
    assert_eq!(
        out,
        [
            12, 0, 5, 0, 7, 0, 0, 0, 0x41, 0, 0, 0, 5, 0, 0, 0, 4, 0, 0, 0
        ]
    );

    let mut out = vec![0xaa];
    let err = configure_window(&mut out, 7, 0x0041, &[5, 5], true).unwrap_err();
    assert_eq!(
        err,
        EncodeError::InvalidValue {
            field: "stack_mode",
            value: 5,
        }
    );
    assert_eq!(out, vec![0xaa]);
}

#[test]
fn change_window_attributes_validates_window_attribute_enums() {
    for (mask, value, field) in [
        (0x0010u32, 11u32, "bit_gravity"),
        (0x0020, 11, "win_gravity"),
        (0x0040, 3, "backing_store"),
        (0x0200, 2, "override_redirect"),
        (0x0400, 2, "save_under"),
    ] {
        let mut out = vec![0xaa];
        assert_eq!(
            change_window_attributes(&mut out, 7, mask, &[value], true).unwrap_err(),
            EncodeError::InvalidValue {
                field,
                value: u64::from(value),
            }
        );
        assert_eq!(out, vec![0xaa]);
    }

    let mut out = Vec::new();
    change_window_attributes(&mut out, 7, 0x0670, &[10, 10, 2, 1, 1], true).unwrap();
    assert_eq!(out.len(), 32);
}

#[test]
fn request_builder_rolls_back_when_dropped_or_abandoned() {
    fn abandon(out: &mut Vec<u8>) {
        let mut req = RequestBuilder::new(out, 18, 0);
        req.word(42);
        // Return without calling finish.
    }

    let mut out = Vec::new();
    get_input_focus(&mut out, true).unwrap();
    let snapshot = out.clone();

    {
        let mut req = RequestBuilder::new(&mut out, 25, 1);
        req.word(0x1122_3344);
        req.bytes_padded(&[1, 2, 3]);
    }
    assert_eq!(out, snapshot);

    abandon(&mut out);
    assert_eq!(out, snapshot);
}

#[test]
fn failed_builder_finish_and_failed_encoders_preserve_queued_requests() {
    let mut out = Vec::new();
    get_input_focus(&mut out, true).unwrap();
    let snapshot = out.clone();

    {
        let mut req = RequestBuilder::new(&mut out, 18, 0);
        req.bytes_padded(&vec![0u8; 4 * 65_535]);
        assert_eq!(
            req.finish(false).unwrap_err(),
            EncodeError::BigRequestsRequired { words: 65_536 }
        );
    }
    assert_eq!(out, snapshot);

    let err = create_window(
        &mut out,
        CreateWindow {
            depth: 0,
            window: 1,
            parent: 2,
            x: 0,
            y: 0,
            width: 1,
            height: 1,
            border_width: 0,
            class: 3,
            visual: 0,
            value_mask: 0,
            values: &[],
        },
        true,
    )
    .unwrap_err();
    assert_eq!(
        err,
        EncodeError::InvalidValue {
            field: "class",
            value: 3,
        }
    );
    assert_eq!(out, snapshot);

    let err = configure_window(&mut out, 7, 0x0040, &[5], true).unwrap_err();
    assert_eq!(
        err,
        EncodeError::InvalidValue {
            field: "stack_mode",
            value: 5,
        }
    );
    assert_eq!(out, snapshot);

    let mut event = [0u8; 32];
    event[0] = 36;
    let err = send_event(&mut out, false, 1, 0, &event, true).unwrap_err();
    assert_eq!(
        err,
        EncodeError::InvalidValue {
            field: "event_type",
            value: 36,
        }
    );
    assert_eq!(out, snapshot);

    let err = change_property(&mut out, 1, 2, 3, 0, 4, &[1], true).unwrap_err();
    assert_eq!(err, EncodeError::InvalidFormat { format: 4 });
    assert_eq!(out, snapshot);
}

#[test]
fn change_property_formats_8_16_and_32_have_exact_wire_bytes() {
    let mut out = Vec::new();
    change_property(
        &mut out,
        0x0102_0304,
        0x1112_1314,
        0x2122_2324,
        1,
        8,
        &[0xaa, 0xbb, 0xcc],
        true,
    )
    .unwrap();
    assert_eq!(
        out,
        [
            18, 1, 7, 0, 0x04, 0x03, 0x02, 0x01, 0x14, 0x13, 0x12, 0x11, 0x24, 0x23, 0x22, 0x21,
            8, 0, 0, 0, 3, 0, 0, 0, 0xaa, 0xbb, 0xcc, 0,
        ]
    );

    out.clear();
    change_property(
        &mut out,
        1,
        2,
        3,
        0,
        16,
        &[0x22, 0x11, 0x44, 0x33, 0x66, 0x55],
        true,
    )
    .unwrap();
    assert_eq!(
        out,
        [
            18, 0, 8, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 16, 0, 0, 0, 3, 0, 0, 0, 0x22, 0x11,
            0x44, 0x33, 0x66, 0x55, 0, 0,
        ]
    );

    out.clear();
    change_property(
        &mut out,
        1,
        2,
        3,
        0,
        32,
        &[0x44, 0x33, 0x22, 0x11, 0x88, 0x77, 0x66, 0x55],
        true,
    )
    .unwrap();
    assert_eq!(
        out,
        [
            18, 0, 8, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 32, 0, 0, 0, 2, 0, 0, 0, 0x44, 0x33,
            0x22, 0x11, 0x88, 0x77, 0x66, 0x55,
        ]
    );
}

#[test]
fn change_property_padding_lengths_have_exact_wire_bytes() {
    for (data, expected) in [
        (
            vec![],
            vec![
                18, 0, 6, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0,
            ],
        ),
        (
            vec![0xaa],
            vec![
                18, 0, 7, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 8, 0, 0, 0, 1, 0, 0, 0, 0xaa, 0,
                0, 0,
            ],
        ),
        (
            vec![0xaa, 0xbb],
            vec![
                18, 0, 7, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 8, 0, 0, 0, 2, 0, 0, 0, 0xaa, 0xbb,
                0, 0,
            ],
        ),
        (
            vec![0xaa, 0xbb, 0xcc],
            vec![
                18, 0, 7, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 8, 0, 0, 0, 3, 0, 0, 0, 0xaa, 0xbb,
                0xcc, 0,
            ],
        ),
    ] {
        let mut out = Vec::new();
        change_property(&mut out, 1, 2, 3, 0, 8, &data, true).unwrap();
        assert_eq!(out, expected);
    }
}

#[test]
fn big_requests_boundaries_have_exact_wire_bytes() {
    // 65534 body words still fits the standard 16-bit length (65535 total).
    let body_words = 65_534usize;
    let data_words = body_words - 5;
    let data = vec![0x5a; data_words * 4];
    let mut out = vec![0xde, 0xad];
    change_property(&mut out, 1, 2, 3, 0, 8, &data, true).unwrap();
    let mut expected = vec![0xde, 0xad, 18, 0, 0xff, 0xff];
    expected.extend_from_slice(&[1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 8, 0, 0, 0]);
    expected.extend_from_slice(&((data_words * 4) as u32).to_le_bytes());
    expected.extend_from_slice(&data);
    assert_eq!(out, expected);

    for body_words in [65_535usize, 65_536, 65_537] {
        let data_words = body_words - 5;
        let data = vec![0x5a; data_words * 4];
        let mut out = vec![0xde, 0xad];
        change_property(&mut out, 1, 2, 3, 0, 8, &data, true).unwrap();

        let total_words = (body_words + 2) as u32;
        let mut expected = vec![0xde, 0xad, 18, 0, 0, 0];
        expected.extend_from_slice(&total_words.to_le_bytes());
        expected.extend_from_slice(&[1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 8, 0, 0, 0]);
        expected.extend_from_slice(&((data_words * 4) as u32).to_le_bytes());
        expected.extend_from_slice(&data);
        assert_eq!(out, expected);
        assert_eq!(out.len(), 2 + (body_words + 2) * 4);

        if body_words == 65_535 {
            let mut rejected = vec![0xde, 0xad];
            assert_eq!(
                change_property(&mut rejected, 1, 2, 3, 0, 8, &data, false).unwrap_err(),
                EncodeError::BigRequestsRequired { words: 65_536 }
            );
            assert_eq!(rejected, vec![0xde, 0xad]);
        }
    }
}

#[test]
fn send_event_complete_request_has_exact_wire_bytes() {
    let mut event = [0u8; 32];
    for (i, byte) in event.iter_mut().enumerate() {
        *byte = 0x20 + i as u8;
    }
    event[0] = 28;
    let mut expected = vec![25, 1, 11, 0, 77, 0, 0, 0, 0x78, 0x56, 0x34, 0x12];
    expected.extend_from_slice(&event);

    let mut out = Vec::new();
    send_event(&mut out, true, 77, 0x1234_5678, &event, true).unwrap();
    assert_eq!(out, expected);
}
