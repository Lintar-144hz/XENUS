mod support;

use std::io::Write;
use std::net::Shutdown;
use std::thread;
use std::time::Duration;

use support::*;
use xenus_rlib::client::{Client, ClientError, CreateWindowSpec};
use xenus_rlib::connection::{AuthSource, ConnectionError, ConnectionOptions};
use xenus_rlib::error::{EncodeError, ServerErrorCode};
use xenus_rlib::input::*;
use xenus_rlib::protocol::event::Event;
use xenus_rlib::protocol::request;

const KEY_A: u32 = 0x61;
const KEY_A_UPPER: u32 = 0x41;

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

fn grab_reply(sequence: u16, status: u8) -> Vec<u8> {
    let mut b = reply(sequence, 0);
    b[1] = status;
    b
}

fn modifier_reply(sequence: u16, keycodes: &[u8; 8]) -> Vec<u8> {
    let mut b = reply(sequence, 2);
    b[1] = 1;
    b[32..40].copy_from_slice(keycodes);
    b
}

fn keyboard_reply(sequence: u16, per: u8, keysyms: &[u32]) -> Vec<u8> {
    let mut b = reply(sequence, keysyms.len() as u32);
    b[1] = per;
    for (i, value) in keysyms.iter().enumerate() {
        u32le(&mut b, 32 + i * 4, *value);
    }
    b
}

fn key_event(event_type: u8, keycode: u8, state: u16, sequence: u16) -> Vec<u8> {
    let mut b = event_packet(event_type, sequence);
    b[1] = keycode;
    b[4..8].copy_from_slice(&100u32.to_le_bytes());
    b[8..12].copy_from_slice(&0x100u32.to_le_bytes());
    b[12..16].copy_from_slice(&0x200u32.to_le_bytes());
    b[20..22].copy_from_slice(&10i16.to_le_bytes());
    b[22..24].copy_from_slice(&20i16.to_le_bytes());
    b[24..26].copy_from_slice(&5i16.to_le_bytes());
    b[26..28].copy_from_slice(&6i16.to_le_bytes());
    u16le(&mut b, 28, state);
    b[30] = 1;
    b
}

fn focus_event(event_type: u8, window: u32, detail: u8, mode: u8, sequence: u16) -> Vec<u8> {
    let mut b = event_packet(event_type, sequence);
    b[1] = detail;
    b[4..8].copy_from_slice(&window.to_le_bytes());
    b[8] = mode;
    b
}

fn mapping_notify(request: u8, first_keycode: u8, count: u8, sequence: u16) -> Vec<u8> {
    let mut b = event_packet(34, sequence);
    b[1] = request;
    b[4] = first_keycode;
    b[5] = count;
    b
}

fn focus_reply(sequence: u16, revert_to: u8, focus: u32) -> Vec<u8> {
    let mut b = reply(sequence, 0);
    b[1] = revert_to;
    u32le(&mut b, 8, focus);
    b
}

fn pointer_reply(sequence: u16) -> Vec<u8> {
    let mut b = reply(sequence, 0);
    b[1] = 1;
    u32le(&mut b, 8, 0x100);
    u32le(&mut b, 12, 0x201);
    i16le(&mut b, 16, 100);
    i16le(&mut b, 18, 200);
    i16le(&mut b, 20, -5);
    i16le(&mut b, 22, 7);
    u16le(&mut b, 24, SHIFT_MASK | BUTTON_1_MASK);
    b
}

fn translate_reply(sequence: u16) -> Vec<u8> {
    let mut b = reply(sequence, 0);
    b[1] = 1;
    u32le(&mut b, 8, 0x202);
    i16le(&mut b, 12, -12);
    i16le(&mut b, 14, 34);
    b
}

fn wait_big_requests_query(stream: &mut std::os::unix::net::UnixStream) {
    let query = read_request(stream);
    let mut expected = Vec::new();
    request::query_extension(&mut expected, b"BIG-REQUESTS", false).unwrap();
    assert_eq!(query, expected);
    stream.write_all(&query_extension_reply(1, false, 0)).unwrap();
}

