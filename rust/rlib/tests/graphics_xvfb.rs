use std::time::Duration;

use xenus_rlib::client::{
    Client, ClientError, CreateWindowSpec, WindowAttributes,
};
use xenus_rlib::connection::{AuthSource, ConnectionOptions};
use xenus_rlib::graphics::{
    Arc, CoordMode, Drawable, GcFunction, GcValues, Image, ImageFormat, Point, PolyShape,
    Rectangle, Segment, ShapeKind, ShapeOp, ShapeOrdering,
};

fn connect_xvfb() -> Option<Client> {
    let options = ConnectionOptions {
        auth: AuthSource::default(),
        read_timeout: Some(Duration::from_secs(5)),
        write_timeout: Some(Duration::from_secs(5)),
    };
    match Client::connect_with_options(
        &xenus_rlib::connection::display::Display::from_env().ok()?,
        options,
    ) {
        Ok(client) => Some(client),
        Err(ClientError::Display(_)) => None,
        Err(err) => panic!("connect to Xvfb failed: {err}"),
    }
}

fn round_up_bits(bits: usize, pad: usize) -> usize {
    if bits == 0 {
        0
    } else {
        (bits + pad - 1) / pad * pad
    }
}

fn z_stride(width: u16, bpp: u8, pad: u8) -> usize {
    let pad = usize::from(pad);
    let row_bits = round_up_bits(usize::from(width) * usize::from(bpp), pad);
    row_bits / 8
}

fn read_pixel(data: &[u8], stride: usize, bpp: u8, x: u16, y: u16) -> u32 {
    let bpp = usize::from(bpp);
    let bit = usize::from(x) * bpp;
    let start = usize::from(y) * stride + bit / 8;
    let shift = bit % 8;
    let mut word = 0u128;
    for i in 0..8 {
        if let Some(byte) = data.get(start + i) {
            word |= u128::from(*byte) << (i * 8);
        }
    }
    let mask = if bpp == 32 {
        u128::from(u32::MAX)
    } else {
        (1u128 << bpp) - 1
    };
    ((word >> shift) & mask) as u32
}

fn write_pixel(data: &mut [u8], stride: usize, bpp: u8, x: u16, y: u16, pixel: u32) {
    let bpp = usize::from(bpp);
    let base_bit = usize::from(y) * stride * 8 + usize::from(x) * bpp;
    for bit in 0..bpp {
        let index = base_bit + bit;
        let byte = index / 8;
        let mask = 1u8 << (index % 8);
        if (pixel >> bit) & 1 != 0 {
            data[byte] |= mask;
        } else {
            data[byte] &= !mask;
        }
    }
}

fn read_bit(data: &[u8], stride: usize, x: u16, y: u16) -> u32 {
    let index = usize::from(y) * stride * 8 + usize::from(x);
    u32::from((data[index / 8] >> (index % 8)) & 1)
}

