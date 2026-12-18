mod support;

use std::fs;
use std::io::Write;
use std::time::Duration;

use support::*;
use xenus_rlib::connection::{
    AuthSource, Connection, ConnectionError, ConnectionOptions, SetupError, MAX_SERVER_PACKET_BYTES,
};
use xenus_rlib::protocol::event::{decode_event, Event};
use xenus_rlib::protocol::reply::decode_get_input_focus_reply;
use xenus_rlib::protocol::request::{self, get_input_focus};

fn options(auth: AuthSource) -> ConnectionOptions {
    ConnectionOptions {
        auth,
        read_timeout: Some(Duration::from_secs(2)),
        write_timeout: Some(Duration::from_secs(2)),
    }
}

fn focus_request() -> Vec<u8> {
    let mut out = Vec::new();
    get_input_focus(&mut out, true).unwrap();
    out
}

#[test]
fn setup_handshake_with_cookie_sends_exact_lsbfirst_request() {
    const COOKIE: [u8; 16] = [
        0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee,
        0xff,
    ];
    let server = spawn_mock_server(move |mut stream| {
        let setup = read_client_setup(&mut stream);
        stream
            .write_all(&setup_success(4096, 0x100, 1024, 768))
            .unwrap();
        let query = read_request(&mut stream);
        stream
            .write_all(&query_extension_reply(1, false, 0))
            .unwrap();

        let mut expected = vec![
            b'l',
            0,
            11,
            0,
            0,
            0,
            0x12,
            0,
            0x10,
            0,
            0,
            0,
        ];
        expected.extend_from_slice(b"MIT-MAGIC-COOKIE-1");
        expected.extend_from_slice(&[0, 0]);
        expected.extend_from_slice(&COOKIE);
        assert_eq!(setup.raw, expected);
        assert_eq!(setup.byte_order, b'l');
        assert_eq!((setup.major, setup.minor), (11, 0));
        assert_eq!(setup.auth_name, b"MIT-MAGIC-COOKIE-1");
        assert_eq!(setup.auth_data, COOKIE);

        let mut expected_query = Vec::new();
        request::query_extension(&mut expected_query, b"BIG-REQUESTS", false).unwrap();
        assert_eq!(query, expected_query);
    });

    let auth_path = unique_work_path("auth-handshake");
    write_xauthority_file(
        &auth_path,
        0xffff,
        b"",
        server.display.number.to_string().as_bytes(),
        b"MIT-MAGIC-COOKIE-1",
        &COOKIE,
    );
    let conn = Connection::connect_with_options(
        &server.display,
        options(AuthSource::File(auth_path.clone())),
    )
    .unwrap();
    assert_eq!(conn.setup().protocol_major_version, 11);
    assert_eq!(conn.setup().resource_id_base, 0x0040_0000);
    assert_eq!(conn.setup().screens[0].root, 0x100);
    assert!(!conn.big_requests_enabled());
    assert_eq!(conn.max_request_length(), 4096);
    server.finish();
    fs::remove_file(auth_path).unwrap();
}

