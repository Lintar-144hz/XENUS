use std::time::Duration;

use xenus_rlib::client::{
    Client, ClientError, CreateWindowSpec, PropertyMode, WindowAttributes, WindowConfig,
};
use xenus_rlib::connection::{AuthSource, ConnectionOptions};
use xenus_rlib::protocol::event::{decode_event, Event};
use xenus_rlib::protocol::reply::{MapState, PropertyFormat};
use xenus_rlib::resource::ResourceError;

const EXPOSURE_MASK: u32 = 1 << 15;
const STRUCTURE_NOTIFY_MASK: u32 = 1 << 17;
const PROPERTY_CHANGE_MASK: u32 = 1 << 22;

fn connect_xvfb() -> Option<Client> {
    let options = ConnectionOptions {
        auth: AuthSource::default(),
        read_timeout: Some(Duration::from_secs(5)),
        write_timeout: Some(Duration::from_secs(5)),
    };
    match Client::connect_with_options(&xenus_rlib::connection::display::Display::from_env().ok()?, options) {
        Ok(client) => Some(client),
        Err(ClientError::Display(_)) => None,
        Err(err) => panic!("connect to Xvfb failed: {err}"),
    }
}

#[test]
fn window_properties_events_and_cleanup_work_on_xvfb() {
    let Some(mut client) = connect_xvfb() else {
        return;
    };

    let attributes = WindowAttributes {
        override_redirect: Some(false),
        event_mask: Some(EXPOSURE_MASK | STRUCTURE_NOTIFY_MASK | PROPERTY_CHANGE_MASK),
        ..WindowAttributes::default()
    };
    let spec = CreateWindowSpec {
        x: 10,
        y: 20,
        width: 200,
        height: 120,
        attributes,
        ..CreateWindowSpec::default()
    };
    let window = client.create_window(client.root(), &spec).unwrap();
    client.map_window(window).unwrap();

    let geometry = client.get_geometry(window).unwrap();
    assert_eq!((geometry.x, geometry.y), (10, 20));
    assert_eq!((geometry.width, geometry.height), (200, 120));

    let config = WindowConfig {
        x: Some(30),
        y: Some(40),
        width: Some(240),
        height: Some(160),
        ..WindowConfig::default()
    };
    client.configure_window(window, &config).unwrap();
    let geometry = client.get_geometry(window).unwrap();
    assert_eq!((geometry.x, geometry.y), (30, 40));
    assert_eq!((geometry.width, geometry.height), (240, 160));

    let new_attributes = WindowAttributes {
        override_redirect: Some(true),
        ..WindowAttributes::default()
    };
    client
        .change_window_attributes(window, &new_attributes)
        .unwrap();
    let attrs = client.get_window_attributes(window).unwrap();
    assert!(attrs.override_redirect);
    assert_eq!(attrs.map_state, MapState::Viewable);

    let tree = client.query_tree(window).unwrap();
    assert_eq!(tree.root, client.root());
    assert_eq!(tree.parent, client.root());
    assert!(tree.children.is_empty());

    let property = client.intern_atom(b"XENUS_STAGE3_PROP").unwrap();
    assert_ne!(property, 0);
    assert_eq!(
        client.get_atom_name(property).unwrap(),
        b"XENUS_STAGE3_PROP"
    );
    let property_type = client.intern_atom(b"XENUS_STAGE3_TYPE").unwrap();

    client
        .change_property(
            window,
            property,
            property_type,
            8,
            &[1, 2, 3, 4],
            PropertyMode::Replace,
        )
        .unwrap();
    let bytes = client
        .get_property(window, property, property_type, 0, 4, false)
        .unwrap();
    assert_eq!(bytes.format, PropertyFormat::Bytes);
    assert_eq!(bytes.data, vec![1, 2, 3, 4]);

    client
        .change_property_u16(
            window,
            property,
            property_type,
            &[0x1122, 0x3344],
            PropertyMode::Replace,
        )
        .unwrap();
    let words = client
        .get_property(window, property, property_type, 0, 4, false)
        .unwrap();
    assert_eq!(words.format, PropertyFormat::Words);
    assert_eq!(words.as_u16().unwrap(), vec![0x1122, 0x3344]);

    client
        .change_property_u32(
            window,
            property,
            property_type,
            &[0xdead_beef, 0x0102_0304],
            PropertyMode::Replace,
        )
        .unwrap();
    let longs = client
        .get_property(window, property, property_type, 0, 4, false)
        .unwrap();
    assert_eq!(longs.format, PropertyFormat::Longs);
    assert_eq!(longs.as_u32().unwrap(), vec![0xdead_beef, 0x0102_0304]);

    let large: Vec<u8> = (0..300_000usize).map(|i| (i % 251) as u8).collect();
    client
        .change_property(
            window,
            property,
            property_type,
            8,
            &large,
            PropertyMode::Replace,
        )
        .unwrap();
    let all = client
        .get_property_all(window, property, property_type, 400_000)
        .unwrap();
    assert_eq!(all.format, PropertyFormat::Bytes);
    assert_eq!(all.data.len(), large.len());
    assert_eq!(all.data, large);

    client.unmap_window(window).unwrap();
    client.map_window(window).unwrap();
    // A reply after mapping acts as a synchronization point for queued events.
    let _ = client.get_geometry(window).unwrap();

    let mut map_notifications = 0;
    let mut property_notifications = 0;
    while let Some(event) = client.poll_event().unwrap() {
        match decode_event(event.raw()).unwrap() {
            Event::MapNotify(_) => map_notifications += 1,
            Event::PropertyNotify(_) => property_notifications += 1,
            _ => {}
        }
    }
    assert!(map_notifications >= 1, "expected MapNotify events");
    assert!(
        property_notifications >= 1,
        "expected PropertyNotify events"
    );

    client.delete_property(window, property).unwrap();
    let missing = client
        .get_property(window, property, 0, 0, 4, false)
        .unwrap();
    assert!(missing.is_empty());
    assert_eq!(missing.format, PropertyFormat::None);
    assert!(missing.data.is_empty());

    client.destroy_window(window).unwrap();
    assert!(matches!(
        client.get_geometry(window),
        Err(ClientError::Resource(ResourceError::StaleHandle { .. }))
    ));
}
