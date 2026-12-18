use xenus_rlib::error::*;

#[test]
fn packet_kind_names_are_stable() {
    assert_eq!(PacketKind::Request.as_str(), "request");
    assert_eq!(PacketKind::Reply.as_str(), "reply");
    assert_eq!(PacketKind::Event.as_str(), "event");
    assert_eq!(PacketKind::Error.as_str(), "error");
}

#[test]
fn server_error_codes_cover_the_core_protocol() {
    assert_eq!(ServerErrorCode::from_u8(1), ServerErrorCode::BadRequest);
    assert_eq!(ServerErrorCode::from_u8(2), ServerErrorCode::BadValue);
    assert_eq!(ServerErrorCode::from_u8(3), ServerErrorCode::BadWindow);
    assert_eq!(ServerErrorCode::from_u8(4), ServerErrorCode::BadPixmap);
    assert_eq!(ServerErrorCode::from_u8(5), ServerErrorCode::BadAtom);
    assert_eq!(ServerErrorCode::from_u8(6), ServerErrorCode::BadCursor);
    assert_eq!(ServerErrorCode::from_u8(7), ServerErrorCode::BadFont);
    assert_eq!(ServerErrorCode::from_u8(8), ServerErrorCode::BadMatch);
    assert_eq!(ServerErrorCode::from_u8(9), ServerErrorCode::BadDrawable);
    assert_eq!(ServerErrorCode::from_u8(10), ServerErrorCode::BadAccess);
    assert_eq!(ServerErrorCode::from_u8(11), ServerErrorCode::BadAlloc);
    assert_eq!(ServerErrorCode::from_u8(12), ServerErrorCode::BadColormap);
    assert_eq!(ServerErrorCode::from_u8(13), ServerErrorCode::BadGContext);
    assert_eq!(ServerErrorCode::from_u8(14), ServerErrorCode::BadIdChoice);
    assert_eq!(ServerErrorCode::from_u8(15), ServerErrorCode::BadName);
    assert_eq!(ServerErrorCode::from_u8(16), ServerErrorCode::BadLength);
    assert_eq!(ServerErrorCode::from_u8(17), ServerErrorCode::BadImplementation);
    assert_eq!(ServerErrorCode::from_u8(99), ServerErrorCode::Unknown(99));
}

#[test]
fn top_level_error_preserves_the_cause() {
    let err = Error::Encode(EncodeError::InvalidValue {
        field: "mode",
        value: 9,
    });
    assert!(err.to_string().contains("mode"));
    assert!(std::error::Error::source(&err).is_some());

    let decode = DecodeError::Truncated {
        packet: PacketKind::Reply,
        needed: 32,
        available: 4,
    };
    assert!(decode.to_string().contains("reply"));
}
