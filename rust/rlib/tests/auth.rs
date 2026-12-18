use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use xenus_rlib::connection::auth::{AuthError, XAuthority};

static NEXT: AtomicU64 = AtomicU64::new(1);

fn temp_path(label: &str) -> PathBuf {
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "xenus-rlib-auth-{}-{}-{label}",
        std::process::id(),
        n
    ))
}

fn be16(v: u16) -> [u8; 2] {
    v.to_be_bytes()
}

fn push_record(
    out: &mut Vec<u8>,
    family: u16,
    address: &[u8],
    number: &[u8],
    name: &[u8],
    data: &[u8],
) {
    out.extend_from_slice(&be16(family));
    for field in [address, number, name, data] {
        out.extend_from_slice(&be16(field.len() as u16));
        out.extend_from_slice(field);
    }
}

#[test]
fn parses_xauthority_and_redacts_cookie_in_debug() {
    let path = temp_path("valid");
    let mut bytes = Vec::new();
    push_record(
        &mut bytes,
        256,
        b"localhost",
        b"0",
        b"MIT-MAGIC-COOKIE-1",
        &[0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff],
    );
    fs::write(&path, &bytes).unwrap();
    let auth = XAuthority::from_file(&path).unwrap();
    assert!(!auth.is_empty());
    let debug = format!("{auth:?}");
    assert!(!debug.contains("0011223344"));
    assert!(!debug.contains("112233"));
    fs::remove_file(&path).unwrap();
}

#[test]
fn rejects_truncated_xauthority_records() {
    let path = temp_path("truncated");
    // family present, address length claims 10 bytes but none follow
    fs::write(&path, [0x01, 0x00, 0x00, 0x0a]).unwrap();
    assert!(matches!(
        XAuthority::from_file(&path),
        Err(AuthError::Malformed { .. })
    ));
    fs::remove_file(&path).unwrap();

    // trailing single byte is also malformed
    fs::write(&path, [0x00]).unwrap();
    assert!(matches!(
        XAuthority::from_file(&path),
        Err(AuthError::Malformed { .. })
    ));
    fs::remove_file(&path).unwrap();
}

#[test]
fn rejects_oversized_or_missing_xauthority_files() {
    let missing = temp_path("missing");
    assert!(matches!(
        XAuthority::from_file(&missing),
        Err(AuthError::Io(_))
    ));

    let path = temp_path("large");
    let file = fs::File::create(&path).unwrap();
    file.set_len(1024 * 1024 + 1).unwrap();
    assert!(matches!(
        XAuthority::from_file(&path),
        Err(AuthError::FileTooLarge { .. })
    ));
    fs::remove_file(&path).unwrap();
}