#[test]
fn keyboard_and_modifier_mappings_and_modifier_events_flow_through_client() {
    let server = spawn_mock_server(move |mut stream| {
        let _setup = read_client_setup(&mut stream);
        stream.write_all(&setup_success(4096, 0x100, 1024, 768)).unwrap();
        wait_big_requests_query(&mut stream);

        let get_mods = read_request(&mut stream);
        let mut expected = Vec::new();
        request::get_modifier_mapping(&mut expected, false).unwrap();
        assert_eq!(get_mods, expected);
        stream.write_all(&modifier_reply(2, &[50, 66, 37, 64, 113, 133, 0, 0])).unwrap();

        let get_keys = read_request(&mut stream);
        let mut expected = Vec::new();
        request::get_keyboard_mapping(&mut expected, 38, 2, false).unwrap();
        assert_eq!(get_keys, expected);
        stream.write_all(&keyboard_reply(3, 2, &[KEY_A, KEY_A_UPPER, 0x73, 0x53])).unwrap();

        stream.write_all(&key_event(2, 50, 0, 4)).unwrap();
        stream.write_all(&key_event(2, 38, SHIFT_MASK, 4)).unwrap();
        stream.write_all(&key_event(3, 50, SHIFT_MASK, 4)).unwrap();
        stream.write_all(&focus_event(9, 0x100, 0, 0, 4)).unwrap();
        stream.write_all(&focus_event(10, 0x100, 0, 0, 4)).unwrap();
    });

    let mut client = connect(&server.display);
    let modifiers = client.get_modifier_mapping().unwrap();
    assert_eq!(modifiers.modifiers_for_keycode(50), SHIFT_MASK);
    assert_eq!(client.input_state().modifier_mapping(), Some(&modifiers));
    assert!(client.input_state().keyboard_mapping().is_none());

    let keyboard = client
        .get_keyboard_mapping(Keycode(38), 2)
        .unwrap();
    assert_eq!(keyboard.keysym_for_modifiers(Keycode(38), SHIFT_MASK), Some(Keysym(KEY_A_UPPER)));
    assert_eq!(
        client.keysym_for(Keycode(38), SHIFT_MASK),
        Some(Keysym(KEY_A_UPPER))
    );

    let first = client.wait_event().unwrap();
    assert!(matches!(first.decode().unwrap(), Event::KeyPress(_)));
    assert_eq!(client.input_state().modifiers().state(), SHIFT_MASK);

    let second = client.wait_event().unwrap();
    assert!(matches!(second.decode().unwrap(), Event::KeyPress(_)));
    assert_eq!(client.input_state().modifiers().state(), SHIFT_MASK);

    let third = client.wait_event().unwrap();
    assert!(matches!(third.decode().unwrap(), Event::KeyRelease(_)));
    assert_eq!(client.input_state().modifiers().state(), 0);

    let fourth = client.wait_event().unwrap();
    assert!(matches!(fourth.decode().unwrap(), Event::FocusIn(_)));
    assert_eq!(client.input_state().focus().focus(), Some(FocusTarget::Window(0x100)));

    let fifth = client.wait_event().unwrap();
    assert!(matches!(fifth.decode().unwrap(), Event::FocusOut(_)));
    assert_eq!(client.input_state().focus().focus(), None);
    server.finish();
}

