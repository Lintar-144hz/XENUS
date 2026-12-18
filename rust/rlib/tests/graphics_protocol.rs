use xenus_rlib::graphics::{
    Arc, CoordMode, GcMask, ImageFormat, Point, Rectangle, Segment, ShapeKind, ShapeOp,
    ShapeOrdering,
};
use xenus_rlib::protocol::request;

fn unchanged_on_error<F>(call: F)
where
    F: FnOnce(&mut Vec<u8>) -> Result<(), xenus_rlib::error::EncodeError>,
{
    let mut out = vec![0xaa, 0xbb, 0xcc, 0xdd];
    assert!(call(&mut out).is_err());
    assert_eq!(out, vec![0xaa, 0xbb, 0xcc, 0xdd]);
}

#[test]
fn gc_requests_match_exact_wire_layout_and_validate_inputs() {
    let mut out = Vec::new();
    request::create_gc(
        &mut out,
        0x1111_1111,
        0x2222_2222,
        0x5,
        &[3, 0x1122_3344],
        false,
    )
    .unwrap();
    assert_eq!(
        out,
        vec![
            55, 0, 6, 0, 0x11, 0x11, 0x11, 0x11, 0x22, 0x22, 0x22, 0x22, 5, 0, 0, 0, 3, 0, 0, 0,
            0x44, 0x33, 0x22, 0x11,
        ]
    );

    out.clear();
    request::change_gc(&mut out, 0x3333_3333, 0x4, &[0x5566_7788], false).unwrap();
    assert_eq!(
        out,
        vec![
            56, 0, 4, 0, 0x33, 0x33, 0x33, 0x33, 4, 0, 0, 0, 0x88, 0x77, 0x66, 0x55,
        ]
    );

    out.clear();
    request::copy_gc(&mut out, 1, 2, 0x7f_ffff, false).unwrap();
    assert_eq!(
        out,
        vec![57, 0, 4, 0, 1, 0, 0, 0, 2, 0, 0, 0, 0xff, 0xff, 0x7f, 0]
    );

    out.clear();
    request::free_gc(&mut out, 0xabc, false).unwrap();
    assert_eq!(out, vec![60, 0, 2, 0, 0xbc, 0x0a, 0, 0]);

    unchanged_on_error(|b| request::create_gc(b, 1, 2, 0x8000_0000, &[], false));
    unchanged_on_error(|b| request::create_gc(b, 1, 2, 0x3, &[3], false));
    unchanged_on_error(|b| request::create_gc(b, 1, 2, 0x1, &[16], false));
    unchanged_on_error(|b| {
        request::create_gc(b, 1, 2, 1 << 4, &[u32::from(u16::MAX) + 1], false)
    });
    unchanged_on_error(|b| request::create_gc(b, 1, 2, 1 << 6, &[4], false));
    unchanged_on_error(|b| request::create_gc(b, 1, 2, 1 << 5, &[3], false));
    unchanged_on_error(|b| request::create_gc(b, 1, 2, 1 << 8, &[4], false));
    unchanged_on_error(|b| request::create_gc(b, 1, 2, 1 << 9, &[2], false));
    unchanged_on_error(|b| request::create_gc(b, 1, 2, 1 << 15, &[2], false));
    unchanged_on_error(|b| request::create_gc(b, 1, 2, 1 << 16, &[2], false));
    unchanged_on_error(|b| request::create_gc(b, 1, 2, 1 << 21, &[256], false));
    unchanged_on_error(|b| request::create_gc(b, 1, 2, 1 << 22, &[2], false));
    unchanged_on_error(|b| request::copy_gc(b, 1, 2, 0x8000_0000, false));
}

