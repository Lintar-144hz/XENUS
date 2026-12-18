mod support;

use std::io::{Read, Write};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use support::*;
use xenus_rlib::client::{Client, ClientError};
use xenus_rlib::connection::{AuthSource, ConnectionError, ConnectionOptions};
use xenus_rlib::resource::ResourceError;

fn options(read_timeout: Option<Duration>) -> ConnectionOptions {
    ConnectionOptions {
        auth: AuthSource::None,
        read_timeout,
        write_timeout: Some(Duration::from_secs(2)),
    }
}

const POLLIN: i16 = 0x0001;

#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

extern "C" {
    fn poll(fds: *mut PollFd, nfds: usize, timeout: i32) -> i32;
}

fn poll_readable(fd: i32, timeout_ms: i32) -> i16 {
    let mut p = PollFd {
        fd,
        events: POLLIN,
        revents: 0,
    };
    // SAFETY: `p` points to one initialized pollfd for the duration of the call.
    let rc = unsafe { poll(&mut p, 1, timeout_ms) };
    assert!(rc >= 0, "poll failed");
    p.revents
}

fn setup_with_query(stream: &mut std::os::unix::net::UnixStream) {
    read_client_setup(stream);
    stream
        .write_all(&setup_success(4096, 0x100, 800, 600))
        .unwrap();
    read_request(stream);
    stream
        .write_all(&query_extension_reply(1, false, 0))
        .unwrap();
}

#[test]
fn connection_fd_becomes_readable_and_poll_event_is_nonblocking() {
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let server = spawn_mock_server(move |mut stream| {
        setup_with_query(&mut stream);
        std::thread::sleep(Duration::from_millis(80));
        stream.write_all(&event_packet(19, 0)).unwrap();
        let _ = release_rx.recv_timeout(Duration::from_secs(2));
    });
    let mut client =
        Client::connect_with_options(&server.display, options(Some(Duration::from_secs(2))))
            .unwrap();
    let fd = client.connection_fd();
    assert!(fd >= 0);

    // Before the server writes, the descriptor is valid but not ready and the
    // non-blocking poll returns promptly without spinning or blocking.
    assert_eq!(poll_readable(fd, 10) & POLLIN, 0);
    let started = Instant::now();
    let none = client.poll_event().unwrap();
    assert!(none.is_none());
    assert!(started.elapsed() < Duration::from_millis(200));

    // Wait for readiness through poll(2) and then drain through the Rlib API.
    assert_ne!(poll_readable(fd, 1500) & POLLIN, 0);
    let event = client.poll_event().unwrap().expect("queued server event");
    assert_eq!(event.raw()[0], 19);
    let _ = release_tx.send(());
    server.finish();
}

#[test]
fn poll_event_reports_peer_disconnect_as_closed() {
    let server = spawn_mock_server(move |mut stream| {
        setup_with_query(&mut stream);
    });
    let mut client =
        Client::connect_with_options(&server.display, options(Some(Duration::from_secs(2))))
            .unwrap();
    server.finish();
    let err = loop {
        match client.poll_event() {
            Ok(None) => std::thread::sleep(Duration::from_millis(5)),
            Ok(Some(_)) => panic!("unexpected event"),
            Err(err) => break err,
        }
    };
    assert!(matches!(
        err,
        ClientError::Connection(ConnectionError::Closed { .. })
    ));
}

#[test]
fn client_timeout_is_distinct_and_does_not_block_forever() {
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let server = spawn_mock_server(move |mut stream| {
        setup_with_query(&mut stream);
        let _request = read_request(&mut stream);
        let _ = release_rx.recv_timeout(Duration::from_secs(2));
    });
    let mut client =
        Client::connect_with_options(&server.display, options(Some(Duration::from_secs(2))))
            .unwrap();
    client
        .set_read_timeout(Some(Duration::from_millis(40)))
        .unwrap();
    let started = Instant::now();
    let err = client.sync().unwrap_err();
    assert!(matches!(
        err,
        ClientError::Connection(ConnectionError::Timeout { operation: "read" })
    ));
    assert!(started.elapsed() < Duration::from_millis(1000));
    drop(client);
    drop(release_tx);
    server.finish();
}

#[test]
fn borrowed_window_is_usable_for_reads_but_cannot_be_destroyed() {
    let server = spawn_mock_server(move |mut stream| {
        setup_with_query(&mut stream);
        let _get_geometry = read_request(&mut stream);
        let mut reply = simple_reply(2, 0);
        // GetGeometryReply: depth=24, root, x/y, width/height, border.
        reply[1] = 24;
        reply[8..12].copy_from_slice(&0x100u32.to_le_bytes());
        reply[12..14].copy_from_slice(&7u16.to_le_bytes());
        reply[14..16].copy_from_slice(&9u16.to_le_bytes());
        reply[16..18].copy_from_slice(&300u16.to_le_bytes());
        reply[18..20].copy_from_slice(&200u16.to_le_bytes());
        reply[20..22].copy_from_slice(&2u16.to_le_bytes());
        stream.write_all(&reply).unwrap();
        let _hold = stream.read(&mut [0u8; 1]);
    });
    let mut client =
        Client::connect_with_options(&server.display, options(Some(Duration::from_secs(2))))
            .unwrap();
    let borrowed = client.borrow_window(0x00ab_cdef).unwrap();
    assert!(borrowed.is_borrowed());
    let geometry = client.get_geometry(borrowed).unwrap();
    assert_eq!((geometry.x, geometry.y), (7, 9));
    assert_eq!((geometry.width, geometry.height), (300, 200));
    assert!(client.destroy_window(borrowed).is_err());
    client.forget_window(borrowed).unwrap();
    assert!(client.get_geometry(borrowed).is_err());
    drop(client);
    server.finish();
}

#[test]
fn invalidating_resources_clears_handles_without_wire_free() {
    let server = spawn_mock_server(move |mut stream| {
        setup_with_query(&mut stream);
        let mut byte = [0u8; 1];
        assert_eq!(stream.read(&mut byte).unwrap(), 0);
    });
    let mut client =
        Client::connect_with_options(&server.display, options(Some(Duration::from_secs(2))))
            .unwrap();
    let borrowed = client.borrow_window(0x00ab_cdef).unwrap();
    assert_eq!(client.invalidate_resources(), 1);
    let err = client.get_geometry(borrowed).unwrap_err();
    assert!(matches!(
        err,
        ClientError::Resource(ResourceError::StaleHandle { .. })
    ));
    drop(client);
    server.finish();
}