#[test]
fn mapping_notify_invalidates_only_the_affected_mapping_cache() {
    let server = spawn_mock_server(move |mut stream| {
        let _setup = read_client_setup(&mut stream);
        stream.write_all(&setup_success(4096, 0x100, 1024, 768)).unwrap();
        wait_big_requests_query(&mut stream);

        let get_mods = read_request(&mut stream);
        let mut expected = Vec::new();
        request::get_modifier_mapping(&mut expected, false).unwrap();
        assert_eq!(get_mods, expected);
        stream.write_all(&modifier_reply(2, &[50, 66, 37, 64, 113, 133, 0, 0])).unwrap();

        let get_keys = read_request(&mut stream);
        let mut expected = Vec::new();
        request::get_keyboard_mapping(&mut expected, 38, 2, false).unwrap();
        assert_eq!(get_keys, expected);
        stream.write_all(&keyboard_reply(3, 2, &[KEY_A, KEY_A_UPPER, 0x73, 0x53])).unwrap();

        stream.write_all(&mapping_notify(9, 12, 3, 3)).unwrap();
        stream.write_all(&mapping_notify(2, 0, 0, 3)).unwrap();
        stream.write_all(&mapping_notify(0, 0, 0, 3)).unwrap();

        let get_mods_again = read_request(&mut stream);
        assert_eq!(get_mods_again, expected_get_modifier_mapping());
        stream.write_all(&modifier_reply(4, &[50, 66, 37, 64, 113, 133, 0, 0])).unwrap();

        stream.write_all(&mapping_notify(1, 38, 2, 5)).unwrap();
    });

    fn expected_get_modifier_mapping() -> Vec<u8> {
        let mut expected = Vec::new();
        request::get_modifier_mapping(&mut expected, false).unwrap();
        expected
    }

    let mut client = connect(&server.display);
    let modifiers = client.get_modifier_mapping().unwrap();
    let keyboard = client.get_keyboard_mapping(Keycode(38), 2).unwrap();
    assert_eq!(client.input_state().modifier_mapping(), Some(&modifiers));
    assert_eq!(client.input_state().keyboard_mapping(), Some(&keyboard));

    // Unknown mapping categories must not invalidate known caches.
    let unknown = client.wait_event().unwrap();
    assert!(matches!(
        unknown.decode().unwrap(),
        Event::MappingNotify(ev) if ev.request == xenus_rlib::protocol::event::MappingRequest::Unknown(9)
    ));
    assert!(client.input_state().modifier_mapping().is_some());
    assert!(client.input_state().keyboard_mapping().is_some());

    // Pointer mapping changes do not affect keyboard or modifier caches.
    let pointer = client.wait_event().unwrap();
    assert!(matches!(
        pointer.decode().unwrap(),
        Event::MappingNotify(ev) if ev.request == xenus_rlib::protocol::event::MappingRequest::Pointer
    ));
    assert!(client.input_state().modifier_mapping().is_some());
    assert!(client.input_state().keyboard_mapping().is_some());

    // Modifier mapping changes invalidate only the modifier cache.
    let modifier = client.wait_event().unwrap();
    assert!(matches!(
        modifier.decode().unwrap(),
        Event::MappingNotify(ev) if ev.request == xenus_rlib::protocol::event::MappingRequest::Modifier && ev.first_keycode == 0 && ev.count == 0
    ));
    assert!(client.input_state().modifier_mapping().is_none());
    assert_eq!(client.input_state().keyboard_mapping(), Some(&keyboard));

    let refreshed = client.get_modifier_mapping().unwrap();
    assert_eq!(client.input_state().modifier_mapping(), Some(&refreshed));

    // Keyboard mapping changes invalidate only the keyboard cache.
    let keyboard_event = client.wait_event().unwrap();
    assert!(matches!(
        keyboard_event.decode().unwrap(),
        Event::MappingNotify(ev) if ev.request == xenus_rlib::protocol::event::MappingRequest::Keyboard && ev.first_keycode == 38 && ev.count == 2
    ));
    assert!(client.input_state().keyboard_mapping().is_none());
    assert_eq!(client.input_state().modifier_mapping(), Some(&refreshed));
    server.finish();
}

#[test]
fn change_keyboard_mapping_encodes_exactly_and_rejects_bad_counts() {
    let server = spawn_mock_server(move |mut stream| {
        let _setup = read_client_setup(&mut stream);
        stream.write_all(&setup_success(4096, 0x100, 1024, 768)).unwrap();
        wait_big_requests_query(&mut stream);
        let change = read_request(&mut stream);
        let mut expected = Vec::new();
        request::change_keyboard_mapping(
            &mut expected,
            38,
            2,
            &[KEY_A, KEY_A_UPPER, 0x73, 0x53],
            false,
        )
        .unwrap();
        assert_eq!(change, expected);
    });

    let mut client = connect(&server.display);
    assert_eq!(
        client
            .change_keyboard_mapping(
                Keycode(38),
                2,
                &[Keysym(KEY_A), Keysym(KEY_A_UPPER), Keysym(0x73), Keysym(0x53)],
            )
            .unwrap(),
        2
    );
    assert!(matches!(
        client.change_keyboard_mapping(Keycode(38), 0, &[Keysym(KEY_A)]),
        Err(ClientError::Encode(EncodeError::InvalidValue {
            field: "keysyms_per_keycode",
            ..
        }))
    ));
    assert!(client.input_state().keyboard_mapping().is_none());
    server.finish();
}

#[test]
fn set_modifier_mapping_returns_status_and_updates_cache_on_success() {
    let server = spawn_mock_server(move |mut stream| {
        let _setup = read_client_setup(&mut stream);
        stream.write_all(&setup_success(4096, 0x100, 1024, 768)).unwrap();
        wait_big_requests_query(&mut stream);
        let set = read_request(&mut stream);
        let mut expected = Vec::new();
        request::set_modifier_mapping(
            &mut expected,
            1,
            &[50, 66, 37, 64, 113, 133, 0, 0],
            false,
        )
        .unwrap();
        assert_eq!(set, expected);
        stream.write_all(&grab_reply(2, 1)).unwrap(); // Busy
        let set2 = read_request(&mut stream);
        assert_eq!(set2, expected);
        stream.write_all(&grab_reply(3, 0)).unwrap(); // Success
    });

    let mut client = connect(&server.display);
    let busy = client
        .set_modifier_mapping(1, &[50, 66, 37, 64, 113, 133, 0, 0])
        .unwrap();
    assert_eq!(busy.status, MappingStatus::Busy);
    assert!(client.input_state().modifier_mapping().is_none());
    let ok = client
        .set_modifier_mapping(1, &[50, 66, 37, 64, 113, 133, 0, 0])
        .unwrap();
    assert_eq!(ok.status, MappingStatus::Success);
    assert_eq!(
        client.input_state().modifier_mapping().unwrap().modifiers_for_keycode(50),
        SHIFT_MASK
    );
    server.finish();
}