#[test]
fn pixmap_and_image_requests_match_exact_wire_layout() {
    let mut out = Vec::new();
    request::create_pixmap(&mut out, 0x1234, 0x5678, 24, 16, 8, false).unwrap();
    assert_eq!(
        out,
        vec![
            53, 24, 4, 0, 0x34, 0x12, 0, 0, 0x78, 0x56, 0, 0, 16, 0, 8, 0,
        ]
    );

    out.clear();
    request::free_pixmap(&mut out, 0x1234, false).unwrap();
    assert_eq!(out, vec![54, 0, 2, 0, 0x34, 0x12, 0, 0]);

    out.clear();
    request::put_image(
        &mut out,
        0x1111,
        0x2222,
        2,
        24,
        2,
        1,
        -1,
        2,
        0,
        &[9, 8, 7, 6, 5, 4, 3, 2],
        false,
    )
    .unwrap();
    assert_eq!(
        out,
        vec![
            72, 2, 8, 0, 0x11, 0x11, 0, 0, 0x22, 0x22, 0, 0, 2, 0, 1, 0, 0xff, 0xff, 2, 0, 0, 24,
            0, 0, 9, 8, 7, 6, 5, 4, 3, 2,
        ]
    );

    out.clear();
    request::put_image(&mut out, 1, 2, 0, 1, 9, 1, 0, 0, 3, &[0xab, 0xcd], false).unwrap();
    assert_eq!(
        out,
        vec![
            72, 0, 7, 0, 1, 0, 0, 0, 2, 0, 0, 0, 9, 0, 1, 0, 0, 0, 0, 0, 3, 1, 0, 0, 0xab, 0xcd,
            0, 0,
        ]
    );

    out.clear();
    request::get_image(&mut out, 0x1111, 2, -5, 7, 3, 4, 0x00ff_00ff, false).unwrap();
    assert_eq!(
        out,
        vec![
            73, 2, 5, 0, 0x11, 0x11, 0, 0, 0xfb, 0xff, 7, 0, 3, 0, 4, 0, 0xff, 0x00, 0xff, 0x00,
        ]
    );

    unchanged_on_error(|b| request::create_pixmap(b, 1, 2, 0, 1, 1, false));
    unchanged_on_error(|b| request::create_pixmap(b, 1, 2, 1, 0, 1, false));
    unchanged_on_error(|b| request::create_pixmap(b, 1, 2, 1, 1, 0, false));
    unchanged_on_error(|b| request::put_image(b, 1, 2, 3, 1, 1, 1, 0, 0, 0, &[1], false));
    unchanged_on_error(|b| request::put_image(b, 1, 2, 0, 2, 1, 1, 0, 0, 0, &[1], false));
    unchanged_on_error(|b| request::put_image(b, 1, 2, 2, 24, 1, 1, 0, 0, 1, &[1], false));
    unchanged_on_error(|b| request::put_image(b, 1, 2, 2, 24, 0, 1, 0, 0, 0, &[1], false));
    unchanged_on_error(|b| request::put_image(b, 1, 2, 2, 24, 1, 1, 0, 0, 0, &[], false));
    unchanged_on_error(|b| request::get_image(b, 1, 0, 0, 0, 1, 1, 0, false));
    unchanged_on_error(|b| request::get_image(b, 1, 3, 0, 0, 1, 1, 0, false));
    unchanged_on_error(|b| request::get_image(b, 1, 2, 0, 0, 0, 1, 0, false));
    unchanged_on_error(|b| request::get_image(b, 1, 2, 0, 0, 1, 0, 0, false));
}

#[test]
fn put_image_requires_big_requests_for_large_payload() {
    let data = vec![0u8; 262_144];
    let mut out = vec![1, 2, 3, 4];
    let result = request::put_image(&mut out, 1, 2, 2, 24, 1, 1, 0, 0, 0, &data, false);
    assert!(matches!(
        result,
        Err(xenus_rlib::error::EncodeError::BigRequestsRequired { .. })
    ));
    assert_eq!(out, vec![1, 2, 3, 4]);

    out.clear();
    request::put_image(&mut out, 1, 2, 2, 24, 1, 1, 0, 0, 0, &data, true).unwrap();
    assert_eq!(&out[0..8], &[72, 2, 0, 0, 0x07, 0x00, 0x01, 0x00]);
    assert_eq!(out.len(), 8 + 20 + data.len());
}