#[test]
fn gc_pixmap_image_color_and_drawing_roundtrip_on_xvfb() {
    let Some(mut client) = connect_xvfb() else {
        return;
    };
    let depth = client.screen_info().root_depth;
    let format = *client
        .pixmap_format(depth)
        .expect("root depth must advertise a pixmap format");
    assert!(client.visuals(depth).is_some());
    assert_eq!(
        client.find_visual(client.root_visual()).map(|v| v.visual_id),
        Some(client.root_visual())
    );
    let cmap = client.default_colormap();

    let red = client.alloc_color(cmap, u16::MAX, 0, 0).unwrap();
    let green = client.alloc_color(cmap, 0, u16::MAX, 0).unwrap();
    let blue = client.alloc_color(cmap, 0, 0, u16::MAX).unwrap();
    assert_ne!(red.pixel, green.pixel);
    assert_ne!(green.pixel, blue.pixel);
    let colors = client.query_colors(cmap, &[red.pixel]).unwrap();
    assert_eq!(colors.colors.len(), 1);
    assert_eq!(
        (colors.colors[0].red, colors.colors[0].green, colors.colors[0].blue),
        (u16::MAX, 0, 0)
    );

    let named = client.alloc_named_color(cmap, b"red").unwrap();
    let looked = client.lookup_color(cmap, b"red").unwrap();
    assert_eq!(named.exact, looked.exact);
    client.free_colors(cmap, u32::MAX, &[named.pixel]).unwrap();

    let width = 64u16;
    let height = 48u16;
    let pixmap = client
        .create_pixmap(Drawable::Root, depth, width, height)
        .unwrap();
    assert_eq!(pixmap.depth(), depth);

    let base_gc = client
        .create_gc(
            pixmap.into(),
            &GcValues {
                function: Some(GcFunction::Copy),
                foreground: Some(red.pixel),
                plane_mask: Some(u32::MAX),
                graphics_exposures: Some(false),
                ..GcValues::default()
            },
        )
        .unwrap();
    client
        .poly_fill_rectangle(
            pixmap.into(),
            base_gc,
            &[Rectangle {
                x: 0,
                y: 0,
                width,
                height,
            }],
        )
        .unwrap();
    client
        .change_gc(
            base_gc,
            &GcValues {
                foreground: Some(blue.pixel),
                ..GcValues::default()
            },
        )
        .unwrap();
    client
        .poly_fill_rectangle(
            pixmap.into(),
            base_gc,
            &[Rectangle {
                x: 10,
                y: 10,
                width: 10,
                height: 10,
            }],
        )
        .unwrap();

    let stride = z_stride(width, format.bits_per_pixel, format.scanline_pad);
    let result = client
        .get_image(pixmap.into(), ImageFormat::ZPixmap, 0, 0, width, height, u32::MAX)
        .unwrap();
    assert_eq!(result.image.depth, depth);
    assert_eq!(result.image.data.len(), stride * usize::from(height));
    assert_eq!(
        read_pixel(&result.image.data, stride, format.bits_per_pixel, 2, 2),
        red.pixel
    );
    assert_eq!(
        read_pixel(&result.image.data, stride, format.bits_per_pixel, 15, 15),
        blue.pixel
    );

    // PutImage ZPixmap round-trip with an image narrower than its padded stride.
    let put_w = 3u16;
    let put_h = 2u16;
    let put_stride = z_stride(put_w, format.bits_per_pixel, format.scanline_pad);
    let mut put_data = vec![0u8; put_stride * usize::from(put_h)];
    for y in 0..put_h {
        for x in 0..put_w {
            let pixel = if (x + y) % 2 == 0 {
                green.pixel
            } else {
                blue.pixel
            };
            write_pixel(
                &mut put_data,
                put_stride,
                format.bits_per_pixel,
                x,
                y,
                pixel,
            );
        }
    }
    let image = Image::new(
        put_w,
        put_h,
        depth,
        ImageFormat::ZPixmap,
        0,
        put_data.clone(),
    );
    client.put_image(pixmap.into(), base_gc, &image, 20, 20).unwrap();
    let fetched = client
        .get_image(pixmap.into(), ImageFormat::ZPixmap, 20, 20, put_w, put_h, u32::MAX)
        .unwrap();
    assert_eq!(fetched.image.data, put_data);

    // Exercise every drawing request and copy path on a second scratch pixmap.
    let scratch = client
        .create_pixmap(Drawable::Root, depth, width, height)
        .unwrap();
    let draw_gc = client
        .create_gc(
            scratch.into(),
            &GcValues {
                function: Some(GcFunction::Copy),
                foreground: Some(green.pixel),
                background: Some(red.pixel),
                line_width: Some(1),
                ..GcValues::default()
            },
        )
        .unwrap();
    client
        .poly_fill_rectangle(
            scratch.into(),
            draw_gc,
            &[Rectangle {
                x: 0,
                y: 0,
                width,
                height,
            }],
        )
        .unwrap();
    client
        .poly_point(
            scratch.into(),
            draw_gc,
            CoordMode::Origin,
            &[Point { x: 2, y: 2 }],
        )
        .unwrap();
    client
        .poly_line(
            scratch.into(),
            draw_gc,
            CoordMode::Origin,
            &[Point { x: 4, y: 4 }, Point { x: 30, y: 4 }],
        )
        .unwrap();
    client
        .poly_segment(
            scratch.into(),
            draw_gc,
            &[Segment {
                x1: 4,
                y1: 8,
                x2: 30,
                y2: 8,
            }],
        )
        .unwrap();
    client
        .poly_rectangle(
            scratch.into(),
            draw_gc,
            &[Rectangle {
                x: 4,
                y: 12,
                width: 10,
                height: 10,
            }],
        )
        .unwrap();
    client
        .poly_arc(
            scratch.into(),
            draw_gc,
            &[Arc {
                x: 20,
                y: 12,
                width: 10,
                height: 10,
                angle1: 0,
                angle2: 90 * 64,
            }],
        )
        .unwrap();
    client
        .fill_poly(
            scratch.into(),
            draw_gc,
            PolyShape::Convex,
            CoordMode::Origin,
            &[
                Point { x: 4, y: 26 },
                Point { x: 14, y: 26 },
                Point { x: 9, y: 36 },
            ],
        )
        .unwrap();
    client
        .poly_fill_rectangle(
            scratch.into(),
            draw_gc,
            &[Rectangle {
                x: 20,
                y: 26,
                width: 8,
                height: 8,
            }],
        )
        .unwrap();
    client
        .poly_fill_arc(
            scratch.into(),
            draw_gc,
            &[Arc {
                x: 34,
                y: 26,
                width: 8,
                height: 8,
                angle1: 0,
                angle2: 360 * 64,
            }],
        )
        .unwrap();
    client
        .copy_area(
            scratch.into(),
            pixmap.into(),
            base_gc,
            20,
            26,
            0,
            0,
            8,
            8,
        )
        .unwrap();
    client
        .copy_plane(
            scratch.into(),
            pixmap.into(),
            base_gc,
            4,
            4,
            40,
            0,
            8,
            4,
            1,
        )
        .unwrap();
    let first = client
        .get_image(pixmap.into(), ImageFormat::ZPixmap, 0, 0, 8, 8, u32::MAX)
        .unwrap();
    assert_eq!(
        read_pixel(
            &first.image.data,
            z_stride(8, format.bits_per_pixel, format.scanline_pad),
            format.bits_per_pixel,
            2,
            2
        ),
        green.pixel
    );

    let scratch_image = client
        .get_image(scratch.into(), ImageFormat::ZPixmap, 0, 0, width, height, u32::MAX)
        .unwrap();
    assert_eq!(
        read_pixel(
            &scratch_image.image.data,
            z_stride(width, format.bits_per_pixel, format.scanline_pad),
            format.bits_per_pixel,
            2,
            2
        ),
        green.pixel
    );
    assert_eq!(
        read_pixel(
            &scratch_image.image.data,
            z_stride(width, format.bits_per_pixel, format.scanline_pad),
            format.bits_per_pixel,
            24,
            29
        ),
        green.pixel
    );

    client.free_gc(draw_gc).unwrap();
    client.free_gc(base_gc).unwrap();
    client.free_pixmap(scratch).unwrap();
    client.free_pixmap(pixmap).unwrap();
}