#[test]
fn pointer_queries_translation_focus_and_pointer_selection_use_exact_wire() {
    let server = spawn_mock_server(move |mut stream| {
        let _setup = read_client_setup(&mut stream);
        stream.write_all(&setup_success(4096, 0x100, 1024, 768)).unwrap();
        wait_big_requests_query(&mut stream);

        let create = read_request(&mut stream);
        let spec = CreateWindowSpec::default();
        let mut expected = Vec::new();
        request::create_window(
            &mut expected,
            request::CreateWindow {
                depth: spec.depth,
                window: 0x0040_0000,
                parent: 0x100,
                x: spec.x,
                y: spec.y,
                width: spec.width,
                height: spec.height,
                border_width: spec.border_width,
                class: spec.class,
                visual: spec.visual,
                value_mask: 0,
                values: &[],
            },
            false,
        )
        .unwrap();
        assert_eq!(create, expected);

        let query = read_request(&mut stream);
        let mut expected = Vec::new();
        request::query_pointer(&mut expected, 0x0040_0000, false).unwrap();
        assert_eq!(query, expected);
        stream.write_all(&pointer_reply(3)).unwrap();

        let translate = read_request(&mut stream);
        let mut expected = Vec::new();
        request::translate_coords(&mut expected, 0x0040_0000, 0x0040_0000, -8, 9, false).unwrap();
        assert_eq!(translate, expected);
        stream.write_all(&translate_reply(4)).unwrap();

        let focus = read_request(&mut stream);
        let mut expected = Vec::new();
        request::set_input_focus(&mut expected, 1, 0x0040_0000, 0, false).unwrap();
        assert_eq!(focus, expected);

        let get_focus = read_request(&mut stream);
        let mut expected = Vec::new();
        request::get_input_focus(&mut expected, false).unwrap();
        assert_eq!(get_focus, expected);
        stream.write_all(&focus_reply(6, 1, 0x0040_0000)).unwrap();

        let select = read_request(&mut stream);
        let mut expected = Vec::new();
        request::change_window_attributes(
            &mut expected,
            0x0040_0000,
            1 << 11,
            &[BUTTON_PRESS_MASK | POINTER_MOTION_MASK],
            false,
        )
        .unwrap();
        assert_eq!(select, expected);
    });

    let mut client = connect(&server.display);
    let window = client
        .create_window(0x100, &CreateWindowSpec::default())
        .unwrap();

    let pointer = client.query_pointer(window).unwrap();
    assert!(pointer.same_screen);
    assert_eq!(pointer.root, 0x100);
    assert_eq!(pointer.child, 0x201);
    assert_eq!((pointer.root_x, pointer.root_y), (100, 200));
    assert_eq!((pointer.win_x, pointer.win_y), (-5, 7));
    assert_eq!(pointer.mask, SHIFT_MASK | BUTTON_1_MASK);
    assert_eq!(client.input_state().modifiers().state(), SHIFT_MASK | BUTTON_1_MASK);

    let translated = client.translate_coordinates(window, window, -8, 9).unwrap();
    assert!(translated.same_screen);
    assert_eq!(translated.child, 0x202);
    assert_eq!((translated.dst_x, translated.dst_y), (-12, 34));

    assert_eq!(
        client
            .set_input_focus(
                FocusTarget::Window(window.raw()),
                RevertTo::PointerRoot,
                0,
            )
            .unwrap(),
        5
    );
    assert_eq!(
        client.input_state().focus().focus(),
        Some(FocusTarget::Window(window.raw()))
    );
    assert_eq!(
        client.input_state().focus().revert_to(),
        Some(RevertTo::PointerRoot)
    );

    let focus = client.get_input_focus().unwrap();
    assert_eq!(focus.revert_to, RevertTo::PointerRoot as u8);
    assert_eq!(focus.focus, window.raw());
    assert_eq!(
        client.input_state().focus().focus(),
        Some(FocusTarget::Window(window.raw()))
    );

    assert_eq!(
        client
            .select_pointer_events(window, BUTTON_PRESS_MASK | POINTER_MOTION_MASK)
            .unwrap(),
        7
    );
    assert!(matches!(
        client.select_pointer_events(window, 0x1),
        Err(ClientError::Encode(EncodeError::InvalidValue {
            field: "pointer_mask",
            ..
        }))
    ));
    server.finish();
}