#[test]
fn clear_and_copy_requests_match_exact_wire_layout() {
    let mut out = Vec::new();
    request::clear_area(&mut out, true, 0x1234, -2, 3, 10, 20, false).unwrap();
    assert_eq!(
        out,
        vec![
            61, 1, 4, 0, 0x34, 0x12, 0, 0, 0xfe, 0xff, 3, 0, 10, 0, 20, 0,
        ]
    );

    out.clear();
    request::copy_area(&mut out, 1, 2, 3, -1, -2, 3, 4, 5, 6, false).unwrap();
    assert_eq!(
        out,
        vec![
            62, 0, 7, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 0xff, 0xff, 0xfe, 0xff, 3, 0, 4, 0,
            5, 0, 6, 0,
        ]
    );

    out.clear();
    request::copy_plane(&mut out, 1, 2, 3, -1, -2, 3, 4, 5, 6, 0x8000_0000, false).unwrap();
    assert_eq!(
        out,
        vec![
            63, 0, 8, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 0xff, 0xff, 0xfe, 0xff, 3, 0, 4, 0,
            5, 0, 6, 0, 0, 0, 0, 0x80,
        ]
    );

    unchanged_on_error(|b| request::copy_area(b, 1, 2, 3, 0, 0, 0, 0, 0, 1, false));
    unchanged_on_error(|b| request::copy_area(b, 1, 2, 3, 0, 0, 0, 0, 1, 0, false));
    unchanged_on_error(|b| request::copy_plane(b, 1, 2, 3, 0, 0, 0, 0, 1, 1, 0, false));
    unchanged_on_error(|b| request::copy_plane(b, 1, 2, 3, 0, 0, 0, 0, 1, 1, 3, false));
}

