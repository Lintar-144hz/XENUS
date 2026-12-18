mod support;

use std::io::Write;
use std::os::unix::net::UnixStream;
use std::time::Duration;

use support::*;
use xenus_rlib::client::{Client, ClientError, CreateWindowSpec};
use xenus_rlib::connection::{AuthSource, ConnectionError, ConnectionOptions};
use xenus_rlib::error::ServerErrorCode;
use xenus_rlib::graphics::*;
use xenus_rlib::protocol::request;

fn options() -> ConnectionOptions {
    ConnectionOptions {
        auth: AuthSource::None,
        read_timeout: Some(Duration::from_secs(2)),
        write_timeout: Some(Duration::from_secs(2)),
    }
}

fn connect(display: &xenus_rlib::connection::display::Display) -> Client {
    Client::connect_with_options(display, options()).unwrap()
}

fn wait_big_requests_query(stream: &mut UnixStream) {
    let query = read_request(stream);
    let mut expected = Vec::new();
    request::query_extension(&mut expected, b"BIG-REQUESTS", false).unwrap();
    assert_eq!(query, expected);
    stream.write_all(&query_extension_reply(1, false, 0)).unwrap();
}

fn next_request(stream: &mut UnixStream, opcode: u8) -> Vec<u8> {
    let request = read_request(stream);
    assert_eq!(request[0], opcode, "unexpected request opcode");
    request
}

