//! Bounded `.Xauthority` parsing and `MIT-MAGIC-COOKIE-1` selection.

use std::fmt;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::connection::display::Display;

pub const MAX_AUTHORITY_FILE_BYTES: usize = 1024 * 1024;
const FAMILY_LOCAL: u16 = 256;
const FAMILY_WILD: u16 = 65535;
const AUTH_NAME: &[u8] = b"MIT-MAGIC-COOKIE-1";

#[derive(Debug)]
pub enum AuthError {
    Io(std::io::Error),
    FileTooLarge { size: u64, max: usize },
    Malformed { offset: usize },
    DuplicateName,
}

impl fmt::Display for AuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "Xauthority I/O error: {err}"),
            Self::FileTooLarge { size, max } => {
                write!(f, "Xauthority file is {size} bytes, maximum is {max}")
            }
            Self::Malformed { offset } => {
                write!(f, "malformed Xauthority record at byte offset {offset}")
            }
            Self::DuplicateName => f.write_str("duplicate Xauthority name"),
        }
    }
}

impl std::error::Error for AuthError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            _ => None,
        }
    }
}

impl From<std::io::Error> for AuthError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

/// An opaque authentication cookie whose debug output is always redacted.
#[derive(Clone, PartialEq, Eq)]
pub struct AuthCookie {
    bytes: [u8; 16],
}

impl AuthCookie {
    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    pub fn is_empty(&self) -> bool {
        false
    }

    pub(crate) fn as_bytes(&self) -> &[u8; 16] {
        &self.bytes
    }
}

impl fmt::Debug for AuthCookie {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AuthCookie(<redacted>)")
    }
}

struct AuthEntry {
    family: u16,
    address: Vec<u8>,
    number: Vec<u8>,
    name: Vec<u8>,
    data: Vec<u8>,
}

/// Parsed Xauthority entries with redacted debug output.
pub struct XAuthority {
    entries: Vec<AuthEntry>,
}

impl fmt::Debug for XAuthority {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("XAuthority")
            .field("entries", &self.entries.len())
            .finish()
    }
}

