mod support;

use std::io::Write;
use std::time::Duration;

use support::*;
use xenus_rlib::client::{
    Client, ClientError, CreateWindowSpec, PropertyMode, PropertyValue, WindowAttributes,
    WindowConfig,
};
use xenus_rlib::connection::{AuthSource, ConnectionOptions};
use xenus_rlib::error::{PacketKind, ServerErrorCode};
use xenus_rlib::protocol::event::{decode_event, Event};
use xenus_rlib::protocol::reply::PropertyFormat;
use xenus_rlib::protocol::request;
use xenus_rlib::resource::ResourceError;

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

fn u16le(b: &mut [u8], off: usize, v: u16) {
    b[off..off + 2].copy_from_slice(&v.to_le_bytes());
}

fn i16le(b: &mut [u8], off: usize, v: i16) {
    b[off..off + 2].copy_from_slice(&v.to_le_bytes());
}

fn u32le(b: &mut [u8], off: usize, v: u32) {
    b[off..off + 4].copy_from_slice(&v.to_le_bytes());
}

fn reply(sequence: u16, words: u32) -> Vec<u8> {
    let mut b = vec![0u8; 32 + words as usize * 4];
    b[0] = 1;
    u16le(&mut b, 2, sequence);
    u32le(&mut b, 4, words);
    b
}

fn geometry_reply(sequence: u16, x: i16, y: i16, w: u16, h: u16) -> Vec<u8> {
    let mut b = reply(sequence, 0);
    b[1] = 24;
    u32le(&mut b, 8, 0x100);
    i16le(&mut b, 12, x);
    i16le(&mut b, 14, y);
    u16le(&mut b, 16, w);
    u16le(&mut b, 18, h);
    u16le(&mut b, 20, 0);
    b
}

fn attributes_reply(sequence: u16) -> Vec<u8> {
    let mut b = vec![0u8; 44];
    b[0] = 1;
    u16le(&mut b, 2, sequence);
    u32le(&mut b, 4, 3);
    u32le(&mut b, 8, 0x21);
    u16le(&mut b, 12, 1);
    b[14] = 0;
    b[15] = 0;
    u32le(&mut b, 16, 0xffff_ffff);
    u32le(&mut b, 20, 0);
    b[24] = 0;
    b[25] = 0;
    b[26] = 2;
    b[27] = 0;
    u32le(&mut b, 28, 0x20);
    u32le(&mut b, 32, 0x000f_ffff);
    u32le(&mut b, 36, 0x0008_0000);
    b
}

fn query_tree_reply(sequence: u16, root: u32, parent: u32, children: &[u32]) -> Vec<u8> {
    let mut b = reply(sequence, (children.len() * 4) as u32);
    u32le(&mut b, 8, root);
    u32le(&mut b, 12, parent);
    u16le(&mut b, 16, children.len() as u16);
    for (index, child) in children.iter().enumerate() {
        u32le(&mut b, 32 + index * 4, *child);
    }
    b
}

fn intern_reply(sequence: u16, atom: u32) -> Vec<u8> {
    let mut b = reply(sequence, 0);
    u32le(&mut b, 8, atom);
    b
}

fn atom_name_reply(sequence: u16, name: &[u8]) -> Vec<u8> {
    let words = (name.len() + 3) / 4;
    let mut b = reply(sequence, words as u32);
    u16le(&mut b, 8, name.len() as u16);
    b[32..32 + name.len()].copy_from_slice(name);
    b
}

fn get_property_reply(
    sequence: u16,
    property_type: u32,
    format: u8,
    bytes_after: u32,
    data: &[u8],
) -> Vec<u8> {
    let value_len = match format {
        16 => data.len() / 2,
        32 => data.len() / 4,
        _ => data.len(),
    };
    let words = (32 + data.len() + 3) / 4 - 8;
    let mut b = reply(sequence, words as u32);
    b[1] = format;
    u32le(&mut b, 8, property_type);
    u32le(&mut b, 12, bytes_after);
    u32le(&mut b, 16, value_len as u32);
    b[32..32 + data.len()].copy_from_slice(data);
    b
}