#[test]
fn grab_status_ownership_and_cleanup_are_explicit() {
    let server = spawn_mock_server(move |mut stream| {
        let _setup = read_client_setup(&mut stream);
        stream.write_all(&setup_success(4096, 0x100, 1024, 768)).unwrap();
        wait_big_requests_query(&mut stream);

        let create = read_request(&mut stream);
        assert_eq!(create[0], 1);
        let get_mods = read_request(&mut stream);
        let mut expected = Vec::new();
        request::get_modifier_mapping(&mut expected, false).unwrap();
        assert_eq!(get_mods, expected);
        stream.write_all(&modifier_reply(3, &[50, 66, 37, 64, 113, 133, 0, 0])).unwrap();

        let grab_kb = read_request(&mut stream);
        let mut expected = Vec::new();
        request::grab_keyboard(&mut expected, true, 0x0040_0000, 10, 1, 0, false).unwrap();
        assert_eq!(grab_kb, expected);
        stream.write_all(&grab_reply(4, 0)).unwrap();

        let grab_kb_again = read_request(&mut stream);
        let mut expected = Vec::new();
        request::grab_keyboard(&mut expected, true, 0x0040_0000, 11, 1, 0, false).unwrap();
        assert_eq!(grab_kb_again, expected);
        stream.write_all(&grab_reply(5, 1)).unwrap();

        let grab_ptr = read_request(&mut stream);
        let mut expected = Vec::new();
        request::grab_pointer(
            &mut expected,
            false,
            0x0040_0000,
            BUTTON_PRESS_MASK | POINTER_MOTION_MASK,
            0,
            1,
            0,
            0,
            12,
            false,
        )
        .unwrap();
        assert_eq!(grab_ptr, expected);
        stream.write_all(&grab_reply(6, 0)).unwrap();

        let ungrab_kb = read_request(&mut stream);
        let mut expected = Vec::new();
        request::ungrab_keyboard(&mut expected, 20, false).unwrap();
        assert_eq!(ungrab_kb, expected);

        let ungrab_ptr = read_request(&mut stream);
        let mut expected = Vec::new();
        request::ungrab_pointer(&mut expected, 20, false).unwrap();
        assert_eq!(ungrab_ptr, expected);
    });

    let mut client = connect(&server.display);
    let window = client
        .create_window(0x100, &CreateWindowSpec::default())
        .unwrap();
    let _ = client.get_modifier_mapping().unwrap();

    let kb = client
        .grab_keyboard(window, true, GrabMode::Async, GrabMode::Sync, 10)
        .unwrap();
    assert_eq!(kb.status, GrabStatus::Success);
    let owner = client.input_state().keyboard_grab().unwrap();
    assert_eq!(owner.window, window.raw());
    assert_eq!(owner.sequence, 4);
    assert_eq!(owner.time, 10);

    let again = client
        .grab_keyboard(window, true, GrabMode::Async, GrabMode::Sync, 11)
        .unwrap();
    assert_eq!(again.status, GrabStatus::AlreadyGrabbed);
    assert_eq!(client.input_state().keyboard_grab().unwrap().time, 10);

    let ptr = client
        .grab_pointer(
            window,
            false,
            BUTTON_PRESS_MASK | POINTER_MOTION_MASK,
            GrabMode::Sync,
            GrabMode::Async,
            None,
            0,
            12,
        )
        .unwrap();
    assert_eq!(ptr.status, GrabStatus::Success);
    assert_eq!(client.input_state().pointer_grab().unwrap().sequence, 6);

    client.release_grabs(20).unwrap();
    assert!(client.input_state().keyboard_grab().is_none());
    assert!(client.input_state().pointer_grab().is_none());
    server.finish();
}

