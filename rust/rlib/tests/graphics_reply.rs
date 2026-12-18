use xenus_rlib::error::DecodeError;
use xenus_rlib::graphics::{
    Rectangle, Rgb, ShapeExtentsReply, ShapeOrdering, ShapeRectanglesReply, ShapeVersion,
};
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
fn color_replies_decode_and_validate_lengths() {
    let mut b = reply(0);
    u16le(&mut b, 2, 11);
    u16le(&mut b, 8, 0x1111);
    u16le(&mut b, 10, 0x2222);
    u16le(&mut b, 12, 0x3333);
    u32le(&mut b, 16, 0x1234_5678);
    assert_eq!(
        decode_alloc_color_reply(&b).unwrap(),
        AllocColorReply {
            sequence: 11,
            red: 0x1111,
            green: 0x2222,
            blue: 0x3333,
            pixel: 0x1234_5678,
        }
    );
    assert!(matches!(
        decode_alloc_color_reply(&reply(1)),
        Err(DecodeError::InvalidLength { .. })
    ));
    assert!(decode_alloc_color_reply(&b[..20]).is_err());

    let mut b = reply(0);
    u16le(&mut b, 2, 12);
    u32le(&mut b, 8, 0x00ff_00aa);
    u16le(&mut b, 12, 1);
    u16le(&mut b, 14, 2);
    u16le(&mut b, 16, 3);
    u16le(&mut b, 18, 4);
    u16le(&mut b, 20, 5);
    u16le(&mut b, 22, 6);
    assert_eq!(
        decode_alloc_named_color_reply(&b).unwrap(),
        AllocNamedColorReply {
            sequence: 12,
            pixel: 0x00ff_00aa,
            exact: Rgb {
                red: 1,
                green: 2,
                blue: 3,
            },
            visual: Rgb {
                red: 4,
                green: 5,
                blue: 6,
            },
        }
    );
    assert!(decode_alloc_named_color_reply(&b[..31]).is_err());

    let mut b = reply(0);
    u16le(&mut b, 2, 13);
    u16le(&mut b, 8, 10);
    u16le(&mut b, 10, 20);
    u16le(&mut b, 12, 30);
    u16le(&mut b, 14, 40);
    u16le(&mut b, 16, 50);
    u16le(&mut b, 18, 60);
    assert_eq!(
        decode_lookup_color_reply(&b).unwrap(),
        LookupColorReply {
            sequence: 13,
            exact: Rgb {
                red: 10,
                green: 20,
                blue: 30,
            },
            visual: Rgb {
                red: 40,
                green: 50,
                blue: 60,
            },
        }
    );
    assert!(decode_lookup_color_reply(&b[..32 - 1]).is_err());
}

#[test]
fn query_colors_reply_decodes_exact_length_and_overflow_cases() {
    let mut b = reply(4);
    u16le(&mut b, 2, 14);
    u16le(&mut b, 8, 2);
    for (i, color) in [(1u16, 2u16, 3u16), (4, 5, 6)].into_iter().enumerate() {
        let off = 32 + i * 8;
        u16le(&mut b, off, color.0);
        u16le(&mut b, off + 2, color.1);
        u16le(&mut b, off + 4, color.2);
        b[off + 6] = 0xff;
        b[off + 7] = 0xee;
    }
    assert_eq!(
        decode_query_colors_reply(&b).unwrap(),
        QueryColorsReply {
            sequence: 14,
            colors: vec![
                Rgb {
                    red: 1,
                    green: 2,
                    blue: 3,
                },
                Rgb {
                    red: 4,
                    green: 5,
                    blue: 6,
                },
            ],
        }
    );

    let mut empty = reply(0);
    u16le(&mut empty, 2, 15);
    u16le(&mut empty, 8, 0);
    assert_eq!(decode_query_colors_reply(&empty).unwrap().colors, vec![]);

    let mut short_claim = reply(4);
    u16le(&mut short_claim, 8, 1);
    assert!(matches!(
        decode_query_colors_reply(&short_claim),
        Err(DecodeError::InvalidLength { .. })
    ));

    let mut long_claim = reply(4);
    u16le(&mut long_claim, 8, 3);
    assert!(matches!(
        decode_query_colors_reply(&long_claim),
        Err(DecodeError::InvalidLength { .. })
    ));

    assert!(decode_query_colors_reply(&b[..b.len() - 1]).is_err());
    assert!(decode_query_colors_reply(&b[..10]).is_err());
}

#[test]
fn get_image_reply_decodes_depth_visual_and_payload() {
    let mut b = reply(1);
    b[1] = 24;
    u16le(&mut b, 2, 21);
    u32le(&mut b, 8, 0x12);
    b[32..36].copy_from_slice(&[9, 8, 7, 6]);
    assert_eq!(
        decode_get_image_reply(&b).unwrap(),
        GetImageReply {
            sequence: 21,
            depth: 24,
            visual: 0x12,
            data: &[9, 8, 7, 6],
        }
    );

    let mut b = reply(0);
    b[1] = 0;
    assert!(matches!(
        decode_get_image_reply(&b),
        Err(DecodeError::InvalidValue {
            field: "depth",
            value: 0,
        })
    ));

    let mut b = reply(1);
    b[1] = 1;
    assert!(decode_get_image_reply(&b[..35]).is_err());
}