fn expected_create(parent: u32, spec: &CreateWindowSpec) -> Vec<u8> {
    let attributes = &spec.attributes;
    let mut mask = 0u32;
    let mut values = Vec::new();
    macro_rules! push {
        ($bit:expr, $field:expr) => {
            if let Some(value) = $field {
                mask |= 1u32 << $bit;
                values.push(value);
            }
        };
    }
    push!(0, attributes.background_pixmap);
    push!(1, attributes.background_pixel);
    push!(2, attributes.border_pixmap);
    push!(3, attributes.border_pixel);
    push!(4, attributes.bit_gravity.map(u32::from));
    push!(5, attributes.win_gravity.map(u32::from));
    push!(6, attributes.backing_store.map(u32::from));
    push!(7, attributes.backing_planes);
    push!(8, attributes.backing_pixel);
    push!(9, attributes.override_redirect.map(u32::from));
    push!(10, attributes.save_under.map(u32::from));
    push!(11, attributes.event_mask);
    push!(12, attributes.do_not_propagate_mask);
    push!(13, attributes.colormap);
    push!(14, attributes.cursor);
    let mut out = Vec::new();
    request::create_window(
        &mut out,
        request::CreateWindow {
            depth: spec.depth,
            window: 0x0040_0000,
            parent,
            x: spec.x,
            y: spec.y,
            width: spec.width,
            height: spec.height,
            border_width: spec.border_width,
            class: spec.class,
            visual: spec.visual,
            value_mask: mask,
            values: &values,
        },
        false,
    )
    .unwrap();
    out
}

fn expected_configure(window: u32, config: &WindowConfig) -> Vec<u8> {
    let mut mask = 0u32;
    let mut values = Vec::new();
    macro_rules! push {
        ($bit:expr, $field:expr) => {
            if let Some(value) = $field {
                mask |= 1u32 << $bit;
                values.push(value);
            }
        };
    }
    push!(0, config.x.map(|v| u32::from(v as u16)));
    push!(1, config.y.map(|v| u32::from(v as u16)));
    push!(2, config.width.map(u32::from));
    push!(3, config.height.map(u32::from));
    push!(4, config.border_width.map(u32::from));
    push!(5, config.sibling);
    push!(6, config.stack_mode.map(u32::from));
    let mut out = Vec::new();
    request::configure_window(&mut out, window, mask, &values, false).unwrap();
    out
}

fn expected_change_attributes(window: u32, attributes: &WindowAttributes) -> Vec<u8> {
    let mut mask = 0u32;
    let mut values = Vec::new();
    macro_rules! push {
        ($bit:expr, $field:expr) => {
            if let Some(value) = $field {
                mask |= 1u32 << $bit;
                values.push(value);
            }
        };
    }
    push!(0, attributes.background_pixmap);
    push!(1, attributes.background_pixel);
    push!(2, attributes.border_pixmap);
    push!(3, attributes.border_pixel);
    push!(4, attributes.bit_gravity.map(u32::from));
    push!(5, attributes.win_gravity.map(u32::from));
    push!(6, attributes.backing_store.map(u32::from));
    push!(7, attributes.backing_planes);
    push!(8, attributes.backing_pixel);
    push!(9, attributes.override_redirect.map(u32::from));
    push!(10, attributes.save_under.map(u32::from));
    push!(11, attributes.event_mask);
    push!(12, attributes.do_not_propagate_mask);
    push!(13, attributes.colormap);
    push!(14, attributes.cursor);
    let mut out = Vec::new();
    request::change_window_attributes(&mut out, window, mask, &values, false).unwrap();
    out
}