#[test]
fn drawing_requests_match_exact_wire_layout() {
    let points = [Point { x: 1, y: -1 }, Point { x: 2, y: 3 }];
    let rectangle = [Rectangle {
        x: -2,
        y: 5,
        width: 7,
        height: 9,
    }];
    let segment = [Segment {
        x1: 1,
        y1: 2,
        x2: 3,
        y2: 4,
    }];
    let arc = [Arc {
        x: 1,
        y: 2,
        width: 3,
        height: 4,
        angle1: 5,
        angle2: -6,
    }];

    let mut out = Vec::new();
    request::poly_point(&mut out, 0x10, 0x20, CoordMode::Previous.raw(), &points, false).unwrap();
    assert_eq!(
        out,
        vec![
            64, 1, 5, 0, 0x10, 0, 0, 0, 0x20, 0, 0, 0, 1, 0, 0xff, 0xff, 2, 0, 3, 0,
        ]
    );

    out.clear();
    request::poly_line(&mut out, 0x10, 0x20, CoordMode::Origin.raw(), &points, false).unwrap();
    assert_eq!(out[0], 65);
    assert_eq!(&out[1..4], &[0, 5, 0]);
    assert_eq!(&out[4..], &[0x10, 0, 0, 0, 0x20, 0, 0, 0, 1, 0, 0xff, 0xff, 2, 0, 3, 0]);

    out.clear();
    request::poly_segment(&mut out, 0x10, 0x20, &segment, false).unwrap();
    assert_eq!(
        out,
        vec![
            66, 0, 5, 0, 0x10, 0, 0, 0, 0x20, 0, 0, 0, 1, 0, 2, 0, 3, 0, 4, 0,
        ]
    );

    out.clear();
    request::poly_rectangle(&mut out, 0x10, 0x20, &rectangle, false).unwrap();
    assert_eq!(
        out,
        vec![
            67, 0, 5, 0, 0x10, 0, 0, 0, 0x20, 0, 0, 0, 0xfe, 0xff, 5, 0, 7, 0, 9, 0,
        ]
    );

    out.clear();
    request::poly_arc(&mut out, 0x10, 0x20, &arc, false).unwrap();
    assert_eq!(
        out,
        vec![
            68, 0, 6, 0, 0x10, 0, 0, 0, 0x20, 0, 0, 0, 1, 0, 2, 0, 3, 0, 4, 0, 5, 0, 0xfa, 0xff,
        ]
    );

    out.clear();
    request::fill_poly(&mut out, 0x10, 0x20, 2, 1, &points, false).unwrap();
    assert_eq!(
        out,
        vec![
            69, 0, 6, 0, 0x10, 0, 0, 0, 0x20, 0, 0, 0, 2, 1, 0, 0, 1, 0, 0xff, 0xff, 2, 0, 3, 0,
        ]
    );

    out.clear();
    request::poly_fill_rectangle(&mut out, 0x10, 0x20, &rectangle, false).unwrap();
    assert_eq!(out[0], 70);
    assert_eq!(out.len(), 20);
    assert_eq!(&out[12..], &[0xfe, 0xff, 5, 0, 7, 0, 9, 0]);

    out.clear();
    request::poly_fill_arc(&mut out, 0x10, 0x20, &arc, false).unwrap();
    assert_eq!(out[0], 71);
    assert_eq!(out.len(), 24);
    assert_eq!(&out[12..], &[1, 0, 2, 0, 3, 0, 4, 0, 5, 0, 0xfa, 0xff]);

    unchanged_on_error(|b| request::poly_point(b, 1, 2, 2, &points, false));
    unchanged_on_error(|b| request::poly_point(b, 1, 2, 0, &[], false));
    unchanged_on_error(|b| request::poly_line(b, 1, 2, 0, &[], false));
    unchanged_on_error(|b| request::poly_segment(b, 1, 2, &[], false));
    unchanged_on_error(|b| request::poly_rectangle(b, 1, 2, &[], false));
    unchanged_on_error(|b| request::poly_arc(b, 1, 2, &[], false));
    unchanged_on_error(|b| request::fill_poly(b, 1, 2, 3, 0, &points, false));
    unchanged_on_error(|b| request::fill_poly(b, 1, 2, 0, 2, &points, false));
    unchanged_on_error(|b| request::fill_poly(b, 1, 2, 0, 0, &[], false));
    unchanged_on_error(|b| request::poly_fill_rectangle(b, 1, 2, &[], false));
    unchanged_on_error(|b| request::poly_fill_arc(b, 1, 2, &[], false));
}