fn sample_font_reply() -> Vec<u8> {
    let mut b = reply(12);
    b[1] = 0;
    u16le(&mut b, 2, 31);
    // min_bounds at 8
    for (i, v) in [1i16, 2, 3, 4, 5].into_iter().enumerate() {
        i16le(&mut b, 8 + i * 2, v);
    }
    u16le(&mut b, 18, 0x1234);
    // max_bounds at 24
    for (i, v) in [6i16, 7, 8, 9, 10].into_iter().enumerate() {
        i16le(&mut b, 24 + i * 2, v);
    }
    u16le(&mut b, 34, 0xabcd);
    u16le(&mut b, 40, 32);
    u16le(&mut b, 42, 126);
    u16le(&mut b, 44, 63);
    u16le(&mut b, 46, 1);
    b[48] = 1;
    b[49] = 1;
    b[50] = 2;
    b[51] = 1;
    i16le(&mut b, 52, -7);
    i16le(&mut b, 54, 9);
    u32le(&mut b, 56, 1);
    u32le(&mut b, 60, 0x41);
    u32le(&mut b, 64, 0x42);
    for (i, v) in [11i16, 12, 13, 14, 15].into_iter().enumerate() {
        i16le(&mut b, 68 + i * 2, v);
    }
    u16le(&mut b, 78, 0x4321);
    b
}

#[test]
fn query_font_reply_decodes_and_validates_structure() {
    let b = sample_font_reply();
    let decoded = decode_query_font_reply(&b).unwrap();
    assert_eq!(decoded.sequence, 31);
    assert_eq!(
        decoded.min_bounds,
        CharInfo {
            left_side_bearing: 1,
            right_side_bearing: 2,
            character_width: 3,
            ascent: 4,
            descent: 5,
            attributes: 0x1234,
        }
    );
    assert_eq!(
        decoded.max_bounds,
        CharInfo {
            left_side_bearing: 6,
            right_side_bearing: 7,
            character_width: 8,
            ascent: 9,
            descent: 10,
            attributes: 0xabcd,
        }
    );
    assert_eq!(decoded.min_char_or_byte2, 32);
    assert_eq!(decoded.max_char_or_byte2, 126);
    assert_eq!(decoded.default_char, 63);
    assert_eq!(decoded.draw_direction, FontDrawDirection::RightToLeft);
    assert_eq!(decoded.min_byte1, 1);
    assert_eq!(decoded.max_byte1, 2);
    assert!(decoded.all_chars_exist);
    assert_eq!(decoded.font_ascent, -7);
    assert_eq!(decoded.font_descent, 9);
    assert_eq!(
        decoded.properties,
        vec![FontProp {
            name: 0x41,
            value: 0x42,
        }]
    );
    assert_eq!(
        decoded.char_infos,
        vec![CharInfo {
            left_side_bearing: 11,
            right_side_bearing: 12,
            character_width: 13,
            ascent: 14,
            descent: 15,
            attributes: 0x4321,
        }]
    );

    let mut bad_dir = b.clone();
    bad_dir[48] = 2;
    assert!(matches!(
        decode_query_font_reply(&bad_dir),
        Err(DecodeError::InvalidValue {
            field: "draw_direction",
            value: 2
        })
    ));

    let mut bad_bool = b.clone();
    bad_bool[51] = 2;
    assert!(matches!(
        decode_query_font_reply(&bad_bool),
        Err(DecodeError::InvalidValue {
            field: "all_chars_exist",
            value: 2
        })
    ));

    let mut wrong_props = b.clone();
    u16le(&mut wrong_props, 46, 0);
    assert!(matches!(
        decode_query_font_reply(&wrong_props),
        Err(DecodeError::InvalidLength { .. })
    ));

    let mut wrong_chars = b.clone();
    u32le(&mut wrong_chars, 56, 0);
    assert!(matches!(
        decode_query_font_reply(&wrong_chars),
        Err(DecodeError::InvalidLength { .. })
    ));

    assert!(decode_query_font_reply(&b[..b.len() - 1]).is_err());
}

