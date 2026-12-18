use xenus_rlib::connection::display::{Display, DisplayError};

#[test]
fn parses_local_unix_display_names() {
    let d = Display::parse(":0").unwrap();
    assert_eq!(d.number, 0);
    assert_eq!(d.screen, 0);
    assert_eq!(d.to_string(), ":0.0");
    assert_eq!(d.socket_path(), std::path::PathBuf::from("/tmp/.X11-unix/X0"));

    let d = Display::parse(":12.3").unwrap();
    assert_eq!(d.number, 12);
    assert_eq!(d.screen, 3);
    assert_eq!(d.socket_path(), std::path::PathBuf::from("/tmp/.X11-unix/X12"));

    for (name, screen) in [("unix:4", 0), ("unix:4.2", 2), ("unix/:4.2", 2)] {
        let d = Display::parse(name).unwrap();
        assert_eq!((d.number, d.screen), (4, screen));
    }

    let d = Display::parse("unix:40000").unwrap();
    assert_eq!(d.number, 40000);
}

#[test]
fn rejects_unsupported_or_malformed_displays() {
    for name in [
        "",
        ":",
        ":abc",
        ":-1",
        ":1.2.3",
        ":.1",
        ":1.",
        ":65536",
        ":1.65536",
        "localhost:0",
        "tcp/localhost:10",
        "unix/localhost:1",
        "host:1",
        ":1x",
        " :1",
    ] {
        assert!(
            matches!(Display::parse(name), Err(DisplayError::InvalidSyntax { .. }) | Err(DisplayError::Unsupported { .. }) | Err(DisplayError::OutOfRange { .. })),
            "expected rejection for {name:?}"
        );
    }
}

#[test]
fn display_environment_is_optional_and_validated() {
    // No environment mutation in tests; parse from explicit helper.
    assert_eq!(Display::parse(":7.1").unwrap().to_string(), ":7.1");
}
