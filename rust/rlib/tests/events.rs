use xenus_rlib::events::{
    EventQueue, EventQueueConfig, EventQueueError, EVENT_TYPE_EXPOSE, EVENT_TYPE_MOTION_NOTIFY,
};
use xenus_rlib::protocol::event::Event;

fn base_event(event_type: u8, sequence: u16) -> Vec<u8> {
    let mut raw = vec![0u8; 32];
    raw[0] = event_type;
    raw[2..4].copy_from_slice(&sequence.to_le_bytes());
    raw
}

fn expose(seq: u16, window: u32, x: u16, y: u16, w: u16, h: u16, count: u16) -> Vec<u8> {
    let mut raw = base_event(EVENT_TYPE_EXPOSE, seq);
    raw[4..8].copy_from_slice(&window.to_le_bytes());
    raw[8..10].copy_from_slice(&x.to_le_bytes());
    raw[10..12].copy_from_slice(&y.to_le_bytes());
    raw[12..14].copy_from_slice(&w.to_le_bytes());
    raw[14..16].copy_from_slice(&h.to_le_bytes());
    raw[16..18].copy_from_slice(&count.to_le_bytes());
    raw
}

fn motion(seq: u16, window: u32, state: u16, x: i16, y: i16) -> Vec<u8> {
    let mut raw = base_event(EVENT_TYPE_MOTION_NOTIFY, seq);
    raw[12..16].copy_from_slice(&window.to_le_bytes());
    raw[24..26].copy_from_slice(&x.to_le_bytes());
    raw[26..28].copy_from_slice(&y.to_le_bytes());
    raw[28..30].copy_from_slice(&state.to_le_bytes());
    raw[30] = 1;
    raw
}

#[test]
fn queue_bounds_bytes_and_events_without_dropping() {
    let mut q = EventQueue::new(EventQueueConfig {
        max_events: 2,
        max_bytes: 64,
        ..EventQueueConfig::default()
    })
    .unwrap();
    q.push_raw(base_event(19, 1)).unwrap();
    q.push_raw(base_event(19, 2)).unwrap();
    assert!(matches!(
        q.push_raw(base_event(19, 3)),
        Err(EventQueueError::QueueFull { .. })
    ));
    assert_eq!(q.len(), 2);
    assert_eq!(q.bytes(), 64);
    assert_eq!(q.pop().unwrap().sequence(), 1);
    assert_eq!(q.pop().unwrap().sequence(), 2);
    assert!(q.pop().is_none());
    assert_eq!(q.bytes(), 0);
    assert!(matches!(
        EventQueue::new(EventQueueConfig {
            max_events: 0,
            ..EventQueueConfig::default()
        }),
        Err(EventQueueError::InvalidConfig)
    ));
}

#[test]
fn coalesces_adjacent_motion_and_expose_only() {
    let mut q = EventQueue::new(EventQueueConfig {
        max_events: 8,
        max_bytes: 4096,
        coalesce_motion: true,
        coalesce_expose: true,
    })
    .unwrap();
    q.push_raw(motion(1, 10, 0, 1, 1)).unwrap();
    q.push_raw(motion(2, 10, 0, 5, 6)).unwrap();
    q.push_raw(base_event(19, 3)).unwrap();
    q.push_raw(motion(4, 10, 0, 9, 9)).unwrap();
    assert_eq!(q.coalesced_motion(), 1);
    assert_eq!(q.len(), 3);
    assert_eq!(q.pop().unwrap().sequence(), 2);
    assert_eq!(q.pop().unwrap().sequence(), 3);
    assert_eq!(q.pop().unwrap().sequence(), 4);

    q.push_raw(expose(10, 20, 2, 3, 4, 5, 1)).unwrap();
    q.push_raw(expose(11, 20, 10, 12, 3, 4, 0)).unwrap();
    assert_eq!(q.coalesced_expose(), 1);
    let merged = q.pop().unwrap();
    assert_eq!(merged.sequence(), 11);
    match merged.decode().unwrap() {
        Event::Expose(ev) => {
            assert_eq!((ev.x, ev.y, ev.width, ev.height), (2, 3, 11, 13));
        }
        other => panic!("unexpected event {other:?}"),
    }
}