#[test]
fn window_lifecycle_uses_exact_requests_and_rejects_stale_handles() {
    let attributes = WindowAttributes {
        override_redirect: Some(false),
        event_mask: Some(0x0008_0000),
        ..WindowAttributes::default()
    };
    let spec = CreateWindowSpec {
        depth: 0,
        x: 10,
        y: 20,
        width: 320,
        height: 200,
        border_width: 0,
        class: 1,
        visual: 0,
        attributes: attributes.clone(),
    };
    let config = WindowConfig {
        x: Some(30),
        y: Some(-4),
        width: Some(400),
        height: Some(250),
        ..WindowConfig::default()
    };
    let expected_attributes = attributes.clone();
    let expected_spec = spec.clone();
    let expected_config = config.clone();
    let server = spawn_mock_server(move |mut stream| {
        let _setup = read_client_setup(&mut stream);
        stream
            .write_all(&setup_success(4096, 0x100, 1024, 768))
            .unwrap();
        let query = read_request(&mut stream);
        stream
            .write_all(&query_extension_reply(1, false, 0))
            .unwrap();
        let mut expected = Vec::new();
        request::query_extension(&mut expected, b"BIG-REQUESTS", false).unwrap();
        assert_eq!(query, expected);

        let create = read_request(&mut stream);
        assert_eq!(create, expected_create(0x100, &expected_spec));

        let map = read_request(&mut stream);
        let mut expected = Vec::new();
        request::map_window(&mut expected, 0x0040_0000, false).unwrap();
        assert_eq!(map, expected);

        let configure = read_request(&mut stream);
        assert_eq!(
            configure,
            expected_configure(0x0040_0000, &expected_config)
        );

        let change = read_request(&mut stream);
        assert_eq!(
            change,
            expected_change_attributes(0x0040_0000, &expected_attributes)
        );

        let get_attrs = read_request(&mut stream);
        let mut expected = Vec::new();
        request::get_window_attributes(&mut expected, 0x0040_0000, false).unwrap();
        assert_eq!(get_attrs, expected);
        stream.write_all(&attributes_reply(6)).unwrap();

        let geometry = read_request(&mut stream);
        let mut expected = Vec::new();
        request::get_geometry(&mut expected, 0x0040_0000, false).unwrap();
        assert_eq!(geometry, expected);
        stream.write_all(&geometry_reply(7, 30, -4, 400, 250)).unwrap();

        let tree = read_request(&mut stream);
        let mut expected = Vec::new();
        request::query_tree(&mut expected, 0x0040_0000, false).unwrap();
        assert_eq!(tree, expected);
        stream
            .write_all(&query_tree_reply(8, 0x100, 0x100, &[]))
            .unwrap();

        let unmap = read_request(&mut stream);
        let mut expected = Vec::new();
        request::unmap_window(&mut expected, 0x0040_0000, false).unwrap();
        assert_eq!(unmap, expected);

        let destroy = read_request(&mut stream);
        let mut expected = Vec::new();
        request::destroy_window(&mut expected, 0x0040_0000, false).unwrap();
        assert_eq!(destroy, expected);
    });

    let mut client = connect(&server.display);
    let window = client.create_window(0x100, &spec).unwrap();
    assert_eq!(window.raw(), 0x0040_0000);
    client.map_window(window).unwrap();
    client.configure_window(window, &config).unwrap();
    client
        .change_window_attributes(window, &attributes)
        .unwrap();

    let attrs = client.get_window_attributes(window).unwrap();
    assert_eq!(attrs.sequence, 6);
    assert_eq!(attrs.win_gravity, 0);
    assert_eq!(attrs.your_event_mask, 0x0008_0000);

    let geometry = client.get_geometry(window).unwrap();
    assert_eq!((geometry.x, geometry.y), (30, -4));
    assert_eq!((geometry.width, geometry.height), (400, 250));

    let tree = client.query_tree(window).unwrap();
    assert_eq!(tree.root, 0x100);
    assert_eq!(tree.parent, 0x100);
    assert!(tree.children.is_empty());

    client.unmap_window(window).unwrap();
    client.destroy_window(window).unwrap();

    assert!(matches!(
        client.map_window(window),
        Err(ClientError::Resource(ResourceError::StaleHandle { .. }))
    ));
    assert!(matches!(
        client.destroy_window(window),
        Err(ClientError::Resource(ResourceError::StaleHandle { .. }))
    ));
    server.finish();
}