#[test]
fn modifier_mapping_keycodes_are_validated_on_request_and_reply() {
    let server = spawn_mock_server(move |mut stream| {
        let _setup = read_client_setup(&mut stream);
        stream.write_all(&setup_success(4096, 0x100, 1024, 768)).unwrap();
        wait_big_requests_query(&mut stream);

        let get_mods = read_request(&mut stream);
        assert_eq!(get_mods[0], 119);
        stream
            .write_all(&modifier_reply(2, &[7, 0, 0, 0, 0, 0, 0, 0]))
            .unwrap();

        let set = read_request(&mut stream);
        assert_eq!(set[0], 118);
        stream.write_all(&grab_reply(3, 0)).unwrap();
    });

    let mut client = connect(&server.display);
    let err = client.get_modifier_mapping().unwrap_err();
    assert!(matches!(
        err,
        ClientError::Input(InputError::KeycodeOutOfRange { keycode: 7 })
    ));
    assert!(client.input_state().modifier_mapping().is_none());

    let err = client
        .set_modifier_mapping(1, &[7, 0, 0, 0, 0, 0, 0, 0])
        .unwrap_err();
    assert!(matches!(
        err,
        ClientError::Input(InputError::KeycodeOutOfRange { keycode: 7 })
    ));

    let ok = client
        .set_modifier_mapping(1, &[8, 0, 0, 0, 0, 0, 0, 255])
        .unwrap();
    assert_eq!(ok.status, MappingStatus::Success);
    assert_eq!(
        client
            .input_state()
            .modifier_mapping()
            .unwrap()
            .keycodes_for(Modifier::Mod5),
        &[255]
    );
    server.finish();
}

#[test]
fn grab_ungrab_time_and_malformed_reply_preserve_consistent_ownership() {
    let server = spawn_mock_server(move |mut stream| {
        let _setup = read_client_setup(&mut stream);
        stream.write_all(&setup_success(4096, 0x100, 1024, 768)).unwrap();
        wait_big_requests_query(&mut stream);

        assert_eq!(read_request(&mut stream)[0], 1); // create window
        let grab_kb = read_request(&mut stream);
        assert_eq!(grab_kb[0], 31);
        stream.write_all(&grab_reply(3, 0)).unwrap();

        let old_ungrab_kb = read_request(&mut stream);
        assert_eq!(old_ungrab_kb[0], 32);
        assert_eq!(&old_ungrab_kb[4..8], &9u32.to_le_bytes());
        let ungrab_kb = read_request(&mut stream);
        assert_eq!(ungrab_kb[0], 32);
        assert_eq!(&ungrab_kb[4..8], &10u32.to_le_bytes());

        let grab_ptr = read_request(&mut stream);
        assert_eq!(grab_ptr[0], 26);
        stream.write_all(&grab_reply(6, 0)).unwrap();
        let old_ungrab_ptr = read_request(&mut stream);
        assert_eq!(old_ungrab_ptr[0], 27);
        assert_eq!(&old_ungrab_ptr[4..8], &19u32.to_le_bytes());

        let malformed_grab_ptr = read_request(&mut stream);
        assert_eq!(malformed_grab_ptr[0], 26);
        stream.write_all(&grab_reply(8, 5)).unwrap();
    });

    let mut client = connect(&server.display);
    let window = client
        .create_window(0x100, &CreateWindowSpec::default())
        .unwrap();

    assert_eq!(
        client
            .grab_keyboard(window, true, GrabMode::Async, GrabMode::Async, 10)
            .unwrap()
            .status,
        GrabStatus::Success
    );
    client.ungrab_keyboard(9).unwrap();
    assert!(client.input_state().keyboard_grab().is_some());
    client.ungrab_keyboard(10).unwrap();
    assert!(client.input_state().keyboard_grab().is_none());

    assert_eq!(
        client
            .grab_pointer(
                window,
                false,
                BUTTON_PRESS_MASK,
                GrabMode::Async,
                GrabMode::Async,
                None,
                0,
                20,
            )
            .unwrap()
            .status,
        GrabStatus::Success
    );
    client.ungrab_pointer(19).unwrap();
    assert!(client.input_state().pointer_grab().is_some());
    let err = client
        .grab_pointer(
            window,
            false,
            BUTTON_PRESS_MASK,
            GrabMode::Async,
            GrabMode::Async,
            None,
            0,
            21,
        )
        .unwrap_err();
    assert!(matches!(err, ClientError::Decode(_)));
    assert!(client.input_state().pointer_grab().is_none());
    assert_eq!(
        client.input_state().pointer_grab_state(),
        GrabOwnershipState::Uncertain
    );
    server.finish();
}