#[test]
fn bitmap_put_image_left_padding_and_xy_get_image_roundtrip_on_xvfb() {
    let Some(mut client) = connect_xvfb() else {
        return;
    };
    let format = *client
        .pixmap_format(1)
        .expect("depth 1 pixmap format must be advertised");
    assert_eq!(format.bits_per_pixel, 1);
    let pixmap = client
        .create_pixmap(Drawable::Root, 1, 16, 8)
        .unwrap();
    let gc = client
        .create_gc(
            pixmap.into(),
            &GcValues {
                function: Some(GcFunction::Copy),
                foreground: Some(1),
                background: Some(0),
                plane_mask: Some(1),
                ..GcValues::default()
            },
        )
        .unwrap();

    let bitmap_width = 5u16;
    let bitmap_left_pad = 3u8;
    let bitmap_stride = z_stride(
        bitmap_width,
        format.bits_per_pixel,
        format.scanline_pad,
    );
    let mut bitmap_data = vec![0u8; bitmap_stride];
    let pattern = [1u8, 0, 1, 1, 0];
    for (x, bit) in pattern.iter().enumerate() {
        if *bit != 0 {
            let bit_index = usize::from(bitmap_left_pad) + x;
            bitmap_data[bit_index / 8] |= 1u8 << (bit_index % 8);
        }
    }
    let bitmap = Image::new(
        bitmap_width,
        1,
        1,
        ImageFormat::Bitmap,
        bitmap_left_pad,
        bitmap_data,
    );
    client.put_image(pixmap.into(), gc, &bitmap, 2, 0).unwrap();

    let fetched = client
        .get_image(pixmap.into(), ImageFormat::ZPixmap, 2, 0, bitmap_width, 1, 1)
        .unwrap();
    let stride = z_stride(
        bitmap_width,
        format.bits_per_pixel,
        format.scanline_pad,
    );
    assert_eq!(fetched.image.data.len(), stride);
    for (x, bit) in pattern.iter().enumerate() {
        assert_eq!(read_bit(&fetched.image.data, stride, x as u16, 0), u32::from(*bit));
    }

    let xy = client
        .get_image(pixmap.into(), ImageFormat::XYPixmap, 0, 0, 16, 1, 1)
        .unwrap();
    assert_eq!(xy.image.depth, 1);
    let xy_stride = z_stride(16, 1, client.setup().scanline_pad);
    assert_eq!(xy.image.data.len(), xy_stride);
    for x in 0..16u16 {
        let expected = if (2..7).contains(&x) {
            u32::from(pattern[usize::from(x - 2)])
        } else {
            0
        };
        assert_eq!(read_pixel(&xy.image.data, xy_stride, 1, x, 0), expected);
    }

    client.free_gc(gc).unwrap();
    client.free_pixmap(pixmap).unwrap();
}