#[test]
fn font_and_text_requests_match_exact_wire_layout() {
    let mut out = Vec::new();
    request::image_text8(&mut out, 0x11, 0x22, 3, -4, b"abc", false).unwrap();
    assert_eq!(
        out,
        vec![
            76, 3, 5, 0, 0x11, 0, 0, 0, 0x22, 0, 0, 0, 3, 0, 0xfc, 0xff, b'a', b'b', b'c', 0,
        ]
    );

    out.clear();
    request::image_text16(&mut out, 0x11, 0x22, 3, -4, &[0x0041, 0x1234], false).unwrap();
    assert_eq!(
        out,
        vec![
            77, 2, 5, 0, 0x11, 0, 0, 0, 0x22, 0, 0, 0, 3, 0, 0xfc, 0xff, 0, 0x41, 0x12, 0x34,
        ]
    );

    out.clear();
    request::image_text16(&mut out, 1, 2, 0, 0, &[0x0041], false).unwrap();
    assert_eq!(
        out,
        vec![77, 1, 5, 0, 1, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0x41, 0, 0]
    );

    out.clear();
    request::open_font(&mut out, 0x1234, b"fixed", false).unwrap();
    assert_eq!(
        out,
        vec![
            45, 0, 5, 0, 0x34, 0x12, 0, 0, 5, 0, 0, 0, b'f', b'i', b'x', b'e', b'd', 0, 0, 0,
        ]
    );

    out.clear();
    request::close_font(&mut out, 0x1234, false).unwrap();
    assert_eq!(out, vec![46, 0, 2, 0, 0x34, 0x12, 0, 0]);

    out.clear();
    request::query_font(&mut out, 0x1234, false).unwrap();
    assert_eq!(out, vec![47, 0, 2, 0, 0x34, 0x12, 0, 0]);

    unchanged_on_error(|b| request::image_text8(b, 1, 2, 0, 0, &[], false));
    unchanged_on_error(|b| request::image_text16(b, 1, 2, 0, 0, &[], false));
    let too_long = [0u8; 256];
    unchanged_on_error(|b| request::image_text8(b, 1, 2, 0, 0, &too_long, false));
    let too_long16 = [0u16; 256];
    unchanged_on_error(|b| request::image_text16(b, 1, 2, 0, 0, &too_long16, false));
    unchanged_on_error(|b| request::open_font(b, 1, b"", false));
}

#[test]
fn color_requests_match_exact_wire_layout() {
    let mut out = Vec::new();
    request::alloc_color(&mut out, 0x1234, 0x1122, 0x3344, 0x5566, false).unwrap();
    assert_eq!(
        out,
        vec![
            84, 0, 4, 0, 0x34, 0x12, 0, 0, 0x22, 0x11, 0x44, 0x33, 0x66, 0x55, 0, 0,
        ]
    );

    out.clear();
    request::alloc_named_color(&mut out, 0x1234, b"red", false).unwrap();
    assert_eq!(
        out,
        vec![
            85, 0, 4, 0, 0x34, 0x12, 0, 0, 3, 0, 0, 0, b'r', b'e', b'd', 0,
        ]
    );

    out.clear();
    request::free_colors(&mut out, 0x1234, 0xff, &[1, 2], false).unwrap();
    assert_eq!(
        out,
        vec![
            88, 0, 5, 0, 0x34, 0x12, 0, 0, 0xff, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0,
        ]
    );

    out.clear();
    request::query_colors(&mut out, 0x1234, &[7, 8], false).unwrap();
    assert_eq!(
        out,
        vec![
            91, 0, 4, 0, 0x34, 0x12, 0, 0, 7, 0, 0, 0, 8, 0, 0, 0,
        ]
    );

    out.clear();
    request::lookup_color(&mut out, 0x1234, b"blue", false).unwrap();
    assert_eq!(
        out,
        vec![
            92, 0, 4, 0, 0x34, 0x12, 0, 0, 4, 0, 0, 0, b'b', b'l', b'u', b'e',
        ]
    );

    unchanged_on_error(|b| request::alloc_named_color(b, 1, b"", false));
    unchanged_on_error(|b| request::lookup_color(b, 1, b"", false));
    unchanged_on_error(|b| request::free_colors(b, 1, 0, &[], false));
    unchanged_on_error(|b| request::query_colors(b, 1, &[], false));
}