#[test]
fn atoms_property_formats_large_property_chunks_and_delete_use_exact_wire() {
    let server = spawn_mock_server(move |mut stream| {
        let _setup = read_client_setup(&mut stream);
        stream
            .write_all(&setup_success(4096, 0x100, 1024, 768))
            .unwrap();
        let _query = read_request(&mut stream);
        stream
            .write_all(&query_extension_reply(1, false, 0))
            .unwrap();

        let create = read_request(&mut stream);
        assert_eq!(
            create,
            expected_create(0x100, &CreateWindowSpec::default())
        );

        let intern = read_request(&mut stream);
        let mut expected = Vec::new();
        request::intern_atom(&mut expected, b"XENUS_STAGE3", false, false).unwrap();
        assert_eq!(intern, expected);
        stream.write_all(&intern_reply(3, 0x123)).unwrap();

        let atom_name = read_request(&mut stream);
        let mut expected = Vec::new();
        request::get_atom_name(&mut expected, 0x123, false).unwrap();
        assert_eq!(atom_name, expected);
        stream
            .write_all(&atom_name_reply(4, b"XENUS_STAGE3"))
            .unwrap();

        let change8 = read_request(&mut stream);
        let mut expected = Vec::new();
        request::change_property(
            &mut expected,
            0x0040_0000,
            0x123,
            0x400,
            0,
            8,
            &[1, 2, 3],
            false,
        )
        .unwrap();
        assert_eq!(change8, expected);

        let change16 = read_request(&mut stream);
        let mut expected = Vec::new();
        request::change_property(
            &mut expected,
            0x0040_0000,
            0x123,
            0x400,
            0,
            16,
            &[0x22, 0x11, 0x44, 0x33],
            false,
        )
        .unwrap();
        assert_eq!(change16, expected);

        let change32 = read_request(&mut stream);
        let mut expected = Vec::new();
        request::change_property(
            &mut expected,
            0x0040_0000,
            0x123,
            0x400,
            0,
            32,
            &[0xef, 0xbe, 0xad, 0xde],
            false,
        )
        .unwrap();
        assert_eq!(change32, expected);

        let get = read_request(&mut stream);
        let mut expected = Vec::new();
        request::get_property(
            &mut expected,
            0x0040_0000,
            0x123,
            0x400,
            0,
            4,
            false,
            false,
        )
        .unwrap();
        assert_eq!(get, expected);
        stream
            .write_all(&get_property_reply(
                8,
                0x400,
                32,
                0,
                &[0xef, 0xbe, 0xad, 0xde],
            ))
            .unwrap();

        let get_first = read_request(&mut stream);
        let mut expected = Vec::new();
        request::get_property(
            &mut expected,
            0x0040_0000,
            0x123,
            0,
            0,
            3,
            false,
            false,
        )
        .unwrap();
        assert_eq!(get_first, expected);
        stream
            .write_all(&get_property_reply(
                9,
                0x123,
                8,
                4,
                &[10, 20, 30, 40, 50, 60, 70, 80],
            ))
            .unwrap();

        let get_second = read_request(&mut stream);
        let mut expected = Vec::new();
        request::get_property(
            &mut expected,
            0x0040_0000,
            0x123,
            0x123,
            2,
            1,
            false,
            false,
        )
        .unwrap();
        assert_eq!(get_second, expected);
        stream
            .write_all(&get_property_reply(10, 0x123, 8, 0, &[90, 100, 110, 120]))
            .unwrap();

        let delete = read_request(&mut stream);
        let mut expected = Vec::new();
        request::delete_property(&mut expected, 0x0040_0000, 0x123, false).unwrap();
        assert_eq!(delete, expected);
    });

    let mut client = connect(&server.display);
    let window = client
        .create_window(0x100, &CreateWindowSpec::default())
        .unwrap();

    let atom = client.intern_atom(b"XENUS_STAGE3").unwrap();
    assert_eq!(atom, 0x123);
    // Cached lookup must not send another request.
    assert_eq!(client.intern_atom(b"XENUS_STAGE3").unwrap(), 0x123);
    assert_eq!(client.get_atom_name(0x123).unwrap(), b"XENUS_STAGE3");

    client
        .change_property(window, 0x123, 0x400, 8, &[1, 2, 3], PropertyMode::Replace)
        .unwrap();
    client
        .change_property_u16(
            window,
            0x123,
            0x400,
            &[0x1122, 0x3344],
            PropertyMode::Replace,
        )
        .unwrap();
    client
        .change_property_u32(
            window,
            0x123,
            0x400,
            &[0xdead_beef],
            PropertyMode::Replace,
        )
        .unwrap();

    let got = client
        .get_property(window, 0x123, 0x400, 0, 4, false)
        .unwrap();
    assert_eq!(
        got,
        PropertyValue {
            property_type: 0x400,
            format: PropertyFormat::Longs,
            bytes_after: 0,
            data: vec![0xef, 0xbe, 0xad, 0xde],
        }
    );
    assert_eq!(got.as_u32().unwrap(), vec![0xdead_beef]);

    let all = client.get_property_all(window, 0x123, 0, 12).unwrap();
    assert_eq!(
        all.data,
        vec![10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120]
    );
    assert_eq!(all.property_type, 0x123);
    assert_eq!(all.format, PropertyFormat::Bytes);

    client.delete_property(window, 0x123).unwrap();
    server.finish();
}