#[test]
fn negotiates_big_requests_and_enforces_negotiated_dmax() {
    let server = spawn_mock_server(move |mut stream| {
        let setup = read_client_setup(&mut stream);
        stream
            .write_all(&setup_success(4096, 0x100, 800, 600))
            .unwrap();
        let query = read_request(&mut stream);
        stream
            .write_all(&query_extension_reply(1, true, 130))
            .unwrap();
        let enable = read_request(&mut stream);
        stream
            .write_all(&big_requests_enable_reply(2, 70_000))
            .unwrap();
        let focus = read_request(&mut stream);
        stream.write_all(&simple_reply(3, 0)).unwrap();

        assert_eq!(setup.raw.len(), 12);
        assert_eq!(setup.raw, [b'l', 0, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let mut expected_query = Vec::new();
        request::query_extension(&mut expected_query, b"BIG-REQUESTS", false).unwrap();
        assert_eq!(query, expected_query);
        assert_eq!(enable, [130, 0, 1, 0]);
        assert_eq!(focus, focus_request());
    });

    let mut conn = Connection::connect_with_options(&server.display, options(AuthSource::None))
        .unwrap();
    assert!(conn.big_requests_enabled());
    assert_eq!(conn.max_request_length(), 70_000);

    // Extended request with 70001 total wire words exceeds negotiated Dmax.
    let huge_words = 70_001usize;
    let mut huge = vec![0u8; huge_words * 4];
    huge[0] = 99;
    huge[4..8].copy_from_slice(&(huge_words as u32).to_le_bytes());
    assert!(matches!(
        conn.queue_request(&huge),
        Err(ConnectionError::RequestTooLarge {
            words: 70_001,
            max: 70_000
        })
    ));

    let reply = conn.send_request_and_wait(&focus_request()).unwrap();
    assert_eq!(decode_get_input_focus_reply(&reply).unwrap().sequence, 3);

    // Malformed standard request is rejected before touching the wire.
    assert!(matches!(
        conn.queue_request(&[1, 0, 3, 0, 0, 0, 0, 0]),
        Err(ConnectionError::InvalidRequest { .. })
    ));
    assert!(matches!(
        conn.queue_request(&[1, 0, 0, 0]),
        Err(ConnectionError::InvalidRequest { .. })
    ));
    server.finish();
}

#[test]
fn preserves_events_and_errors_while_waiting_for_reply() {
    let event_one = event_packet(19, 0);
    let expected_event = event_one.clone();
    let mut generic = vec![0u8; 40];
    generic[0] = 35;
    generic[1] = 100;
    generic[4..8].copy_from_slice(&2u32.to_le_bytes());
    generic[32..40].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
    let event_two = generic.clone();
    let async_error = server_error(99, 3, 0x1234, 0, 1);
    let mut reply = simple_reply(2, 0);
    reply[8..12].copy_from_slice(&0x1234u32.to_le_bytes());
    let reply_expected = reply.clone();
    let matching_error = server_error(3, 2, 0x55, 0, 1);

    let server = spawn_mock_server(move |mut stream| {
        read_client_setup(&mut stream);
        stream
            .write_all(&setup_success(4096, 0x100, 800, 600))
            .unwrap();
        read_request(&mut stream);
        stream
            .write_all(&query_extension_reply(1, false, 0))
            .unwrap();

        let req2 = read_request(&mut stream);
        stream.write_all(&event_one.clone()).unwrap();
        stream.write_all(&async_error).unwrap();
        stream.write_all(&event_two).unwrap();
        stream.write_all(&reply).unwrap();
        let req3 = read_request(&mut stream);
        stream.write_all(&matching_error).unwrap();
        assert_eq!(req2, focus_request());
        assert_eq!(req3, focus_request());
    });

    let mut conn = Connection::connect_with_options(&server.display, options(AuthSource::None))
        .unwrap();
    let got = conn.send_request_and_wait(&focus_request()).unwrap();
    assert_eq!(got, reply_expected);
    assert_eq!(conn.pending_events(), 2);
    assert_eq!(conn.take_event().unwrap(), expected_event);
    let generic_raw = conn.take_event().unwrap();
    assert_eq!(generic_raw, generic);
    match decode_event(&generic_raw).unwrap() {
        Event::Generic(ev) => {
            assert_eq!(ev.extension, 100);
            assert_eq!(ev.data, &[1, 2, 3, 4, 5, 6, 7, 8]);
        }
        other => panic!("unexpected event {other:?}"),
    }
    let queued_error = conn.take_error().unwrap();
    assert_eq!(queued_error.sequence, 99);
    assert_eq!(queued_error.code.as_u8(), 3);
    assert!(conn.take_error().is_none());
    assert!(conn.take_event().is_none());

    let err = conn
        .send_request_and_wait(&focus_request())
        .unwrap_err();
    match err {
        ConnectionError::Server(err) => {
            assert_eq!(err.sequence, 3);
            assert_eq!(err.code.as_u8(), 2);
        }
        other => panic!("unexpected error {other:?}"),
    }
    assert!(conn.take_error().is_none());
    server.finish();
}

#[test]
fn rejects_setup_failure_and_authentication_required() {
    let server = spawn_mock_server(move |mut stream| {
        read_client_setup(&mut stream);
        stream
            .write_all(&setup_failure(0, "denied by test server"))
            .unwrap();
    });
    let err = Connection::connect_with_options(&server.display, options(AuthSource::None))
        .err()
        .expect("setup must fail");
    assert!(matches!(
        err,
        ConnectionError::Setup(SetupError::Rejected { reason }) if reason == "denied by test server"
    ));
    server.finish();

    let server = spawn_mock_server(move |mut stream| {
        read_client_setup(&mut stream);
        stream.write_all(&setup_failure(2, "cookie required")).unwrap();
    });
    let err = Connection::connect_with_options(&server.display, options(AuthSource::None))
        .err()
        .expect("authentication must be required");
    assert!(matches!(
        err,
        ConnectionError::Setup(SetupError::AuthenticationRequired { reason })
            if reason == "cookie required"
    ));
    server.finish();
}

#[test]
fn reports_setup_eof_and_timeouts() {
    let server = spawn_mock_server(move |mut stream| {
        read_client_setup(&mut stream);
        stream.write_all(&[1, 0, 11, 0]).unwrap();
    });
    let err = Connection::connect_with_options(&server.display, options(AuthSource::None))
        .err()
        .expect("truncated setup must fail");
    assert!(matches!(
        err,
        ConnectionError::Closed {
            needed: 8,
            available: 4
        }
    ));
    server.finish();

    let server = spawn_mock_server(move |mut stream| {
        read_client_setup(&mut stream);
        std::thread::sleep(Duration::from_millis(150));
    });
    let opts = ConnectionOptions {
        auth: AuthSource::None,
        read_timeout: Some(Duration::from_millis(40)),
        write_timeout: Some(Duration::from_secs(2)),
    };
    let err = Connection::connect_with_options(&server.display, opts)
        .err()
        .expect("setup read must time out");
    assert!(matches!(
        err,
        ConnectionError::Timeout { operation: "read" }
    ));
    server.finish();
}

#[test]
fn reports_connect_failure_and_runtime_eof_and_timeout() {
    let unused = alloc_display(50000);
    let err = Connection::connect_with_options(&unused, options(AuthSource::None))
        .err()
        .expect("missing server must fail");
    assert!(matches!(err, ConnectionError::Connect { .. }));

    let server = spawn_mock_server(move |mut stream| {
        read_client_setup(&mut stream);
        stream
            .write_all(&setup_success(4096, 0x100, 800, 600))
            .unwrap();
        read_request(&mut stream);
        stream
            .write_all(&query_extension_reply(1, false, 0))
            .unwrap();
        read_request(&mut stream);
        // Close without replying.
    });
    let mut conn = Connection::connect_with_options(&server.display, options(AuthSource::None))
        .unwrap();
    let err = conn.send_request_and_wait(&focus_request()).unwrap_err();
    assert!(matches!(
        err,
        ConnectionError::Closed {
            needed: 32,
            available: 0
        }
    ));
    server.finish();

    let server = spawn_mock_server(move |mut stream| {
        read_client_setup(&mut stream);
        stream
            .write_all(&setup_success(4096, 0x100, 800, 600))
            .unwrap();
        read_request(&mut stream);
        stream
            .write_all(&query_extension_reply(1, false, 0))
            .unwrap();
        read_request(&mut stream);
        std::thread::sleep(Duration::from_millis(150));
    });
    let mut conn = Connection::connect_with_options(&server.display, options(AuthSource::None))
        .unwrap();
    conn.set_read_timeout(Some(Duration::from_millis(40))).unwrap();
    let err = conn.send_request_and_wait(&focus_request()).unwrap_err();
    assert!(matches!(
        err,
        ConnectionError::Timeout { operation: "read" }
    ));
    server.finish();
}

#[test]
fn rejects_untrusted_huge_reply_and_generic_event_lengths() {
    let server = spawn_mock_server(move |mut stream| {
        read_client_setup(&mut stream);
        stream
            .write_all(&setup_success(4096, 0x100, 800, 600))
            .unwrap();
        read_request(&mut stream);
        stream
            .write_all(&query_extension_reply(1, false, 0))
            .unwrap();

        read_request(&mut stream);
        let mut reply = vec![0u8; 32];
        reply[0] = 1;
        reply[2..4].copy_from_slice(&2u16.to_le_bytes());
        reply[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        stream.write_all(&reply).unwrap();

        read_request(&mut stream);
        let mut event = vec![0u8; 32];
        event[0] = 35;
        event[4..8].copy_from_slice(&0x4000_0000u32.to_le_bytes());
        stream.write_all(&event).unwrap();
    });

    let mut conn = Connection::connect_with_options(&server.display, options(AuthSource::None))
        .unwrap();
    let err = conn.send_request_and_wait(&focus_request()).unwrap_err();
    assert!(matches!(
        err,
        ConnectionError::ServerPacketTooLarge { bytes }
            if bytes > MAX_SERVER_PACKET_BYTES
    ));
    let err = conn.send_request_and_wait(&focus_request()).unwrap_err();
    assert!(matches!(
        err,
        ConnectionError::ServerPacketTooLarge { bytes }
            if bytes > MAX_SERVER_PACKET_BYTES
    ));
    server.finish();
}

#[test]
fn handles_partial_server_writes_and_preserves_out_of_order_replies() {
    let server = spawn_mock_server(move |mut stream| {
        read_client_setup(&mut stream);
        write_chunked(
            &mut stream,
            &setup_success(4096, 0x100, 800, 600),
            5,
            Duration::from_millis(1),
        );
        read_request(&mut stream);
        write_chunked(
            &mut stream,
            &query_extension_reply(1, false, 0),
            3,
            Duration::from_millis(1),
        );
        let _first = read_request(&mut stream);
        let _second = read_request(&mut stream);
        stream.write_all(&simple_reply(3, 0)).unwrap();
        stream.write_all(&simple_reply(2, 0)).unwrap();
    });

    let mut conn = Connection::connect_with_options(&server.display, options(AuthSource::None))
        .unwrap();
    let req = focus_request();
    let s2 = conn.queue_request(&req).unwrap();
    let s3 = conn.queue_request(&req).unwrap();
    assert_eq!((s2, s3), (2, 3));
    conn.flush().unwrap();
    let r3 = conn.wait_for_reply(3).unwrap();
    assert_eq!(&r3[2..4], &3u16.to_le_bytes());
    let r2 = conn.wait_for_reply(2).unwrap();
    assert_eq!(&r2[2..4], &2u16.to_le_bytes());
    server.finish();
}

#[test]
fn queue_overflow_preserves_deferred_packet_and_recovers() {
    let server = spawn_mock_server(move |mut stream| {
        read_client_setup(&mut stream);
        stream
            .write_all(&setup_success(4096, 0x100, 800, 600))
            .unwrap();
        let _query = read_request(&mut stream);
        stream
            .write_all(&query_extension_reply(1, false, 0))
            .unwrap();
        let _focus = read_request(&mut stream);
        for i in 0..=xenus_rlib::connection::MAX_QUEUED_PACKETS {
            let sequence = 10_000u16 + i as u16;
            stream
                .write_all(&server_error(
                    sequence,
                    xenus_rlib::error::ServerErrorCode::BadRequest.as_u8(),
                    0,
                    1,
                    43,
                ))
                .unwrap();
        }
        stream.write_all(&simple_reply(2, 0)).unwrap();
    });

    let mut conn = Connection::connect_with_options(&server.display, options(AuthSource::None))
        .unwrap();
    let seq = conn.send_request(&focus_request()).unwrap();
    assert_eq!(seq, 2);
    let first = conn.wait_for_reply(seq).unwrap_err();
    assert!(matches!(first, ConnectionError::QueueLimitExceeded));
    assert_eq!(conn.pending_errors(), xenus_rlib::connection::MAX_QUEUED_PACKETS);
    assert!(conn.take_error().is_some());
    let reply = conn.wait_for_reply(seq).unwrap();
    assert_eq!(&reply[2..4], &2u16.to_le_bytes());
    let mut total_errors = 1usize;
    while conn.take_error().is_some() {
        total_errors += 1;
    }
    assert_eq!(total_errors, xenus_rlib::connection::MAX_QUEUED_PACKETS + 1);
    server.finish();
}

#[cfg(target_os = "linux")]
#[test]
fn connects_via_linux_abstract_socket() {
    let server = spawn_abstract_mock_server(move |mut stream| {
        let setup = read_client_setup(&mut stream);
        assert_eq!(setup.raw.len(), 12);
        stream
            .write_all(&setup_success(4096, 0x100, 800, 600))
            .unwrap();
        read_request(&mut stream);
        stream
            .write_all(&query_extension_reply(1, false, 0))
            .unwrap();
    });
    let conn = Connection::connect_with_options(&server.display, options(AuthSource::None))
        .unwrap();
    assert_eq!(conn.setup().screens[0].root, 0x100);
    server.finish();
}