#[test]
fn rejects_malformed_events_and_dispatch_preserves_order() {
    let mut q = EventQueue::new(EventQueueConfig::default()).unwrap();
    assert!(q.push_raw(vec![0u8; 31]).is_err());
    assert!(q.is_empty());

    q.push_raw(base_event(28, 1)).unwrap();
    q.push_raw(base_event(23, 2)).unwrap();
    q.push_raw(base_event(28, 3)).unwrap();
    let mut seen = Vec::new();
    let count = q
        .dispatch_matching(
            |event| matches!(event, Event::PropertyNotify(_)),
            |_| seen.push('p'),
        )
        .unwrap();
    assert_eq!(count, 2);
    assert_eq!(seen, vec!['p', 'p']);
    assert_eq!(q.len(), 1);
    assert_eq!(q.pop().unwrap().sequence(), 2);
}

#[test]
fn motion_coalescing_preserves_child_hint_and_send_event_differences() {
    let mut q = EventQueue::new(EventQueueConfig {
        max_events: 8,
        max_bytes: 4096,
        coalesce_motion: true,
        coalesce_expose: false,
    })
    .unwrap();
    let mut a = motion(1, 10, 0, 1, 1);
    let mut b = a.clone();
    b[2..4].copy_from_slice(&2u16.to_le_bytes());
    // Different child window must not coalesce.
    b[16..20].copy_from_slice(&99u32.to_le_bytes());
    q.push_raw(a.clone()).unwrap();
    q.push_raw(b.clone()).unwrap();
    assert_eq!(q.coalesced_motion(), 0);
    assert_eq!(q.len(), 2);

    // Different is_hint detail must not coalesce.
    let c = motion(3, 10, 0, 2, 2);
    let mut d = c.clone();
    d[1] = 1;
    q.clear();
    q.push_raw(c).unwrap();
    q.push_raw(d).unwrap();
    assert_eq!(q.coalesced_motion(), 0);

    // Different send_event bit must not coalesce.
    let e = motion(4, 10, 0, 3, 3);
    let mut f = e.clone();
    f[0] |= 0x80;
    q.clear();
    q.push_raw(e).unwrap();
    q.push_raw(f).unwrap();
    assert_eq!(q.coalesced_motion(), 0);

    a[1] = 0;
    q.clear();
    q.push_raw(a.clone()).unwrap();
    let mut same = a;
    same[2..4].copy_from_slice(&5u16.to_le_bytes());
    q.push_raw(same).unwrap();
    assert_eq!(q.coalesced_motion(), 1);
}

#[test]
fn expose_coalescing_preserves_send_event_boundary() {
    let mut q = EventQueue::new(EventQueueConfig {
        max_events: 8,
        max_bytes: 4096,
        coalesce_motion: false,
        coalesce_expose: true,
    })
    .unwrap();

    let mut real = expose(1, 20, 2, 3, 4, 5, 1);
    real[0] &= 0x7f;
    let mut synthetic = expose(2, 20, 10, 12, 3, 4, 1);
    synthetic[0] |= 0x80;

    q.push_raw(real.clone()).unwrap();
    q.push_raw(synthetic.clone()).unwrap();
    assert_eq!(q.coalesced_expose(), 0);
    assert_eq!(q.len(), 2);
    assert!(matches!(
        q.pop().unwrap().decode().unwrap(),
        Event::Expose(ev) if !ev.send_event
    ));
    assert!(matches!(
        q.pop().unwrap().decode().unwrap(),
        Event::Expose(ev) if ev.send_event
    ));

    q.push_raw(synthetic.clone()).unwrap();
    q.push_raw(real.clone()).unwrap();
    assert_eq!(q.coalesced_expose(), 0);
    assert_eq!(q.len(), 2);

    // Synthetic events may still coalesce with each other.
    let mut synthetic_later = synthetic.clone();
    synthetic_later[2..4].copy_from_slice(&3u16.to_le_bytes());
    q.push_raw(synthetic.clone()).unwrap();
    q.push_raw(synthetic_later).unwrap();
    assert_eq!(q.coalesced_expose(), 1);
}

#[test]
fn expose_coalescing_skips_unrepresentable_boundary_union() {
    let mut q = EventQueue::new(EventQueueConfig {
        max_events: 8,
        max_bytes: 4096,
        coalesce_motion: false,
        coalesce_expose: true,
    })
    .unwrap();
    q.push_raw(expose(1, 20, 0, 0, 65535, 10, 1)).unwrap();
    q.push_raw(expose(2, 20, 65535, 0, 65535, 10, 0)).unwrap();
    assert_eq!(q.coalesced_expose(), 0);
    assert_eq!(q.len(), 2);
}

#[test]
fn event_queue_rejects_limit_smaller_than_a_packet() {
    assert!(matches!(
        EventQueue::new(EventQueueConfig {
            max_events: 1,
            max_bytes: 31,
            ..EventQueueConfig::default()
        }),
        Err(EventQueueError::InvalidConfig)
    ));
}
