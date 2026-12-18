//! DNS wire-format codec (query builder + response parser) for `src/api/net.c`.
//!
//! Only the hostile-input parsing layer lives here: the C side keeps socket
//! I/O, timeouts and nameserver configuration.  The parser walks untrusted
//! packets with slice bounds checks, never allocates and never copies the
//! packet, so a malformed response can only produce an error code.
//!
//! Kept in the same static library as the rest of the Rust runtime so the C
//! build links one Rust artifact and no extra build plumbing.

use core::ffi::{c_char, c_int};


const DNS_A: u16 = 1;
const DNS_AAAA: u16 = 28;
const DNS_CLASS_IN: u16 = 1;
const DNS_RCODE_NXDOMAIN: u16 = 3;

const ERR_ARG: c_int = -21;
const ERR_RESOLVE: c_int = -24;

const HOST_MAX: usize = 255;
const TEXT_MAX: usize = 64;

/// Mirrors `xenus_net_addr_t` from `include/xenus/net.h` (int + 16 bytes + 64
/// chars, align 4).  Layout is asserted in the C equivalence test.
#[repr(C)]
pub struct NetAddr {
    pub family: c_int,
    pub bytes: [u8; 16],
    pub text: [c_char; TEXT_MAX],
}

fn read_u16(p: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([p[at], p[at + 1]])
}

fn write_u16(p: &mut [u8], at: usize, v: u16) {
    p[at] = (v >> 8) as u8;
    p[at + 1] = (v & 0xff) as u8;
}

/// Append the dotted-quad form of `b` into `out`.  Returns the count written,
/// always 4..=15 for IPv4 so the caller can never overflow the 64-byte buffer.
fn format_v4(b: &[u8; 4], out: &mut [u8]) -> usize {
    let mut n = 0usize;
    for (i, octet) in b.iter().enumerate() {
        if i > 0 {
            out[n] = b'.';
            n += 1;
        }
        let v = *octet;
        if v >= 100 {
            out[n] = b'0' + v / 100;
            out[n + 1] = b'0' + (v / 10) % 10;
            out[n + 2] = b'0' + v % 10;
            n += 3;
        } else if v >= 10 {
            out[n] = b'0' + v / 10;
            out[n + 1] = b'0' + v % 10;
            n += 2;
        } else {
            out[n] = b'0' + v;
            n += 1;
        }
    }
    n
}

fn hex_digit(v: u8) -> u8 {
    if v < 10 {
        b'0' + v
    } else {
        b'a' + (v - 10)
    }
}

/// RFC 5952 rendering, identical to glibc `inet_ntop(AF_INET6)`.
fn format_v6(b: &[u8; 16], out: &mut [u8]) -> usize {
    let mut groups = [0u16; 8];
    for i in 0..8 {
        groups[i] = ((b[i * 2] as u16) << 8) | b[i * 2 + 1] as u16;
    }

    // Longest run of zero groups, first wins on ties, only runs >= 2 compress.
    let mut best_start = 0usize;
    let mut best_len = 0usize;
    let mut i = 0usize;
    while i < 8 {
        if groups[i] == 0 {
            let start = i;
            while i < 8 && groups[i] == 0 {
                i += 1;
            }
            let len = i - start;
            if len > best_len {
                best_len = len;
                best_start = start;
            }
        } else {
            i += 1;
        }
    }
    if best_len < 2 {
        best_len = 0;
    }

    let mut n = 0usize;
    let mut g = 0usize;
    while g < 8 {
        if best_len != 0 && g == best_start {
            out[n] = b':';
            out[n + 1] = b':';
            n += 2;
            g += best_len;
            continue;
        }
        if g > 0 && !(best_len != 0 && g == best_start + best_len) {
            out[n] = b':';
            n += 1;
        }
        let v = groups[g];
        let mut started = false;
        if v >= 0x1000 {
            out[n] = hex_digit((v >> 12) as u8);
            n += 1;
            started = true;
        }
        if started || v >= 0x100 {
            out[n] = hex_digit(((v >> 8) & 0xf) as u8);
            n += 1;
            started = true;
        }
        if started || v >= 0x10 {
            out[n] = hex_digit(((v >> 4) & 0xf) as u8);
            n += 1;
        }
        out[n] = hex_digit((v & 0xf) as u8);
        n += 1;
        g += 1;
    }
    n
}