fn reply(sequence: u16, words: u32) -> Vec<u8> {
    let mut b = vec![0u8; 32 + words as usize * 4];
    b[0] = 1;
    b[2..4].copy_from_slice(&sequence.to_le_bytes());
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

fn query_font_reply(sequence: u16) -> Vec<u8> {
    let mut b = reply(sequence, 7);
    u16le(&mut b, 2, sequence);
    u16le(&mut b, 40, 32);
    u16le(&mut b, 42, 126);
    u16le(&mut b, 44, 63);
    b[48] = 0;
    b[49] = 0;
    b[50] = 0;
    b[51] = 1;
    i16le(&mut b, 52, 7);
    i16le(&mut b, 54, 2);
    u32le(&mut b, 56, 0);
    b
}

fn get_image_reply(sequence: u16, data: &[u8]) -> Vec<u8> {
    assert_eq!(data.len() % 4, 0);
    let mut b = reply(sequence, (data.len() / 4) as u32);
    b[1] = 24;
    u16le(&mut b, 2, sequence);
    u32le(&mut b, 8, 0x21);
    b[32..32 + data.len()].copy_from_slice(data);
    b
}

#[test]
fn graphics_lifecycle_and_typed_client_operations() {
    let server = spawn_mock_server(move |mut stream| {
        let _setup = read_client_setup(&mut stream);
        stream
            .write_all(&setup_success(4096, 0x100, 1024, 768))
            .unwrap();
        wait_big_requests_query(&mut stream);

        next_request(&mut stream, 1); // create window seq2
        next_request(&mut stream, 53); // create pixmap seq3
        next_request(&mut stream, 55); // create gc seq4
        next_request(&mut stream, 56); // change gc seq5
        next_request(&mut stream, 57); // copy gc seq6
        next_request(&mut stream, 72); // put image seq7
        next_request(&mut stream, 73); // get image seq8
        stream.write_all(&get_image_reply(8, &[1, 2, 3, 4, 5, 6, 7, 8])).unwrap();

        next_request(&mut stream, 45); // open font seq10
        next_request(&mut stream, 47); // query font seq11
        stream.write_all(&query_font_reply(10)).unwrap();
        next_request(&mut stream, 46); // close font seq13

        next_request(&mut stream, 84); // alloc color seq14
        let mut b = reply(12, 0);
        b[1] = 0;
        u16le(&mut b, 8, 0x1111);
        u16le(&mut b, 10, 0x2222);
        u16le(&mut b, 12, 0x3333);
        u32le(&mut b, 16, 0x55);
        stream.write_all(&b).unwrap();

        next_request(&mut stream, 85); // alloc named seq16
        let mut b = reply(13, 0);
        u32le(&mut b, 8, 0x66);
        u16le(&mut b, 12, 1);
        u16le(&mut b, 14, 2);
        u16le(&mut b, 16, 3);
        u16le(&mut b, 18, 4);
        u16le(&mut b, 20, 5);
        u16le(&mut b, 22, 6);
        stream.write_all(&b).unwrap();

        next_request(&mut stream, 92); // lookup color seq18
        let mut b = reply(14, 0);
        u16le(&mut b, 8, 7);
        u16le(&mut b, 10, 8);
        u16le(&mut b, 12, 9);
        u16le(&mut b, 14, 10);
        u16le(&mut b, 16, 11);
        u16le(&mut b, 18, 12);
        stream.write_all(&b).unwrap();

        next_request(&mut stream, 91); // query colors seq20
        let mut b = reply(15, 2);
        u16le(&mut b, 8, 1);
        u16le(&mut b, 32, 13);
        u16le(&mut b, 34, 14);
        u16le(&mut b, 36, 15);
        stream.write_all(&b).unwrap();
        next_request(&mut stream, 88); // free colors seq22

        next_request(&mut stream, 61); // clear area seq23
        next_request(&mut stream, 62); // copy area seq24
        next_request(&mut stream, 63); // copy plane seq25
        next_request(&mut stream, 64); // poly point seq26
        next_request(&mut stream, 65); // poly line seq27
        next_request(&mut stream, 66); // poly segment seq28
        next_request(&mut stream, 67); // poly rectangle seq29
        next_request(&mut stream, 68); // poly arc seq30
        next_request(&mut stream, 69); // fill poly seq31
        next_request(&mut stream, 70); // poly fill rectangle seq32
        next_request(&mut stream, 71); // poly fill arc seq33
        next_request(&mut stream, 76); // image text8 seq34
        next_request(&mut stream, 77); // image text16 seq35

        next_request(&mut stream, 98); // query SHAPE extension seq36
        stream.write_all(&query_extension_reply(30, true, 0x80)).unwrap();
        let version = next_request(&mut stream, 0x80); // seq38
        assert_eq!(version[1], 0);
        let mut b = reply(31, 0);
        u16le(&mut b, 8, 1);
        u16le(&mut b, 10, 1);
        stream.write_all(&b).unwrap();

        let rects = next_request(&mut stream, 0x80); // seq40
        assert_eq!(rects[1], 1);
        let mask = next_request(&mut stream, 0x80); // seq41
        assert_eq!(mask[1], 2);
        let combine = next_request(&mut stream, 0x80); // seq42
        assert_eq!(combine[1], 3);
        let offset = next_request(&mut stream, 0x80); // seq43
        assert_eq!(offset[1], 4);
        let extents = next_request(&mut stream, 0x80); // seq44
        assert_eq!(extents[1], 5);
        let mut b = reply(36, 0);
        b[8] = 1;
        b[9] = 0;
        i16le(&mut b, 12, -1);
        i16le(&mut b, 14, 2);
        u16le(&mut b, 16, 10);
        u16le(&mut b, 18, 20);
        stream.write_all(&b).unwrap();

        let select = next_request(&mut stream, 0x80); // seq46
        assert_eq!(select[1], 6);
        let selected = next_request(&mut stream, 0x80); // seq47
        assert_eq!(selected[1], 7);
        let mut b = reply(38, 0);
        b[1] = 1;
        stream.write_all(&b).unwrap();
        let get_rect = next_request(&mut stream, 0x80); // seq49
        assert_eq!(get_rect[1], 8);
        let mut b = reply(39, 2);
        b[1] = 0;
        u32le(&mut b, 8, 1);
        i16le(&mut b, 32, 1);
        i16le(&mut b, 34, 2);
        u16le(&mut b, 36, 3);
        u16le(&mut b, 38, 4);
        stream.write_all(&b).unwrap();

        next_request(&mut stream, 60); // free gc seq51
        next_request(&mut stream, 54); // free pixmap seq52
        next_request(&mut stream, 4); // destroy window seq53
    });

    let mut client = connect(&server.display);
    assert_eq!(client.screen_info().root_depth, 24);
    assert_eq!(client.root_visual(), 0x21);
    assert_eq!(client.default_colormap(), 0x20);
    let format = client.pixmap_format(24).unwrap();
    assert_eq!(format.bits_per_pixel, 32);
    assert_eq!(format.scanline_pad, 32);
    assert!(client.pixmap_format(8).is_none());
    let visuals = client.visuals(24).unwrap();
    assert_eq!(visuals.len(), 1);
    assert_eq!(visuals[0].visual_id, 0x21);
    assert_eq!(client.find_visual(0x21).unwrap().visual_id, 0x21);
    assert!(client.find_visual(0x99).is_none());

    let window = client
        .create_window(0x100, &CreateWindowSpec::default())
        .unwrap();
    let pixmap = client
        .create_pixmap(window.into(), 24, 16, 16)
        .unwrap();
    assert_eq!(pixmap.depth(), 24);
    let gc = client
        .create_gc(
            window.into(),
            &GcValues {
                foreground: Some(0x00ff_ff00),
                function: Some(GcFunction::Copy),
                ..GcValues::default()
            },
        )
        .unwrap();
    assert_eq!(
        client
            .change_gc(
                gc,
                &GcValues {
                    line_width: Some(2),
                    ..GcValues::default()
                }
            )
            .unwrap(),
        5
    );
    assert_eq!(client.copy_gc(gc, gc, GcMask::ALL).unwrap(), 6);

    let pixels = vec![1, 2, 3, 4, 5, 6, 7, 8];
    let image = Image::new(2, 1, 24, ImageFormat::ZPixmap, 0, pixels.clone());
    assert_eq!(client.put_image(pixmap.into(), gc, &image, 0, 0).unwrap(), 7);
    let fetched = client
        .get_image(pixmap.into(), ImageFormat::ZPixmap, 0, 0, 2, 1, 0)
        .unwrap();
    assert_eq!(fetched.sequence, 8);
    assert_eq!(fetched.visual, 0x21);
    assert_eq!(fetched.image.data, pixels);

    let font = client.open_font(b"fixed").unwrap();
    assert_eq!(client.query_font(font).unwrap().sequence, 10);
    assert_eq!(client.close_font(font).unwrap(), 11);

    let allocated = client.alloc_color(0x21, 0x1111, 0x2222, 0x3333).unwrap();
    assert_eq!(allocated.sequence, 12);
    assert_eq!(allocated.pixel, 0x55);
    let named = client.alloc_named_color(0x21, b"red").unwrap();
    assert_eq!(named.sequence, 13);
    assert_eq!(named.pixel, 0x66);
    assert_eq!(named.exact, Rgb { red: 1, green: 2, blue: 3 });
    let looked = client.lookup_color(0x21, b"blue").unwrap();
    assert_eq!(looked.sequence, 14);
    assert_eq!(looked.visual, Rgb { red: 10, green: 11, blue: 12 });
    let colors = client.query_colors(0x21, &[0x55]).unwrap();
    assert_eq!(colors.sequence, 15);
    assert_eq!(colors.colors, vec![Rgb { red: 13, green: 14, blue: 15 }]);
    assert_eq!(client.free_colors(0x21, 0xff, &[0x55]).unwrap(), 16);

    let point = Point { x: 3, y: 4 };
    let rectangle = Rectangle { x: 1, y: 2, width: 3, height: 4 };
    let segment = Segment { x1: 0, y1: 1, x2: 2, y2: 3 };
    let arc = Arc { x: 0, y: 0, width: 5, height: 6, angle1: 0, angle2: 90 };
    assert_eq!(
        client.clear_area(window, false, 0, 0, 5, 5).unwrap(),
        17
    );
    assert_eq!(
        client
            .copy_area(pixmap.into(), pixmap.into(), gc, 0, 0, 1, 1, 2, 2)
            .unwrap(),
        18
    );
    assert_eq!(
        client
            .copy_plane(pixmap.into(), pixmap.into(), gc, 0, 0, 1, 1, 2, 2, 1)
            .unwrap(),
        19
    );
    assert_eq!(
        client
            .poly_point(pixmap.into(), gc, CoordMode::Origin, &[point])
            .unwrap(),
        20
    );
    assert_eq!(
        client
            .poly_line(pixmap.into(), gc, CoordMode::Origin, &[point])
            .unwrap(),
        21
    );
    assert_eq!(
        client.poly_segment(pixmap.into(), gc, &[segment]).unwrap(),
        22
    );
    assert_eq!(
        client.poly_rectangle(pixmap.into(), gc, &[rectangle]).unwrap(),
        23
    );
    assert_eq!(client.poly_arc(pixmap.into(), gc, &[arc]).unwrap(), 24);
    assert_eq!(
        client
            .fill_poly(pixmap.into(), gc, PolyShape::Convex, CoordMode::Origin, &[point])
            .unwrap(),
        25
    );
    assert_eq!(
        client
            .poly_fill_rectangle(pixmap.into(), gc, &[rectangle])
            .unwrap(),
        26
    );
    assert_eq!(
        client.poly_fill_arc(pixmap.into(), gc, &[arc]).unwrap(),
        27
    );
    assert_eq!(
        client
            .image_text8(pixmap.into(), gc, 0, 0, b"abc")
            .unwrap(),
        28
    );
    assert_eq!(
        client
            .image_text16(pixmap.into(), gc, 0, 0, &[0x0041])
            .unwrap(),
        29
    );

    assert_eq!(
        client.query_shape_version().unwrap(),
        Some(ShapeVersion { major: 1, minor: 1 })
    );
    assert_eq!(
        client.query_shape().unwrap(),
        Some(ShapeVersion { major: 1, minor: 1 })
    );
    assert_eq!(
        client
            .shape_rectangles(
                window,
                ShapeKind::Bounding,
                ShapeOp::Set,
                ShapeOrdering::Unsorted,
                &[rectangle],
                0,
                0,
            )
            .unwrap(),
        32
    );
    assert_eq!(
        client
            .shape_mask(window, ShapeKind::Bounding, ShapeOp::Union, pixmap, 0, 0)
            .unwrap(),
        33
    );
    assert_eq!(
        client
            .shape_combine(
                window,
                ShapeKind::Bounding,
                ShapeOp::Subtract,
                window,
                ShapeKind::Clip,
                0,
                0,
            )
            .unwrap(),
        34
    );
    assert_eq!(
        client
            .shape_offset(window, ShapeKind::Bounding, 1, 2)
            .unwrap(),
        35
    );
    let extents = client.shape_query_extents(window).unwrap();
    assert_eq!(extents.sequence, 36);
    assert!(extents.bounding_shaped);
    assert!(!extents.clip_shaped);
    assert_eq!(extents.bounding, Rectangle { x: -1, y: 2, width: 10, height: 20 });
    assert_eq!(
        client.shape_select_input(window, true).unwrap(),
        37
    );
    let selected = client.shape_input_selected(window).unwrap();
    assert_eq!(selected.sequence, 38);
    assert!(selected.enabled);
    let rectangles = client
        .shape_get_rectangles(window, ShapeKind::Bounding)
        .unwrap();
    assert_eq!(rectangles.sequence, 39);
    assert_eq!(rectangles.rectangles, vec![rectangle]);

    assert_eq!(client.free_gc(gc).unwrap(), 40);
    assert_eq!(client.free_pixmap(pixmap).unwrap(), 41);
    assert_eq!(client.destroy_window(window).unwrap(), 42);

    assert!(matches!(
        client.free_gc(gc),
        Err(ClientError::Resource(_))
    ));
    assert!(matches!(
        client.free_pixmap(pixmap),
        Err(ClientError::Resource(_))
    ));
    assert!(matches!(
        client.close_font(font),
        Err(ClientError::Resource(_))
    ));
    assert!(matches!(
        client.clear_area(window, false, 0, 0, 1, 1),
        Err(ClientError::Resource(_))
    ));
    assert!(matches!(
        client.destroy_window(window),
        Err(ClientError::Resource(_))
    ));
    server.finish();
}

#[test]
fn image_and_argument_validation_rejects_before_transmission() {
    let server = spawn_mock_server(move |mut stream| {
        let _setup = read_client_setup(&mut stream);
        stream
            .write_all(&setup_success(4096, 0x100, 1024, 768))
            .unwrap();
        wait_big_requests_query(&mut stream);
        next_request(&mut stream, 1); // create window seq2
        next_request(&mut stream, 53); // create pixmap seq3
        next_request(&mut stream, 55); // create gc seq4
        next_request(&mut stream, 60); // free gc seq5
        next_request(&mut stream, 54); // free pixmap seq6
        next_request(&mut stream, 4); // destroy window seq7
    });

    let mut client = connect(&server.display);
    let window = client
        .create_window(0x100, &CreateWindowSpec::default())
        .unwrap();
    let pixmap = client.create_pixmap(window.into(), 24, 16, 16).unwrap();
    let gc = client
        .create_gc(window.into(), &GcValues::default())
        .unwrap();

    assert!(matches!(
        client.create_pixmap(window.into(), 0, 1, 1),
        Err(ClientError::Graphics(GraphicsError::InvalidValue {
            field: "depth",
            value: 0
        }))
    ));
    assert!(matches!(
        client.create_pixmap(window.into(), 7, 1, 1),
        Err(ClientError::Graphics(GraphicsError::UnsupportedDepth { depth: 7 }))
    ));
    assert!(matches!(
        client.create_pixmap(window.into(), 24, 0, 1),
        Err(ClientError::Graphics(GraphicsError::InvalidDimensions {
            field: "width",
            value: 0
        }))
    ));
    assert!(matches!(
        client.create_pixmap(window.into(), 24, 1, 0),
        Err(ClientError::Graphics(GraphicsError::InvalidDimensions {
            field: "height",
            value: 0
        }))
    ));

    let put_err = |client: &mut Client, image: &Image| {
        client
            .put_image(pixmap.into(), gc, image, 0, 0)
            .unwrap_err()
    };
    assert!(matches!(
        put_err(
            &mut client,
            &Image::new(2, 1, 24, ImageFormat::ZPixmap, 0, vec![0; 7])
        ),
        ClientError::Graphics(GraphicsError::ImageLengthMismatch {
            expected: 8,
            actual: 7
        })
    ));
    assert!(matches!(
        put_err(
            &mut client,
            &Image::new(2, 1, 24, ImageFormat::ZPixmap, 1, vec![0; 8])
        ),
        ClientError::Graphics(GraphicsError::InvalidValue {
            field: "left_pad",
            value: 1
        })
    ));
    assert!(matches!(
        put_err(
            &mut client,
            &Image::new(9, 1, 24, ImageFormat::XYPixmap, 32, vec![0; 864])
        ),
        ClientError::Graphics(GraphicsError::InvalidValue {
            field: "left_pad",
            value: 32
        })
    ));
    assert!(matches!(
        put_err(
            &mut client,
            &Image::new(9, 1, 1, ImageFormat::Bitmap, 0, vec![0; 3])
        ),
        ClientError::Graphics(GraphicsError::ImageDepthMismatch {
            drawable: 24,
            image: 1
        })
    ));
    assert!(matches!(
        put_err(
            &mut client,
            &Image::new(1, 1, 24, ImageFormat::XYPixmap, 0, vec![0; 1])
        ),
        ClientError::Graphics(GraphicsError::ImageLengthMismatch {
            expected: 96,
            actual: 1
        })
    ));
    assert!(matches!(
        put_err(
            &mut client,
            &Image::new(1, 1, 8, ImageFormat::ZPixmap, 0, vec![0; 4])
        ),
        ClientError::Graphics(GraphicsError::ImageDepthMismatch {
            drawable: 24,
            image: 8
        })
    ));
    assert!(matches!(
        put_err(
            &mut client,
            &Image::new(1, 1, 1, ImageFormat::Bitmap, 0, vec![0; 4])
        ),
        ClientError::Graphics(GraphicsError::ImageDepthMismatch {
            drawable: 24,
            image: 1
        })
    ));
    assert!(matches!(
        put_err(
            &mut client,
            &Image::new(0, 1, 24, ImageFormat::ZPixmap, 0, vec![0; 4])
        ),
        ClientError::Graphics(GraphicsError::InvalidDimensions {
            field: "width",
            value: 0
        })
    ));
    assert!(matches!(
        put_err(
            &mut client,
            &Image::new(1, 0, 24, ImageFormat::ZPixmap, 0, vec![0; 4])
        ),
        ClientError::Graphics(GraphicsError::InvalidDimensions {
            field: "height",
            value: 0
        })
    ));
    assert!(matches!(
        put_err(
            &mut client,
            &Image::new(65535, 65535, 24, ImageFormat::ZPixmap, 0, vec![])
        ),
        ClientError::Graphics(GraphicsError::ImageLengthMismatch { actual: 0, .. })
    ));

    assert!(matches!(
        client.get_image(
            pixmap.into(),
            ImageFormat::Bitmap,
            0,
            0,
            1,
            1,
            0
        ),
        Err(ClientError::Graphics(GraphicsError::InvalidValue {
            field: "format",
            value: 0
        }))
    ));
    assert!(matches!(
        client.get_image(
            pixmap.into(),
            ImageFormat::ZPixmap,
            0,
            0,
            0,
            1,
            0
        ),
        Err(ClientError::Graphics(GraphicsError::InvalidDimensions {
            field: "width",
            value: 0
        }))
    ));

    assert!(matches!(
        client.image_text8(pixmap.into(), gc, 0, 0, b""),
        Err(ClientError::Graphics(GraphicsError::EmptyList { field: "text" }))
    ));
    assert!(matches!(
        client.image_text8(pixmap.into(), gc, 0, 0, &[0u8; 256]),
        Err(ClientError::Graphics(GraphicsError::TooManyItems {
            field: "text",
            count: 256,
            max: 255
        }))
    ));
    assert!(matches!(
        client.image_text16(pixmap.into(), gc, 0, 0, &[]),
        Err(ClientError::Graphics(GraphicsError::EmptyList { field: "text" }))
    ));
    assert!(matches!(
        client.image_text16(pixmap.into(), gc, 0, 0, &[0u16; 256]),
        Err(ClientError::Graphics(GraphicsError::TooManyItems {
            field: "text",
            count: 256,
            max: 255
        }))
    ));

    assert!(matches!(
        client.alloc_named_color(0x21, b""),
        Err(ClientError::Graphics(GraphicsError::EmptyList { field: "name" }))
    ));
    assert!(matches!(
        client.lookup_color(0x21, b""),
        Err(ClientError::Graphics(GraphicsError::EmptyList { field: "name" }))
    ));
    assert!(matches!(
        client.alloc_color(0, 0, 0, 0),
        Err(ClientError::Graphics(GraphicsError::InvalidValue {
            field: "colormap",
            value: 0
        }))
    ));
    assert!(matches!(
        client.free_colors(0x21, 0, &[]),
        Err(ClientError::Graphics(GraphicsError::EmptyList { field: "pixels" }))
    ));
    assert!(matches!(
        client.query_colors(0x21, &[]),
        Err(ClientError::Graphics(GraphicsError::EmptyList { field: "pixels" }))
    ));
    assert!(matches!(
        client.open_font(b""),
        Err(ClientError::Graphics(GraphicsError::EmptyList { field: "name" }))
    ));
    assert!(matches!(
        client.copy_area(pixmap.into(), pixmap.into(), gc, 0, 0, 0, 0, 0, 1),
        Err(ClientError::Encode(_))
    ));
    assert!(matches!(
        client.copy_plane(pixmap.into(), pixmap.into(), gc, 0, 0, 0, 0, 1, 1, 3),
        Err(ClientError::Encode(_))
    ));

    assert_eq!(client.free_gc(gc).unwrap(), 5);
    assert_eq!(client.free_pixmap(pixmap).unwrap(), 6);
    assert_eq!(client.destroy_window(window).unwrap(), 7);
    server.finish();
}

#[test]
fn shape_extension_absence_is_graceful_and_cached() {
    let server = spawn_mock_server(move |mut stream| {
        let _setup = read_client_setup(&mut stream);
        stream
            .write_all(&setup_success(4096, 0x100, 1024, 768))
            .unwrap();
        wait_big_requests_query(&mut stream);
        next_request(&mut stream, 1); // create window seq2
        let query = next_request(&mut stream, 98); // query SHAPE seq3
        assert_eq!(&query[8..13], b"SHAPE");
        stream.write_all(&query_extension_reply(3, false, 0)).unwrap();
        next_request(&mut stream, 4); // destroy window seq4
    });

    let mut client = connect(&server.display);
    let window = client
        .create_window(0x100, &CreateWindowSpec::default())
        .unwrap();
    assert_eq!(client.query_shape_version().unwrap(), None);
    assert!(matches!(
        client.shape_offset(window, ShapeKind::Bounding, 0, 0),
        Err(ClientError::Graphics(GraphicsError::ExtensionUnavailable {
            name: "SHAPE"
        }))
    ));
    assert_eq!(client.query_shape().unwrap(), None);
    assert_eq!(client.destroy_window(window).unwrap(), 4);
    server.finish();
}

#[test]
fn shape_extension_rejects_invalid_opcode_and_unsupported_version() {
    let server = spawn_mock_server(move |mut stream| {
        let _setup = read_client_setup(&mut stream);
        stream
            .write_all(&setup_success(4096, 0x100, 1024, 768))
            .unwrap();
        wait_big_requests_query(&mut stream);
        next_request(&mut stream, 98); // seq2
        stream.write_all(&query_extension_reply(2, true, 64)).unwrap();
    });
    let mut client = connect(&server.display);
    assert!(matches!(
        client.query_shape_version(),
        Err(ClientError::Graphics(GraphicsError::InvalidExtensionOpcode {
            value: 64
        }))
    ));
    server.finish();

    let server = spawn_mock_server(move |mut stream| {
        let _setup = read_client_setup(&mut stream);
        stream
            .write_all(&setup_success(4096, 0x100, 1024, 768))
            .unwrap();
        wait_big_requests_query(&mut stream);
        next_request(&mut stream, 98); // seq2
        stream
            .write_all(&query_extension_reply(2, true, 0x80))
            .unwrap();
        let version = next_request(&mut stream, 0x80); // seq3
        assert_eq!(version[1], 0);
        let mut b = reply(3, 0);
        u16le(&mut b, 8, 2);
        u16le(&mut b, 10, 5);
        stream.write_all(&b).unwrap();
    });
    let mut client = connect(&server.display);
    assert!(matches!(
        client.query_shape_version(),
        Err(ClientError::Graphics(
            GraphicsError::UnsupportedExtensionVersion {
                name: "SHAPE",
                major: 2,
                minor: 5
            }
        ))
    ));
    server.finish();
}

#[test]
fn graphics_server_errors_sequence_errors_and_malformed_replies_surface() {
    let server = spawn_mock_server(move |mut stream| {
        let _setup = read_client_setup(&mut stream);
        stream
            .write_all(&setup_success(4096, 0x100, 1024, 768))
            .unwrap();
        wait_big_requests_query(&mut stream);
        next_request(&mut stream, 1); // create window seq2
        next_request(&mut stream, 55); // create gc seq3
        stream
            .write_all(&server_error(
                3,
                ServerErrorCode::BadAccess.as_u8(),
                0,
                0,
                55,
            ))
            .unwrap();
        next_request(&mut stream, 61); // clear area seq4
        stream
            .write_all(&server_error(
                4,
                ServerErrorCode::BadGContext.as_u8(),
                0,
                0,
                61,
            ))
            .unwrap();
        next_request(&mut stream, 73); // get image seq5
        stream
            .write_all(&server_error(
                5,
                ServerErrorCode::BadMatch.as_u8(),
                0,
                0,
                73,
            ))
            .unwrap();
        next_request(&mut stream, 73); // get image seq6
        let mut malformed = reply(6, 0);
        u16le(&mut malformed, 2, 6);
        malformed[1] = 0; // GetImage reply depth 0 is malformed
        stream.write_all(&malformed).unwrap();
        next_request(&mut stream, 4); // destroy window seq7
    });

    let mut client = connect(&server.display);
    let window = client
        .create_window(0x100, &CreateWindowSpec::default())
        .unwrap();
    let gc = client
        .create_gc(window.into(), &GcValues::default())
        .unwrap();
    assert_eq!(client.clear_area(window, false, 0, 0, 1, 1).unwrap(), 4);

    let err = client
        .get_image(window.into(), ImageFormat::ZPixmap, 0, 0, 1, 1, 0)
        .unwrap_err();
    match err {
        ClientError::Connection(ConnectionError::Server(server)) => {
            assert_eq!(server.sequence, 5);
            assert_eq!(server.code, ServerErrorCode::BadMatch);
        }
        other => panic!("unexpected error: {other:?}"),
    }
    let first = client.take_error().unwrap();
    assert_eq!(first.sequence, 3);
    assert_eq!(first.code, ServerErrorCode::BadAccess);
    let second = client.take_error().unwrap();
    assert_eq!(second.sequence, 4);
    assert_eq!(second.code, ServerErrorCode::BadGContext);
    assert!(client.take_error().is_none());

    let err = client
        .get_image(window.into(), ImageFormat::ZPixmap, 0, 0, 1, 1, 0)
        .unwrap_err();
    assert!(matches!(err, ClientError::Decode(_)));

    // Keep the resource live: this is an error-path test, not a free test.
    assert_eq!(gc.raw(), gc.raw());
    assert_eq!(client.destroy_window(window).unwrap(), 7);
    server.finish();
}
