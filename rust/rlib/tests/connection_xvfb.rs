use xenus_rlib::connection::setup::ImageByteOrder;
use xenus_rlib::connection::{Connection, ConnectionError};
use xenus_rlib::protocol::reply::decode_get_input_focus_reply;

#[test]
fn connects_to_xvfb_and_round_trips_a_core_request() {
    let mut conn = match Connection::connect_default() {
        Ok(conn) => conn,
        Err(ConnectionError::Display(_)) => return,
        Err(err) => panic!("connect to Xvfb failed: {err}"),
    };

    let setup = conn.setup();
    assert_eq!(setup.protocol_major_version, 11);
    assert!(!setup.screens.is_empty());
    assert_eq!(setup.image_byte_order, ImageByteOrder::LsbFirst);

    assert!(conn.big_requests_enabled());
    assert!(conn.max_request_length() > u32::from(u16::MAX));

    // GetInputFocus is a one-word core request: opcode 43, length 1.
    let sequence = conn.send_request(&[43, 0, 1, 0]).expect("send GetInputFocus");
    let reply = conn.wait_for_reply(sequence).expect("receive GetInputFocus reply");
    let decoded = decode_get_input_focus_reply(&reply).expect("decode GetInputFocus reply");
    assert_eq!(decoded.sequence, sequence);
}