#[test]
fn grab_timeout_marks_ownership_uncertain_without_claiming_old_or_new() {
    let server = spawn_mock_server(move |mut stream| {
        let _setup = read_client_setup(&mut stream);
        stream.write_all(&setup_success(4096, 0x100, 1024, 768)).unwrap();
        wait_big_requests_query(&mut stream);
        assert_eq!(read_request(&mut stream)[0], 1); // create window

        let grab_kb = read_request(&mut stream);
        assert_eq!(grab_kb[0], 31);
        stream.write_all(&grab_reply(3, 0)).unwrap();

        let timed_out_grab = read_request(&mut stream);
        assert_eq!(timed_out_grab[0], 31);
        assert_eq!(&timed_out_grab[8..12], &20u32.to_le_bytes());
        thread::sleep(Duration::from_millis(150));
    });

    let mut client = Client::connect_with_options(
        &server.display,
        ConnectionOptions {
            auth: AuthSource::None,
            read_timeout: Some(Duration::from_millis(40)),
            write_timeout: Some(Duration::from_secs(2)),
        },
    )
    .unwrap();
    let window = client
        .create_window(0x100, &CreateWindowSpec::default())
        .unwrap();
    assert_eq!(
        client
            .grab_keyboard(window, true, GrabMode::Async, GrabMode::Async, 10)
            .unwrap()
            .status,
        GrabStatus::Success
    );
    assert!(client.input_state().keyboard_grab().is_some());

    let err = client
        .grab_keyboard(window, true, GrabMode::Async, GrabMode::Async, 20)
        .unwrap_err();
    assert!(matches!(
        err,
        ClientError::Connection(ConnectionError::Timeout { operation: "read" })
    ));
    assert!(client.input_state().keyboard_grab().is_none());
    assert_eq!(
        client.input_state().keyboard_grab_state(),
        GrabOwnershipState::Uncertain
    );
    server.finish();
}

#[test]
fn grab_timeout_without_prior_ownership_is_explicitly_uncertain() {
    let server = spawn_mock_server(move |mut stream| {
        let _setup = read_client_setup(&mut stream);
        stream.write_all(&setup_success(4096, 0x100, 1024, 768)).unwrap();
        wait_big_requests_query(&mut stream);
        assert_eq!(read_request(&mut stream)[0], 1); // create window

        let grab_ptr = read_request(&mut stream);
        assert_eq!(grab_ptr[0], 26);
        thread::sleep(Duration::from_millis(150));
    });

    let mut client = Client::connect_with_options(
        &server.display,
        ConnectionOptions {
            auth: AuthSource::None,
            read_timeout: Some(Duration::from_millis(40)),
            write_timeout: Some(Duration::from_secs(2)),
        },
    )
    .unwrap();
    let window = client
        .create_window(0x100, &CreateWindowSpec::default())
        .unwrap();
    assert_eq!(
        client.input_state().pointer_grab_state(),
        GrabOwnershipState::None
    );

    let err = client
        .grab_pointer(
            window,
            false,
            BUTTON_PRESS_MASK,
            GrabMode::Async,
            GrabMode::Async,
            None,
            0,
            20,
        )
        .unwrap_err();
    assert!(matches!(
        err,
        ClientError::Connection(ConnectionError::Timeout { operation: "read" })
    ));
    assert!(client.input_state().pointer_grab().is_none());
    assert_eq!(
        client.input_state().pointer_grab_state(),
        GrabOwnershipState::Uncertain
    );
    server.finish();
}

#[test]
fn grab_closed_connection_marks_ownership_uncertain() {
    let server = spawn_mock_server(move |mut stream| {
        let _setup = read_client_setup(&mut stream);
        stream.write_all(&setup_success(4096, 0x100, 1024, 768)).unwrap();
        wait_big_requests_query(&mut stream);
        assert_eq!(read_request(&mut stream)[0], 1); // create window
        let grab_kb = read_request(&mut stream);
        assert_eq!(grab_kb[0], 31);
        // Drop the connection without sending a reply.
    });

    let mut client = connect(&server.display);
    let window = client
        .create_window(0x100, &CreateWindowSpec::default())
        .unwrap();
    let err = client
        .grab_keyboard(window, true, GrabMode::Async, GrabMode::Async, 10)
        .unwrap_err();
    assert!(matches!(
        err,
        ClientError::Connection(ConnectionError::Closed { .. })
    ));
    assert!(client.input_state().keyboard_grab().is_none());
    assert_eq!(
        client.input_state().keyboard_grab_state(),
        GrabOwnershipState::Uncertain
    );
    server.finish();
}

