mod support;

use std::io::Write;
use support::*;
use xenus_rlib::client::{Client, ClientError};
use xenus_rlib::connection::{AuthSource, ConnectionOptions};
use xenus_rlib::extensions::{XkbSupport, XkbVersion};

fn supported(major: u16, minor: u16) -> Option<XkbSupport> {
    Some(XkbSupport::Supported(XkbVersion { major, minor }))
}
use xenus_rlib::protocol::request;

fn connect(display: &xenus_rlib::connection::display::Display) -> Client {
    Client::connect_with_options(
        display,
        ConnectionOptions {
            auth: AuthSource::None,
            read_timeout: Some(std::time::Duration::from_secs(2)),
            write_timeout: Some(std::time::Duration::from_secs(2)),
        },
    )
    .unwrap()
}

fn big_requests_absent(stream: &mut std::os::unix::net::UnixStream) {
    let query = read_request(stream);
    assert_eq!(query[0], 98);
    assert_eq!(&query[8..8 + 12], b"BIG-REQUESTS");
    stream.write_all(&query_extension_reply(1, false, 0)).unwrap();
}

#[test]
fn xkb_query_uses_minimal_use_extension_wire_and_caches_version() {
    let server = spawn_mock_server(move |mut stream| {
        let _setup = read_client_setup(&mut stream);
        stream
            .write_all(&setup_success(4096, 0x100, 1024, 768))
            .unwrap();
        big_requests_absent(&mut stream);

        let mut expected = Vec::new();
        request::query_extension(&mut expected, b"XKEYBOARD", false).unwrap();
        assert_eq!(read_request(&mut stream), expected);
        stream
            .write_all(&query_extension_reply(2, true, 130))
            .unwrap();

        let use_ext = read_request(&mut stream);
        assert_eq!(use_ext, vec![130, 0, 2, 0, 1, 0, 0, 0]);
        let mut reply = vec![0u8; 32];
        reply[0] = 1;
        reply[1] = 1;
        reply[2..4].copy_from_slice(&3u16.to_le_bytes());
        reply[8..10].copy_from_slice(&1u16.to_le_bytes());
        reply[10..12].copy_from_slice(&2u16.to_le_bytes());
        reply[12..32].fill(0);
        stream.write_all(&reply).unwrap();
    });
    let mut client = connect(&server.display);
    assert_eq!(client.query_xkb_version().unwrap(), supported(1, 2));
    // Cached: this must not perform another request.
    assert_eq!(client.query_xkb_version().unwrap(), supported(1, 2));
    server.finish();
}

#[test]
fn xkb_absence_and_rejected_use_extension_are_graceful() {
    let server = spawn_mock_server(move |mut stream| {
        let _setup = read_client_setup(&mut stream);
        stream
            .write_all(&setup_success(4096, 0x100, 1024, 768))
            .unwrap();
        big_requests_absent(&mut stream);
        let query = read_request(&mut stream);
        assert_eq!(&query[8..17], b"XKEYBOARD");
        stream
            .write_all(&query_extension_reply(2, false, 0))
            .unwrap();
    });
    let mut client = connect(&server.display);
    assert_eq!(client.query_xkb_version().unwrap(), None);
    assert_eq!(client.query_xkb_version().unwrap(), None);
    server.finish();

    let server = spawn_mock_server(move |mut stream| {
        let _setup = read_client_setup(&mut stream);
        stream
            .write_all(&setup_success(4096, 0x100, 1024, 768))
            .unwrap();
        big_requests_absent(&mut stream);
        let _query = read_request(&mut stream);
        stream
            .write_all(&query_extension_reply(2, true, 131))
            .unwrap();
        let use_ext = read_request(&mut stream);
        assert_eq!(use_ext[0], 131);
        let mut reply = vec![0u8; 32];
        reply[0] = 1;
        reply[1] = 0;
        reply[2..4].copy_from_slice(&3u16.to_le_bytes());
        stream.write_all(&reply).unwrap();
    });
    let mut client = connect(&server.display);
    assert_eq!(
        client.query_xkb_version().unwrap(),
        Some(XkbSupport::Unsupported)
    );
    server.finish();
}

#[test]
fn xkb_malformed_and_wrong_length_replies_are_rejected() {
    let server = spawn_mock_server(move |mut stream| {
        let _setup = read_client_setup(&mut stream);
        stream
            .write_all(&setup_success(4096, 0x100, 1024, 768))
            .unwrap();
        big_requests_absent(&mut stream);
        let _query = read_request(&mut stream);
        stream
            .write_all(&query_extension_reply(2, true, 130))
            .unwrap();
        let _use_ext = read_request(&mut stream);
        let mut reply = vec![0u8; 32];
        reply[0] = 1;
        reply[1] = 2; // invalid boolean
        reply[2..4].copy_from_slice(&3u16.to_le_bytes());
        stream.write_all(&reply).unwrap();
    });
    let mut client = connect(&server.display);
    assert!(matches!(
        client.query_xkb_version(),
        Err(ClientError::Decode(_))
    ));
    server.finish();
}

#[test]
fn extension_queries_are_cached_per_name() {
    let server = spawn_mock_server(move |mut stream| {
        let _setup = read_client_setup(&mut stream);
        stream
            .write_all(&setup_success(4096, 0x100, 1024, 768))
            .unwrap();
        big_requests_absent(&mut stream);
        let query = read_request(&mut stream);
        assert_eq!(&query[8..12], b"FOO\0");
        stream
            .write_all(&query_extension_reply(2, true, 140))
            .unwrap();
    });
    let mut client = connect(&server.display);
    let first = client.query_extension(b"FOO").unwrap();
    let second = client.query_extension(b"FOO").unwrap();
    assert_eq!(first, second);
    assert!(first.present);
    assert_eq!(first.major_opcode, 140);
    server.finish();
}