#[test]
fn shape_replies_decode_and_reject_malformed_values() {
    let mut b = reply(0);
    u16le(&mut b, 2, 41);
    u16le(&mut b, 8, 1);
    u16le(&mut b, 10, 1);
    assert_eq!(
        decode_shape_query_version_reply(&b).unwrap(),
        ShapeQueryVersionReply {
            sequence: 41,
            version: ShapeVersion { major: 1, minor: 1 },
        }
    );
    assert!(matches!(
        decode_shape_query_version_reply(&reply(1)),
        Err(DecodeError::InvalidLength { .. })
    ));

    let mut b = reply(0);
    u16le(&mut b, 2, 42);
    b[8] = 1;
    b[9] = 1;
    i16le(&mut b, 12, -3);
    i16le(&mut b, 14, 4);
    u16le(&mut b, 16, 100);
    u16le(&mut b, 18, 200);
    i16le(&mut b, 20, 5);
    i16le(&mut b, 22, -6);
    u16le(&mut b, 24, 7);
    u16le(&mut b, 26, 8);
    assert_eq!(
        decode_shape_query_extents_reply(&b).unwrap(),
        ShapeExtentsReply {
            sequence: 42,
            bounding_shaped: true,
            clip_shaped: true,
            bounding: Rectangle {
                x: -3,
                y: 4,
                width: 100,
                height: 200,
            },
            clip: Rectangle {
                x: 5,
                y: -6,
                width: 7,
                height: 8,
            },
        }
    );
    b[9] = 2;
    assert!(matches!(
        decode_shape_query_extents_reply(&b),
        Err(DecodeError::InvalidValue {
            field: "clip_shaped",
            value: 2
        })
    ));

    let mut b = reply(0);
    b[1] = 1;
    u16le(&mut b, 2, 43);
    assert_eq!(
        decode_shape_input_selected_reply(&b).unwrap(),
        ShapeInputSelectedReply {
            sequence: 43,
            enabled: true,
        }
    );
    b[1] = 2;
    assert!(matches!(
        decode_shape_input_selected_reply(&b),
        Err(DecodeError::InvalidValue {
            field: "enabled",
            value: 2
        })
    ));

    let mut b = reply(4);
    b[1] = 2;
    u16le(&mut b, 2, 44);
    u32le(&mut b, 8, 2);
    for (i, rect) in [
        Rectangle {
            x: 1,
            y: 2,
            width: 3,
            height: 4,
        },
        Rectangle {
            x: -5,
            y: 6,
            width: 7,
            height: 8,
        },
    ]
    .into_iter()
    .enumerate()
    {
        let off = 32 + i * 8;
        i16le(&mut b, off, rect.x);
        i16le(&mut b, off + 2, rect.y);
        u16le(&mut b, off + 4, rect.width);
        u16le(&mut b, off + 6, rect.height);
    }
    assert_eq!(
        decode_shape_get_rectangles_reply(&b).unwrap(),
        ShapeRectanglesReply {
            sequence: 44,
            ordering: ShapeOrdering::YXSorted,
            rectangles: vec![
                Rectangle {
                    x: 1,
                    y: 2,
                    width: 3,
                    height: 4,
                },
                Rectangle {
                    x: -5,
                    y: 6,
                    width: 7,
                    height: 8,
                },
            ],
        }
    );

    let mut bad_order = b.clone();
    bad_order[1] = 4;
    assert!(matches!(
        decode_shape_get_rectangles_reply(&bad_order),
        Err(DecodeError::InvalidValue {
            field: "ordering",
            value: 4
        })
    ));

    let mut bad_count = b.clone();
    u32le(&mut bad_count, 8, 1);
    assert!(matches!(
        decode_shape_get_rectangles_reply(&bad_count),
        Err(DecodeError::InvalidLength { .. })
    ));

    assert!(decode_shape_get_rectangles_reply(&b[..b.len() - 1]).is_err());
}

#[test]
fn all_stage5_reply_decoders_reject_every_truncation() {
    let font = sample_font_reply();
    let mut color = reply(0);
    u16le(&mut color, 8, 2);
    let mut named = reply(0);
    let mut lookup = reply(0);
    let mut colors = reply(2);
    u16le(&mut colors, 8, 1);
    let mut image = reply(1);
    image[1] = 24;
    let version = reply(0);
    let extents = reply(0);
    let input = reply(0);
    let mut rects = reply(2);
    u32le(&mut rects, 8, 1);
    // Ensure fixed-shape requests have valid nonzero lengths where needed.
    named[8] = 1;
    lookup[8] = 1;

    macro_rules! check {
        ($decoder:path, $packet:expr) => {{
            let packet = $packet;
            for n in 0..packet.len() {
                assert!(
                    $decoder(&packet[..n]).is_err(),
                    "truncated {} bytes accepted by {}",
                    n,
                    stringify!($decoder)
                );
            }
            let _ = $decoder(&packet).unwrap();
        }};
    }

    check!(decode_alloc_color_reply, color);
    check!(decode_alloc_named_color_reply, named);
    check!(decode_lookup_color_reply, lookup);
    check!(decode_query_colors_reply, colors);
    check!(decode_get_image_reply, image);
    check!(decode_query_font_reply, font);
    check!(decode_shape_query_version_reply, version);
    check!(decode_shape_query_extents_reply, extents);
    check!(decode_shape_input_selected_reply, input);
    check!(decode_shape_get_rectangles_reply, rects);
}
