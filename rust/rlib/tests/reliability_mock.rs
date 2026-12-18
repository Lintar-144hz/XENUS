mod support;

use std::io::Write;
use std::time::Duration;

use support::*;
use xenus_rlib::client::{Client, ClientError, CreateWindowSpec, Window};
use xenus_rlib::connection::{AuthSource, ConnectionOptions};
use xenus_rlib::graphics::{Drawable, GcValues};

fn options() -> ConnectionOptions {
    ConnectionOptions {
        auth: AuthSource::None,
        read_timeout: Some(Duration::from_secs(2)),
        write_timeout: Some(Duration::from_secs(2)),
    }
}

fn finish_setup(stream: &mut std::os::unix::net::UnixStream) {
    let _setup = read_client_setup(stream);
    stream
        .write_all(&setup_success(4096, 0x100, 1024, 768))
        .unwrap();
    let query = read_request(stream);
    assert_eq!(query[0], 98);
    stream.write_all(&query_extension_reply(1, false, 0)).unwrap();
}

#[test]
fn repeated_window_lifecycle_does_not_exhaust_or_leak_xids() {
    let cycles = 250usize;
    let server = spawn_mock_server(move |mut stream| {
        finish_setup(&mut stream);
        for _ in 0..cycles {
            let create = read_request(&mut stream);
            assert_eq!(create[0], 1);
            let destroy = read_request(&mut stream);
            assert_eq!(destroy[0], 4);
        }
    });
    let mut client = Client::connect_with_options(&server.display, options()).unwrap();
    let mut last_handle = None;
    for _ in 0..cycles {
        let window = client
            .create_window(0x100, &CreateWindowSpec::default())
            .unwrap();
        if let Some(previous) = last_handle {
            assert_ne!(window.handle(), previous);
        }
        last_handle = Some(window.handle());
        let _ = client.destroy_window(window).unwrap();
        // Reusing a stale handle must be rejected locally.
        assert!(matches!(
            client.destroy_window(window),
            Err(ClientError::Resource(_))
        ));
    }
    server.finish();
}

#[test]
fn disconnect_surfaces_errors_without_panicking_or_wedging() {
    let server = spawn_mock_server(move |mut stream| {
        finish_setup(&mut stream);
        // Close the connection immediately after setup.
    });
    let mut client = Client::connect_with_options(&server.display, options()).unwrap();
    let window: Result<Window, _> = client.create_window(0x100, &CreateWindowSpec::default());
    // The fire-and-forget create may succeed while buffered or fail with I/O;
    // either way a following synchronous operation must fail cleanly.
    assert!(matches!(client.sync(), Err(ClientError::Connection(_))));
    if let Ok(window) = window {
        assert!(matches!(
            client.destroy_window(window),
            Err(ClientError::Connection(_))
        ));
    }
    assert!(client.flush().is_err() || client.sync().is_err());
    server.finish();
}

#[test]
fn repeated_gc_and_pixmap_lifecycle_is_clean() {
    let cycles = 200usize;
    let server = spawn_mock_server(move |mut stream| {
        finish_setup(&mut stream);
        for _ in 0..cycles {
            let create_gc = read_request(&mut stream);
            assert_eq!(create_gc[0], 55);
            let create_pixmap = read_request(&mut stream);
            assert_eq!(create_pixmap[0], 53);
            let free_gc = read_request(&mut stream);
            assert_eq!(free_gc[0], 60);
            let free_pixmap = read_request(&mut stream);
            assert_eq!(free_pixmap[0], 54);
        }
    });
    let mut client = Client::connect_with_options(&server.display, options()).unwrap();
    let values = GcValues::default();
    for _ in 0..cycles {
        let gc = client
            .create_gc(Drawable::Root, &values)
            .unwrap();
        let pixmap = client
            .create_pixmap(Drawable::Root, 24, 16, 16)
            .unwrap();
        let _ = client.free_gc(gc).unwrap();
        let _ = client.free_pixmap(pixmap).unwrap();
    }
    server.finish();
}
