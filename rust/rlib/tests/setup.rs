use xenus_rlib::connection::setup::{
    parse_setup_response, BitmapBitOrder, ImageByteOrder, SetupError,
};

fn le16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn le32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn success_packet() -> Vec<u8> {
    let mut data = Vec::new();
    // xConnSetup (32 bytes)
    le32(&mut data, 0x1234_5678); // release
    le32(&mut data, 0x0040_0000); // resource id base
    le32(&mut data, 0x003f_ffff); // resource id mask
    le32(&mut data, 1024); // motion buffer
    le16(&mut data, 5); // vendor length
    le16(&mut data, 4096); // max request length
    data.push(1); // roots
    data.push(1); // formats
    data.push(0); // image byte order LSB
    data.push(0); // bitmap bit order LSB
    data.push(32); // scanline unit
    data.push(32); // scanline pad
    data.push(8); // min keycode
    data.push(255); // max keycode
    le32(&mut data, 0); // pad
    assert_eq!(data.len(), 32);

    // vendor padded to 4
    data.extend_from_slice(b"MockX");
    data.extend_from_slice(&[0, 0, 0]);

    // pixmap format (8 bytes)
    data.extend_from_slice(&[24, 32, 32, 0]);
    le32(&mut data, 0);

    // screen (40 bytes)
    le32(&mut data, 0x100); // root
    le32(&mut data, 0x20); // colormap
    le32(&mut data, 0x00ff_ffff); // white
    le32(&mut data, 0); // black
    le32(&mut data, 0x1f); // input mask
    le16(&mut data, 1024);
    le16(&mut data, 768);
    le16(&mut data, 271);
    le16(&mut data, 203);
    le16(&mut data, 1);
    le16(&mut data, 1);
    le32(&mut data, 0x21); // root visual
    data.push(0); // backing stores
    data.push(0); // save unders
    data.push(24); // root depth
    data.push(1); // allowed depths
    // depth (8 bytes)
    data.push(24);
    data.push(0);
    le16(&mut data, 1); // visuals
    le32(&mut data, 0);
    // visual (24 bytes)
    le32(&mut data, 0x21);
    data.push(4); // TrueColor
    data.push(8);
    le16(&mut data, 256);
    le32(&mut data, 0x00ff_0000);
    le32(&mut data, 0x0000_ff00);
    le32(&mut data, 0x0000_00ff);
    le32(&mut data, 0);

    let mut packet = Vec::new();
    packet.push(1);
    packet.push(0);
    le16(&mut packet, 11);
    le16(&mut packet, 0);
    le16(&mut packet, (data.len() / 4) as u16);
    packet.extend_from_slice(&data);
    packet
}

#[test]
fn parses_complete_success_setup_and_screen_tree() {
    let packet = success_packet();
    let setup = parse_setup_response(&packet).unwrap();
    assert_eq!(setup.protocol_major_version, 11);
    assert_eq!(setup.protocol_minor_version, 0);
    assert_eq!(setup.release_number, 0x1234_5678);
    assert_eq!(setup.resource_id_base, 0x0040_0000);
    assert_eq!(setup.resource_id_mask, 0x003f_ffff);
    assert_eq!(setup.motion_buffer_size, 1024);
    assert_eq!(setup.vendor, "MockX");
    assert_eq!(setup.maximum_request_length, 4096);
    assert_eq!(setup.image_byte_order, ImageByteOrder::LsbFirst);
    assert_eq!(setup.bitmap_bit_order, BitmapBitOrder::LeastSignificant);
    assert_eq!(setup.scanline_unit, 32);
    assert_eq!(setup.scanline_pad, 32);
    assert_eq!((setup.min_keycode, setup.max_keycode), (8, 255));
    assert_eq!(
        setup.formats,
        vec![xenus_rlib::connection::setup::PixmapFormat {
            depth: 24,
            bits_per_pixel: 32,
            scanline_pad: 32
        }]
    );
    assert_eq!(setup.screens.len(), 1);
    let screen = &setup.screens[0];
    assert_eq!(screen.root, 0x100);
    assert_eq!(screen.width_pixels, 1024);
    assert_eq!(screen.height_pixels, 768);
    assert_eq!(screen.root_visual, 0x21);
    assert_eq!(screen.root_depth, 24);
    assert_eq!(screen.allowed_depths[0].depth, 24);
    assert_eq!(screen.allowed_depths[0].visuals[0].visual_id, 0x21);
    assert_eq!(screen.allowed_depths[0].visuals[0].red_mask, 0x00ff_0000);
}

#[test]
fn rejects_swapped_byte_order_setup() {
    let mut packet = success_packet();
    // Simulate an MSBFirst server's protocol major 11 (bytes 00 0b).
    packet[2] = 0x00;
    packet[3] = 0x0b;
    assert!(matches!(
        parse_setup_response(&packet),
        Err(SetupError::ByteOrderMismatch)
    ));
}

#[test]
fn reports_setup_rejection_authentication_and_bad_lengths() {
    let mut failed = vec![0, 2];
    le16(&mut failed, 11);
    le16(&mut failed, 0);
    le16(&mut failed, 1);
    failed.extend_from_slice(b"no\0\0");
    match parse_setup_response(&failed) {
        Err(SetupError::Rejected { reason }) => assert_eq!(reason, "no"),
        other => panic!("unexpected {other:?}"),
    }

    let mut auth = failed.clone();
    auth[0] = 2;
    assert!(matches!(
        parse_setup_response(&auth),
        Err(SetupError::AuthenticationRequired { .. })
    ));

    let mut short = success_packet();
    short.truncate(short.len() - 1);
    assert!(matches!(
        parse_setup_response(&short),
        Err(SetupError::InvalidPacket { .. })
    ));

    let mut extra = success_packet();
    extra.extend_from_slice(&[0, 0, 0, 0]);
    assert!(matches!(
        parse_setup_response(&extra),
        Err(SetupError::InvalidPacket { .. })
    ));

    let mut bad_vendor = success_packet();
    // Vendor length is at offset 8 + 16 = 24.
    bad_vendor[24..26].copy_from_slice(&100u16.to_le_bytes());
    assert!(matches!(
        parse_setup_response(&bad_vendor),
        Err(SetupError::InvalidPacket { .. })
    ));

    let mut zero_max = success_packet();
    zero_max[26..28].copy_from_slice(&0u16.to_le_bytes());
    assert!(matches!(
        parse_setup_response(&zero_max),
        Err(SetupError::InvalidPacket { .. })
    ));
}