#[test]
fn core_font_query_text_and_window_clear_roundtrip_on_xvfb() {
    let Some(mut client) = connect_xvfb() else {
        return;
    };
    let depth = client.screen_info().root_depth;
    let pixmap = client
        .create_pixmap(Drawable::Root, depth, 64, 32)
        .unwrap();
    let black = client.alloc_color(client.default_colormap(), 0, 0, 0).unwrap();
    let white = client
        .alloc_color(client.default_colormap(), u16::MAX, u16::MAX, u16::MAX)
        .unwrap();

    let font = client.open_font(b"fixed").unwrap();
    let info = client.query_font(font).unwrap();
    assert!(info.max_char_or_byte2 >= info.min_char_or_byte2);
    assert!(info.font_ascent >= 0);
    assert!(!info.char_infos.is_empty());

    let gc = client
        .create_gc(
            pixmap.into(),
            &GcValues {
                function: Some(GcFunction::Copy),
                foreground: Some(white.pixel),
                background: Some(black.pixel),
                font: Some(font.raw()),
                ..GcValues::default()
            },
        )
        .unwrap();
    client
        .poly_fill_rectangle(
            pixmap.into(),
            gc,
            &[Rectangle {
                x: 0,
                y: 0,
                width: 64,
                height: 32,
            }],
        )
        .unwrap();
    client.put_image(
        pixmap.into(),
        gc,
        &Image::new(
            64,
            32,
            depth,
            ImageFormat::ZPixmap,
            0,
            {
                let format = *client.pixmap_format(depth).unwrap();
                let stride = z_stride(64, format.bits_per_pixel, format.scanline_pad);
                let mut data = vec![0u8; stride * 32];
                for y in 0..32 {
                    for x in 0..64 {
                        write_pixel(
                            &mut data,
                            stride,
                            format.bits_per_pixel,
                            x,
                            y,
                            black.pixel,
                        );
                    }
                }
                data
            },
        ),
        0,
        0,
    )
    .unwrap();
    client.image_text8(pixmap.into(), gc, 4, 20, b"Hi").unwrap();
    client
        .image_text16(pixmap.into(), gc, 24, 20, &[u16::from(b'H'), u16::from(b'i')])
        .unwrap();
    let drawn = client
        .get_image(pixmap.into(), ImageFormat::ZPixmap, 0, 0, 64, 32, u32::MAX)
        .unwrap();
    let format = *client.pixmap_format(depth).unwrap();
    let stride = z_stride(64, format.bits_per_pixel, format.scanline_pad);
    let mut changed = false;
    for y in 0..32u16 {
        for x in 0..64u16 {
            if read_pixel(&drawn.image.data, stride, format.bits_per_pixel, x, y) == white.pixel {
                changed = true;
            }
        }
    }
    assert!(changed, "text drawing should mark pixels foreground");

    let window = client
        .create_window(
            client.root(),
            &CreateWindowSpec {
                width: 32,
                height: 24,
                attributes: WindowAttributes {
                    override_redirect: Some(true),
                    background_pixel: Some(black.pixel),
                    ..WindowAttributes::default()
                },
                ..CreateWindowSpec::default()
            },
        )
        .unwrap();
    client.map_window(window).unwrap();
    let _ = client.get_geometry(window).unwrap();
    let window_gc = client
        .create_gc(
            window.into(),
            &GcValues {
                function: Some(GcFunction::Copy),
                foreground: Some(white.pixel),
                ..GcValues::default()
            },
        )
        .unwrap();
    client
        .poly_fill_rectangle(
            window.into(),
            window_gc,
            &[Rectangle {
                x: 0,
                y: 0,
                width: 32,
                height: 24,
            }],
        )
        .unwrap();
    let filled = client
        .get_image(window.into(), ImageFormat::ZPixmap, 0, 0, 32, 24, u32::MAX)
        .unwrap();
    let wstride = z_stride(32, format.bits_per_pixel, format.scanline_pad);
    assert_eq!(
        read_pixel(&filled.image.data, wstride, format.bits_per_pixel, 4, 4),
        white.pixel
    );
    client.clear_area(window, false, 4, 4, 8, 8).unwrap();
    let cleared = client
        .get_image(window.into(), ImageFormat::ZPixmap, 0, 0, 32, 24, u32::MAX)
        .unwrap();
    assert_eq!(
        read_pixel(&cleared.image.data, wstride, format.bits_per_pixel, 6, 6),
        black.pixel
    );

    client.free_gc(window_gc).unwrap();
    client.destroy_window(window).unwrap();
    client.free_gc(gc).unwrap();
    client.close_font(font).unwrap();
    client.free_pixmap(pixmap).unwrap();
}