#[test]
fn grab_known_server_failure_preserves_existing_ownership() {
    let server = spawn_mock_server(move |mut stream| {
        let _setup = read_client_setup(&mut stream);
        stream.write_all(&setup_success(4096, 0x100, 1024, 768)).unwrap();
        wait_big_requests_query(&mut stream);
        assert_eq!(read_request(&mut stream)[0], 1); // create window

        let first = read_request(&mut stream);
        assert_eq!(first[0], 31);
        stream.write_all(&grab_reply(3, 0)).unwrap();

        let second = read_request(&mut stream);
        assert_eq!(second[0], 31);
        stream
            .write_all(&server_error(4, ServerErrorCode::BadAccess.as_u8(), 0, 1, 31))
            .unwrap();
    });

    let mut client = connect(&server.display);
    let window = client
        .create_window(0x100, &CreateWindowSpec::default())
        .unwrap();
    assert_eq!(
        client
            .grab_keyboard(window, true, GrabMode::Async, GrabMode::Async, 10)
            .unwrap()
            .status,
        GrabStatus::Success
    );
    let err = client
        .grab_keyboard(window, true, GrabMode::Async, GrabMode::Async, 20)
        .unwrap_err();
    assert!(matches!(
        err,
        ClientError::Connection(ConnectionError::Server(_))
    ));
    let owner = client.input_state().keyboard_grab().unwrap();
    assert_eq!(owner.time, 10);
    assert_eq!(owner.sequence, 3);
    assert_eq!(
        client.input_state().keyboard_grab_state(),
        GrabOwnershipState::Owned(*owner)
    );
    server.finish();
}

#[test]
fn ambiguous_ungrab_flush_marks_ownership_uncertain_and_release_attempts_both() {
    let server = spawn_mock_server(move |mut stream| {
        let _setup = read_client_setup(&mut stream);
        stream.write_all(&setup_success(4096, 0x100, 1024, 768)).unwrap();
        wait_big_requests_query(&mut stream);
        assert_eq!(read_request(&mut stream)[0], 1); // create window

        let grab_kb = read_request(&mut stream);
        assert_eq!(grab_kb[0], 31);
        stream.write_all(&grab_reply(3, 0)).unwrap();

        let grab_ptr = read_request(&mut stream);
        assert_eq!(grab_ptr[0], 26);
        stream.write_all(&grab_reply(4, 0)).unwrap();

        // Force subsequent writes to fail deterministically.
        let _ = stream.shutdown(Shutdown::Both);
    });

    let mut client = connect(&server.display);
    let window = client
        .create_window(0x100, &CreateWindowSpec::default())
        .unwrap();
    assert_eq!(
        client
            .grab_keyboard(window, true, GrabMode::Async, GrabMode::Async, 10)
            .unwrap()
            .status,
        GrabStatus::Success
    );
    assert_eq!(
        client
            .grab_pointer(
                window,
                false,
                BUTTON_PRESS_MASK,
                GrabMode::Async,
                GrabMode::Async,
                None,
                0,
                20,
            )
            .unwrap()
            .status,
        GrabStatus::Success
    );
    server.finish();

    assert!(client.release_grabs(0).is_err());
    assert!(client.input_state().keyboard_grab().is_none());
    assert_eq!(
        client.input_state().keyboard_grab_state(),
        GrabOwnershipState::Uncertain
    );
    assert!(client.input_state().pointer_grab().is_none());
    assert_eq!(
        client.input_state().pointer_grab_state(),
        GrabOwnershipState::Uncertain
    );
}

#[test]
fn grab_server_error_does_not_claim_ownership() {
    let server = spawn_mock_server(move |mut stream| {
        let _setup = read_client_setup(&mut stream);
        stream.write_all(&setup_success(4096, 0x100, 1024, 768)).unwrap();
        wait_big_requests_query(&mut stream);
        let create = read_request(&mut stream);
        assert_eq!(create[0], 1);
        let grab = read_request(&mut stream);
        assert_eq!(grab[0], 31);
        stream
            .write_all(&server_error(3, ServerErrorCode::BadAccess.as_u8(), 0, 1, 31))
            .unwrap();
    });

    let mut client = connect(&server.display);
    let window = client
        .create_window(0x100, &CreateWindowSpec::default())
        .unwrap();
    let err = client
        .grab_keyboard(window, false, GrabMode::Async, GrabMode::Async, 0)
        .unwrap_err();
    assert!(matches!(err, ClientError::Connection(xenus_rlib::connection::ConnectionError::Server(_))));
    assert!(client.input_state().keyboard_grab().is_none());
    assert!(client.pending_errors() == 0); // error was consumed as the grab reply
    server.finish();
}