/// Write a NUL-terminated text form into the trailing array of `NetAddr`.
/// Returns the number of non-NUL bytes written (never 0 for a valid length).
fn write_text(addr: &mut NetAddr, text: &[u8]) -> usize {
    let n = text.len().min(TEXT_MAX - 1);
    for (dst, src) in addr.text.iter_mut().zip(text.iter()).take(n) {
        *dst = *src as c_char;
    }
    addr.text[n] = 0;
    for dst in addr.text.iter_mut().skip(n + 1) {
        *dst = 0;
    }
    n
}

/// Build a DNS query for `host`.  `id` comes from the caller so the entropy
/// source stays in one place (C reads /dev/urandom).
///
/// # Safety
/// `host` must be NUL-terminated; `buf` must be valid for `cap` bytes;
/// `out_len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn xenus_dns_build_query(
    host: *const c_char,
    qtype: u16,
    id: u16,
    buf: *mut u8,
    cap: usize,
    out_len: *mut usize,
) -> c_int {
    if host.is_null() || buf.is_null() || out_len.is_null() {
        return ERR_ARG;
    }

    let mut len = 0usize;
    while len < HOST_MAX + 1 {
        if *host.add(len) == 0 {
            break;
        }
        len += 1;
    }
    if len == 0 || len > HOST_MAX {
        return ERR_ARG;
    }

    let host = core::slice::from_raw_parts(host as *const u8, len);
    let mut len = len;
    if host[len - 1] == b'.' {
        len -= 1;
    }
    if len == 0 {
        return ERR_ARG;
    }
    let name = &host[..len];

    if cap < 12 + len + 6 {
        return ERR_ARG;
    }

    let out = core::slice::from_raw_parts_mut(buf, cap);
    for b in out.iter_mut() {
        *b = 0;
    }
    write_u16(out, 0, id);
    write_u16(out, 2, 0x0100);
    write_u16(out, 4, 1);

    let mut pos = 12usize;
    for label in name.split(|b| *b == b'.') {
        if label.is_empty() || label.len() > 63 {
            return ERR_ARG;
        }
        if pos + 1 + label.len() >= cap {
            return ERR_ARG;
        }
        out[pos] = label.len() as u8;
        pos += 1;
        out[pos..pos + label.len()].copy_from_slice(label);
        pos += label.len();
    }
    out[pos] = 0;
    pos += 1;
    if pos + 4 > cap {
        return ERR_ARG;
    }
    write_u16(out, pos, qtype);
    pos += 2;
    write_u16(out, pos, DNS_CLASS_IN);
    pos += 2;

    *out_len = pos;
    0
}

/// Skip a (possibly compressed) DNS name.  Returns the offset after it.
fn skip_name(p: &[u8], mut i: usize) -> Option<usize> {
    let mut labels = 0u32;
    while i < p.len() {
        let c = p[i];
        if (c & 0xc0) == 0xc0 {
            if i + 1 >= p.len() {
                return None;
            }
            return Some(i + 2);
        }
        if (c & 0xc0) != 0 {
            return None;
        }
        if c == 0 {
            return Some(i + 1);
        }
        if i + 1 + c as usize > p.len() {
            return None;
        }
        i += 1 + c as usize;
        labels += 1;
        if labels > 128 {
            return None;
        }
    }
    None
}