impl XAuthority {
    pub fn empty() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    pub fn from_file(path: &Path) -> Result<Self, AuthError> {
        let file = fs::File::open(path)?;
        let metadata = file.metadata()?;
        if metadata.len() > MAX_AUTHORITY_FILE_BYTES as u64 {
            return Err(AuthError::FileTooLarge {
                size: metadata.len(),
                max: MAX_AUTHORITY_FILE_BYTES,
            });
        }
        let mut bytes = Vec::new();
        file.take(MAX_AUTHORITY_FILE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() > MAX_AUTHORITY_FILE_BYTES {
            return Err(AuthError::FileTooLarge {
                size: bytes.len() as u64,
                max: MAX_AUTHORITY_FILE_BYTES,
            });
        }
        Self::parse(&bytes)
    }

    pub fn load_default() -> Result<Self, AuthError> {
        let path = if let Some(value) = std::env::var_os("XAUTHORITY") {
            if value.is_empty() {
                return Ok(Self::empty());
            }
            PathBuf::from(value)
        } else if let Some(home) = std::env::var_os("HOME") {
            if home.is_empty() {
                return Ok(Self::empty());
            }
            PathBuf::from(home).join(".Xauthority")
        } else {
            return Ok(Self::empty());
        };

        match Self::from_file(&path) {
            Ok(auth) => Ok(auth),
            Err(AuthError::Io(err)) if err.kind() == std::io::ErrorKind::NotFound => {
                Ok(Self::empty())
            }
            Err(err) => Err(err),
        }
    }

    fn parse(bytes: &[u8]) -> Result<Self, AuthError> {
        let mut entries = Vec::new();
        let mut pos = 0usize;
        while pos < bytes.len() {
            let record_start = pos;
            let family = read_u16_be(bytes, &mut pos, record_start)?;
            let address = read_field(bytes, &mut pos, record_start)?;
            let number = read_field(bytes, &mut pos, record_start)?;
            let name = read_field(bytes, &mut pos, record_start)?;
            let data = read_field(bytes, &mut pos, record_start)?;
            entries.push(AuthEntry {
                family,
                address,
                number,
                name,
                data,
            });
        }
        Ok(Self { entries })
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub(crate) fn cookie_for_display(&self, display: &Display) -> Option<AuthCookie> {
        let number = display.number.to_string().into_bytes();
        let hostnames = local_hostnames();
        self.select_cookie(&number, &hostnames)
    }

    pub(crate) fn select_cookie(
        &self,
        display_number: &[u8],
        hostnames: &[Vec<u8>],
    ) -> Option<AuthCookie> {
        let mut wildcard: Option<AuthCookie> = None;
        for entry in &self.entries {
            if entry.name != AUTH_NAME || entry.number != display_number || entry.data.len() != 16 {
                continue;
            }
            let cookie = AuthCookie {
                bytes: entry.data.as_slice().try_into().ok()?,
            };
            match entry.family {
                FAMILY_LOCAL => {
                    if hostnames.iter().any(|host| host.as_slice() == entry.address.as_slice()) {
                        return Some(cookie);
                    }
                }
                FAMILY_WILD => {
                    if wildcard.is_none() {
                        wildcard = Some(cookie);
                    }
                }
                _ => {}
            }
        }
        wildcard
    }
}

fn read_u16_be(bytes: &[u8], pos: &mut usize, record_start: usize) -> Result<u16, AuthError> {
    let end = pos
        .checked_add(2)
        .ok_or(AuthError::Malformed { offset: record_start })?;
    if end > bytes.len() {
        return Err(AuthError::Malformed {
            offset: record_start,
        });
    }
    let value = u16::from_be_bytes([bytes[*pos], bytes[*pos + 1]]);
    *pos = end;
    Ok(value)
}

fn read_field(bytes: &[u8], pos: &mut usize, record_start: usize) -> Result<Vec<u8>, AuthError> {
    let len = usize::from(read_u16_be(bytes, pos, record_start)?);
    let end = pos
        .checked_add(len)
        .ok_or(AuthError::Malformed { offset: record_start })?;
    if end > bytes.len() {
        return Err(AuthError::Malformed {
            offset: record_start,
        });
    }
    let value = bytes[*pos..end].to_vec();
    *pos = end;
    Ok(value)
}

fn local_hostnames() -> Vec<Vec<u8>> {
    let mut names = Vec::new();
    if let Some(value) = std::env::var_os("HOSTNAME") {
        if let Some(bytes) = value.to_str() {
            push_hostname(&mut names, bytes.as_bytes());
        }
    }
    for path in ["/proc/sys/kernel/hostname", "/etc/hostname"] {
        if let Ok(bytes) = fs::read(path) {
            push_hostname(&mut names, &bytes);
        }
    }
    if let Ok(bytes) = fs::read("/etc/hosts") {
        push_host_aliases(&mut names, &bytes);
    }
    names
}

fn push_host_aliases(names: &mut Vec<Vec<u8>>, bytes: &[u8]) {
    for line in bytes.split(|byte| *byte == b'\n') {
        let line = line.split(|byte| *byte == b'#').next().unwrap_or(&[]);
        let mut fields = line
            .split(|byte| byte.is_ascii_whitespace())
            .filter(|field| !field.is_empty());
        let Some(address) = fields.next() else {
            continue;
        };
        let is_loopback = address == b"::1" || address.starts_with(b"127.");
        if is_loopback {
            for hostname in fields {
                push_hostname(names, hostname);
            }
        }
    }
}

fn push_hostname(names: &mut Vec<Vec<u8>>, raw: &[u8]) {
    let trimmed = raw
        .iter()
        .copied()
        .take_while(|b| !b.is_ascii_whitespace() && *b != 0)
        .collect::<Vec<u8>>();
    if !trimmed.is_empty() && !names.contains(&trimmed) {
        names.push(trimmed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(family: u16, address: &[u8], number: &[u8], name: &[u8], data: Vec<u8>) -> AuthEntry {
        AuthEntry {
            family,
            address: address.to_vec(),
            number: number.to_vec(),
            name: name.to_vec(),
            data,
        }
    }

    fn cookie(byte: u8) -> Vec<u8> {
        vec![byte; 16]
    }

    #[test]
    fn selects_exact_local_cookie_over_earlier_wildcard() {
        let auth = XAuthority {
            entries: vec![
                entry(FAMILY_WILD, b"", b"0", AUTH_NAME, cookie(0x11)),
                entry(FAMILY_LOCAL, b"other", b"0", AUTH_NAME, cookie(0x22)),
                entry(FAMILY_LOCAL, b"host", b"0", AUTH_NAME, cookie(0x33)),
            ],
        };
        let selected = auth
            .select_cookie(b"0", &[b"host".to_vec()])
            .expect("cookie selected");
        assert_eq!(selected.as_bytes(), &[0x33; 16]);
    }

    #[test]
    fn selects_wildcard_when_no_exact_hostname_matches() {
        let auth = XAuthority {
            entries: vec![entry(FAMILY_WILD, b"", b"7", AUTH_NAME, cookie(0x44))],
        };
        let selected = auth
            .select_cookie(b"7", &[b"host".to_vec()])
            .expect("wildcard selected");
        assert_eq!(selected.as_bytes(), &[0x44; 16]);
    }

    #[test]
    fn rejects_wrong_display_name_length_or_family() {
        let auth = XAuthority {
            entries: vec![
                entry(FAMILY_LOCAL, b"host", b"1", AUTH_NAME, cookie(1)),
                entry(FAMILY_LOCAL, b"host", b"0", b"XDM-AUTHORIZATION-1", cookie(2)),
                entry(FAMILY_LOCAL, b"host", b"0", AUTH_NAME, vec![3; 15]),
                entry(0, b"host", b"0", AUTH_NAME, cookie(4)),
            ],
        };
        assert!(auth.select_cookie(b"0", &[b"host".to_vec()]).is_none());
        let debug = format!("{:?}", AuthCookie { bytes: [0xab; 16] });
        assert!(!debug.contains("ab"));
    }
}
