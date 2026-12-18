use std::time::Duration;

use xenus_rlib::client::{Client, ClientError, CreateWindowSpec, WindowAttributes};
use xenus_rlib::connection::{AuthSource, ConnectionOptions};
use xenus_rlib::input::*;

const FOCUS_CHANGE_MASK: u32 = 1 << 21;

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

#[test]
fn keyboard_pointer_focus_and_grab_roundtrips_work_on_xvfb() {
    let Some(mut client) = connect_xvfb() else {
        return;
    };

    let min_keycode = Keycode(client.setup().min_keycode);
    let keyboard = client.get_keyboard_mapping(min_keycode, 1).unwrap();
    assert!(keyboard.keysyms_per_keycode() > 0);
    assert_eq!(keyboard.first_keycode(), min_keycode);
    assert_eq!(keyboard.keycode_count(), 1);
    assert_eq!(keyboard.keysyms().len(), usize::from(keyboard.keysyms_per_keycode()));
    assert_eq!(client.input_state().keyboard_mapping(), Some(&keyboard));

    let modifiers = client.get_modifier_mapping().unwrap();
    assert!(modifiers.keycodes_per_modifier() > 0);
    assert_eq!(
        modifiers.keycodes().len(),
        usize::from(modifiers.keycodes_per_modifier()) * 8
    );
    assert_eq!(client.input_state().modifier_mapping(), Some(&modifiers));

    // Change one keycode mapping, verify it, then restore the original mapping.
    let original = keyboard.keysyms_for(min_keycode).unwrap().to_vec();
    let per = keyboard.keysyms_per_keycode();
    let new = vec![Keysym(KEY_A), Keysym(KEY_A_UPPER)];
    if per == 2 {
        client
            .change_keyboard_mapping(min_keycode, per, &new)
            .unwrap();
        let changed = client.get_keyboard_mapping(min_keycode, 1).unwrap();
        assert_eq!(changed.keysyms_for(min_keycode), Some(new.as_slice()));
    }
    client
        .change_keyboard_mapping(min_keycode, per, &original)
        .unwrap();
    let restored = client.get_keyboard_mapping(min_keycode, 1).unwrap();
    assert_eq!(restored.keysyms_for(min_keycode), Some(original.as_slice()));

    let spec = CreateWindowSpec {
        x: 10,
        y: 10,
        width: 120,
        height: 80,
        attributes: WindowAttributes {
            event_mask: Some(
                KEY_PRESS_MASK
                    | KEY_RELEASE_MASK
                    | BUTTON_PRESS_MASK
                    | BUTTON_RELEASE_MASK
                    | POINTER_MOTION_MASK
                    | FOCUS_CHANGE_MASK,
            ),
            ..WindowAttributes::default()
        },
        ..CreateWindowSpec::default()
    };
    let window = client.create_window(client.root(), &spec).unwrap();
    client.map_window(window).unwrap();
    let _ = client.get_geometry(window).unwrap();

    let pointer = client.query_pointer(window).unwrap();
    assert!(pointer.same_screen);
    assert_eq!(pointer.root, client.root());

    let translated = client.translate_coordinates(window, window, 15, 25).unwrap();
    assert!(translated.same_screen);
    assert_eq!((translated.dst_x, translated.dst_y), (15, 25));

    client
        .set_input_focus(
            FocusTarget::Window(window.raw()),
            RevertTo::Parent,
            0,
        )
        .unwrap();
    let focus = client.get_input_focus().unwrap();
    assert_eq!(focus.focus, window.raw());
    assert_eq!(
        client.input_state().focus().focus(),
        Some(FocusTarget::Window(window.raw()))
    );

    let mut saw_focus = false;
    while let Some(event) = client.poll_event().unwrap() {
        if matches!(event.decode().unwrap(), xenus_rlib::protocol::event::Event::FocusIn(_)) {
            saw_focus = true;
        }
    }
    assert!(saw_focus, "expected FocusIn event for focused window");

    let keyboard_grab = client
        .grab_keyboard(window, true, GrabMode::Async, GrabMode::Async, 0)
        .unwrap();
    assert_eq!(keyboard_grab.status, GrabStatus::Success);
    assert!(client.input_state().keyboard_grab().is_some());
    client.ungrab_keyboard(0).unwrap();
    assert!(client.input_state().keyboard_grab().is_none());

    let pointer_grab = client
        .grab_pointer(
            window,
            true,
            BUTTON_PRESS_MASK | BUTTON_RELEASE_MASK | POINTER_MOTION_MASK,
            GrabMode::Async,
            GrabMode::Async,
            None,
            0,
            0,
        )
        .unwrap();
    assert_eq!(pointer_grab.status, GrabStatus::Success);
    assert!(client.input_state().pointer_grab().is_some());
    client.ungrab_pointer(0).unwrap();
    assert!(client.input_state().pointer_grab().is_none());

    client.destroy_window(window).unwrap();
}