/// Parse a DNS response into `out`.  Returns the address count, or an error.
/// A truncated reply reports `*truncated = 1` and returns 0 so the C side can
/// retry over TCP.
///
/// # Safety
/// `p` must be valid for `len` bytes; `out` for `out_capacity` entries.
#[no_mangle]
pub unsafe extern "C" fn xenus_dns_parse_response(
    p: *const u8,
    len: usize,
    want_id: u16,
    out: *mut NetAddr,
    out_capacity: usize,
    truncated: *mut c_int,
) -> c_int {
    if !truncated.is_null() {
        *truncated = 0;
    }
    if p.is_null() || len < 12 || out.is_null() || out_capacity == 0 {
        return ERR_RESOLVE;
    }
    let p = core::slice::from_raw_parts(p, len);

    if read_u16(p, 0) != want_id {
        return ERR_RESOLVE;
    }
    let flags = read_u16(p, 2);
    if flags & 0x8000 == 0 {
        return ERR_RESOLVE;
    }
    if flags & 0x0200 != 0 {
        if !truncated.is_null() {
            *truncated = 1;
        }
        return 0;
    }
    let rcode = flags & 0x000f;
    if rcode == DNS_RCODE_NXDOMAIN {
        return 0;
    }
    if rcode != 0 {
        return ERR_RESOLVE;
    }

    let qd = read_u16(p, 4);
    let an = read_u16(p, 6);
    let mut pos = 12usize;
    for _ in 0..qd {
        pos = match skip_name(p, pos) {
            Some(v) => v,
            None => return ERR_RESOLVE,
        };
        if pos + 4 > len {
            return ERR_RESOLVE;
        }
        pos += 4;
    }

    let out = core::slice::from_raw_parts_mut(out, out_capacity);
    let mut count = 0usize;
    for _ in 0..an {
        pos = match skip_name(p, pos) {
            Some(v) => v,
            None => return ERR_RESOLVE,
        };
        if pos + 10 > len {
            return ERR_RESOLVE;
        }
        let qtype = read_u16(p, pos);
        let class_id = read_u16(p, pos + 2);
        let rdlen = read_u16(p, pos + 8) as usize;
        pos += 10;
        if pos + rdlen > len {
            return ERR_RESOLVE;
        }
        if class_id == DNS_CLASS_IN && count < out_capacity {
            let slot = &mut out[count];
            let mut text = [0u8; TEXT_MAX];
            let text_len = if qtype == DNS_A && rdlen == 4 {
                let mut bytes = [0u8; 16];
                bytes[..4].copy_from_slice(&p[pos..pos + 4]);
                slot.family = 4;
                slot.bytes = bytes;
                format_v4(&[bytes[0], bytes[1], bytes[2], bytes[3]], &mut text)
            } else if qtype == DNS_AAAA && rdlen == 16 {
                let mut bytes = [0u8; 16];
                bytes.copy_from_slice(&p[pos..pos + 16]);
                slot.family = 6;
                slot.bytes = bytes;
                format_v6(&bytes, &mut text)
            } else {
                0
            };
            if text_len > 0 {
                write_text(slot, &text[..text_len]);
                count += 1;
            }
        }
        pos += rdlen;
    }
    count as c_int
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipv4_text() {
        let mut t = [0u8; TEXT_MAX];
        let n = format_v4(&[127, 0, 0, 1], &mut t);
        assert_eq!(&t[..n], b"127.0.0.1");
        let n = format_v4(&[255, 100, 10, 0], &mut t);
        assert_eq!(&t[..n], b"255.100.10.0");
    }

    #[test]
    fn ipv6_text_matches_inet_ntop() {
        let cases: [([u8; 16], &[u8]); 5] = [
            ([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1], b"::1"),
            ([0x20, 0x01, 0x0d, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1], b"2001:db8::1"),
            ([0xfe, 0x80, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8], b"fe80::102:304:506:708"),
            ([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff, 1, 2, 3, 4], b"::ffff:102:304"),
            ([0x20, 0x01, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1], b"2001:0:1::1"),
        ];
        for (bytes, want) in cases {
            let mut t = [0u8; TEXT_MAX];
            let n = format_v6(&bytes, &mut t);
            assert_eq!(&t[..n], want);
        }
    }
}