#[test]
fn wait_for_reply_preserves_events_and_protocol_errors_order() {
    let server = spawn_mock_server(move |mut stream| {
        let _setup = read_client_setup(&mut stream);
        stream
            .write_all(&setup_success(4096, 0x100, 1024, 768))
            .unwrap();
        let _query = read_request(&mut stream);
        stream
            .write_all(&query_extension_reply(1, false, 0))
            .unwrap();
        let _create = read_request(&mut stream);
        let _geometry = read_request(&mut stream);
        let mut map = event_packet(19, 2);
        map[8..12].copy_from_slice(&0x0040_0000u32.to_le_bytes());
        let mut property = event_packet(28, 2);
        property[4..8].copy_from_slice(&0x0040_0000u32.to_le_bytes());
        let mut expose = event_packet(12, 2);
        expose[4..8].copy_from_slice(&0x0040_0000u32.to_le_bytes());
        stream.write_all(&map).unwrap();
        stream.write_all(&property).unwrap();
        stream
            .write_all(&server_error(2, 3, 0x0040_0000, 0, 1))
            .unwrap();
        stream.write_all(&expose).unwrap();
        stream.write_all(&geometry_reply(3, 0, 0, 10, 10)).unwrap();
    });

    let mut client = connect(&server.display);
    let window = client
        .create_window(0x100, &CreateWindowSpec::default())
        .unwrap();
    let geometry = client.get_geometry(window).unwrap();
    assert_eq!(geometry.sequence, 3);

    let first = client.poll_event().unwrap().unwrap();
    assert!(matches!(decode_event(first.raw()).unwrap(), Event::MapNotify(_)));
    let second = client.poll_event().unwrap().unwrap();
    assert!(matches!(
        decode_event(second.raw()).unwrap(),
        Event::PropertyNotify(_)
    ));
    let error = client.take_error().unwrap();
    assert_eq!(error.code, ServerErrorCode::BadWindow);
    assert_eq!(error.sequence, 2);
    assert_eq!(error.resource_id, 0x0040_0000);
    let third = client.poll_event().unwrap().unwrap();
    assert!(matches!(decode_event(third.raw()).unwrap(), Event::Expose(_)));
    server.finish();
}

#[test]
fn malformed_reply_surfaces_decode_error() {
    let server = spawn_mock_server(move |mut stream| {
        let _setup = read_client_setup(&mut stream);
        stream
            .write_all(&setup_success(4096, 0x100, 1024, 768))
            .unwrap();
        let _query = read_request(&mut stream);
        stream
            .write_all(&query_extension_reply(1, false, 0))
            .unwrap();
        let _create = read_request(&mut stream);
        let _geometry = read_request(&mut stream);
        // Valid header, invalid length for GetGeometry.
        let mut bad = reply(3, 1);
        bad[1] = 24;
        stream.write_all(&bad).unwrap();
    });

    let mut client = connect(&server.display);
    let window = client
        .create_window(0x100, &CreateWindowSpec::default())
        .unwrap();
    assert!(matches!(
        client.get_geometry(window),
        Err(ClientError::Decode(
            xenus_rlib::error::DecodeError::InvalidLength {
                packet: PacketKind::Reply,
                ..
            }
        ))
    ));
    server.finish();
}