#[test]
fn shape_requests_match_exact_wire_layout() {
    let opcode = 0x80u8;
    let mut out = Vec::new();
    request::shape_query_version(&mut out, opcode, false).unwrap();
    assert_eq!(out, vec![0x80, 0, 1, 0]);

    out.clear();
    request::shape_rectangles(
        &mut out,
        0x80,
        ShapeOp::Union.raw(),
        ShapeKind::Bounding.raw(),
        ShapeOrdering::YXSorted.raw(),
        0x1234,
        -1,
        2,
        &[Rectangle {
            x: 3,
            y: 4,
            width: 5,
            height: 6,
        }],
        false,
    )
    .unwrap();
    assert_eq!(
        out,
        vec![
            0x80, 1, 6, 0, 1, 0, 2, 0, 0x34, 0x12, 0, 0, 0xff, 0xff, 2, 0, 3, 0, 4, 0, 5, 0, 6, 0,
        ]
    );

    out.clear();
    request::shape_mask(
        &mut out,
        0x80,
        ShapeOp::Intersect.raw(),
        ShapeKind::Clip.raw(),
        0x1234,
        7,
        8,
        0x5678,
        false,
    )
    .unwrap();
    assert_eq!(
        out,
        vec![
            0x80, 2, 5, 0, 2, 1, 0, 0, 0x34, 0x12, 0, 0, 7, 0, 8, 0, 0x78, 0x56, 0, 0,
        ]
    );

    out.clear();
    request::shape_combine(
        &mut out,
        0x80,
        ShapeOp::Subtract.raw(),
        ShapeKind::Bounding.raw(),
        ShapeKind::Input.raw(),
        0x1234,
        1,
        -2,
        0x5678,
        false,
    )
    .unwrap();
    assert_eq!(
        out,
        vec![
            0x80, 3, 5, 0, 3, 0, 2, 0, 0x34, 0x12, 0, 0, 1, 0, 0xfe, 0xff, 0x78, 0x56, 0, 0,
        ]
    );

    out.clear();
    request::shape_offset(&mut out, 0x80, ShapeKind::Bounding.raw(), 0x1234, -3, 4, false)
        .unwrap();
    assert_eq!(
        out,
        vec![
            0x80, 4, 4, 0, 0, 0, 0, 0, 0x34, 0x12, 0, 0, 0xfd, 0xff, 4, 0,
        ]
    );

    out.clear();
    request::shape_query_extents(&mut out, 0x80, 0x1234, false).unwrap();
    assert_eq!(out, vec![0x80, 5, 2, 0, 0x34, 0x12, 0, 0]);

    out.clear();
    request::shape_select_input(&mut out, 0x80, 0x1234, true, false).unwrap();
    assert_eq!(out, vec![0x80, 6, 3, 0, 0x34, 0x12, 0, 0, 1, 0, 0, 0]);

    out.clear();
    request::shape_input_selected(&mut out, 0x80, 0x1234, false).unwrap();
    assert_eq!(out, vec![0x80, 7, 2, 0, 0x34, 0x12, 0, 0]);

    out.clear();
    request::shape_get_rectangles(&mut out, 0x80, 0x1234, ShapeKind::Clip.raw(), false).unwrap();
    assert_eq!(out, vec![0x80, 8, 3, 0, 0x34, 0x12, 0, 0, 1, 0, 0, 0]);

    unchanged_on_error(|b| request::shape_query_version(b, 127, false));
    unchanged_on_error(|b| {
        request::shape_rectangles(b, 128, 5, 0, 0, 1, 0, 0, &[], false)
    });
    unchanged_on_error(|b| {
        request::shape_rectangles(b, 128, 0, 3, 0, 1, 0, 0, &[], false)
    });
    unchanged_on_error(|b| {
        request::shape_rectangles(b, 128, 0, 0, 4, 1, 0, 0, &[], false)
    });
    unchanged_on_error(|b| request::shape_mask(b, 128, 5, 0, 1, 0, 0, 2, false));
    unchanged_on_error(|b| request::shape_offset(b, 128, 3, 1, 0, 0, false));
    unchanged_on_error(|b| request::shape_get_rectangles(b, 128, 1, 3, false));
}

#[test]
fn gc_mask_validation_is_shared_with_client_types() {
    assert_eq!(GcMask::ALL.bits(), 0x007f_ffff);
    assert!(GcMask::from_bits(0x0080_0000).is_err());
    assert_eq!(GcMask::default(), GcMask::EMPTY);
    assert_eq!(ImageFormat::ZPixmap.raw(), 2);
}