#[test]
fn shape_extension_roundtrip_when_xvfb_advertises_it() {
    let Some(mut client) = connect_xvfb() else {
        return;
    };
    let version = match client.query_shape_version() {
        Ok(Some(version)) => version,
        Ok(None) => return,
        Err(err) => panic!("SHAPE query failed on Xvfb: {err}"),
    };
    assert_eq!(version.major, 1);
    assert_eq!(client.query_shape().unwrap(), Some(version));

    let window = client
        .create_window(
            client.root(),
            &CreateWindowSpec {
                width: 50,
                height: 40,
                attributes: WindowAttributes {
                    override_redirect: Some(true),
                    ..WindowAttributes::default()
                },
                ..CreateWindowSpec::default()
            },
        )
        .unwrap();
    let other = client
        .create_window(
            client.root(),
            &CreateWindowSpec {
                width: 20,
                height: 20,
                ..CreateWindowSpec::default()
            },
        )
        .unwrap();

    client
        .shape_rectangles(
            window,
            ShapeKind::Bounding,
            ShapeOp::Set,
            ShapeOrdering::Unsorted,
            &[Rectangle {
                x: 2,
                y: 3,
                width: 10,
                height: 12,
            }],
            0,
            0,
        )
        .unwrap();
    let extents = client.shape_query_extents(window).unwrap();
    assert!(extents.bounding_shaped);
    assert_eq!(extents.bounding.width, 10);
    assert_eq!(extents.bounding.height, 12);
    let rects = client
        .shape_get_rectangles(window, ShapeKind::Bounding)
        .unwrap();
    assert!(!rects.rectangles.is_empty());
    assert_eq!(rects.rectangles[0].width, 10);
    assert_eq!(rects.rectangles[0].height, 12);

    client
        .shape_offset(window, ShapeKind::Bounding, 5, 5)
        .unwrap();
    let moved = client.shape_query_extents(window).unwrap();
    assert_eq!(moved.bounding.x, extents.bounding.x + 5);

    client
        .shape_rectangles(
            other,
            ShapeKind::Bounding,
            ShapeOp::Set,
            ShapeOrdering::Unsorted,
            &[Rectangle {
                x: 0,
                y: 0,
                width: 5,
                height: 5,
            }],
            0,
            0,
        )
        .unwrap();
    client
        .shape_combine(
            window,
            ShapeKind::Bounding,
            ShapeOp::Union,
            other,
            ShapeKind::Bounding,
            0,
            0,
        )
        .unwrap();

    let mask = client
        .create_pixmap(Drawable::Root, 1, 20, 20)
        .unwrap();
    let gc = client
        .create_gc(
            mask.into(),
            &GcValues {
                function: Some(GcFunction::Copy),
                foreground: Some(1),
                background: Some(0),
                plane_mask: Some(1),
                ..GcValues::default()
            },
        )
        .unwrap();
    let stride = z_stride(20, 1, client.setup().scanline_pad);
    let data = vec![0xffu8; stride * 20];
    let image = Image::new(20, 20, 1, ImageFormat::ZPixmap, 0, data);
    client.put_image(mask.into(), gc, &image, 0, 0).unwrap();
    client
        .shape_mask(window, ShapeKind::Bounding, ShapeOp::Invert, mask, 0, 0)
        .unwrap();

    client.shape_select_input(window, true).unwrap();
    let selected = client.shape_input_selected(window).unwrap();
    assert!(selected.enabled);

    client.free_gc(gc).unwrap();
    client.free_pixmap(mask).unwrap();
    client.destroy_window(other).unwrap();
    client.destroy_window(window).unwrap();
}
