//! Small, audited helpers for the remaining C modules.
//!
//! These functions move the most error-prone string/parse logic out of C while
//! keeping the existing C APIs and data structures unchanged.  Every helper is
//! bounded by an explicit length and never allocates.
//!
//! FFI contract:
//! * pointers are null-checked before use;
//! * `*_max` arguments bound how many bytes may be inspected, so a missing NUL
//!   terminator can never walk past the caller's buffer;
//! * return values use the C convention (1 = true/ok, 0 = false/error) except
//!   `xenus_safe_copy`, which returns the number of bytes copied.

use core::ffi::{c_char, c_int};

#[inline]
fn byte(p: *const c_char, i: usize) -> u8 {
    // Callers guarantee p is valid for at least i bytes for i < max.
    unsafe { *(p as *const u8).add(i) }
}

/// Bounded, always-NUL-terminated string copy.
///
/// Returns the number of bytes copied (excluding the terminator).  A NULL
/// source produces an empty destination; a zero-sized destination is left
/// untouched.
#[no_mangle]
pub unsafe extern "C" fn xenus_safe_copy(
    dst: *mut c_char,
    dst_len: usize,
    src: *const c_char,
) -> usize {
    if dst.is_null() || dst_len == 0 {
        return 0;
    }
    if src.is_null() {
        *dst = 0;
        return 0;
    }
    let max = dst_len - 1;
    let mut n = 0usize;
    while n < max && byte(src, n) != 0 {
        *dst.add(n) = *src.add(n);
        n += 1;
    }
    *dst.add(n) = 0;
    n
}

/// Strict base-10 integer parse (optional sign, no malloc).
///
/// Returns 1 and stores the value when the whole string (leading/trailing
/// spaces allowed) is a valid `int`; otherwise returns 0 and leaves `out`
/// untouched.  Matches the range checks previously done with `strtol`.
#[no_mangle]
pub unsafe extern "C" fn xenus_safe_parse_int(
    src: *const c_char,
    out: *mut c_int,
) -> c_int {
    if src.is_null() || out.is_null() {
        return 0;
    }
    let mut i = 0usize;
    while matches!(byte(src, i), b' ' | b'\t') {
        i += 1;
    }
    let mut neg = false;
    match byte(src, i) {
        b'+' => i += 1,
        b'-' => {
            neg = true;
            i += 1;
        }
        _ => {}
    }
    let start = i;
    let mut value: i64 = 0;
    while byte(src, i).is_ascii_digit() {
        value = value * 10 + (byte(src, i) - b'0') as i64;
        // Early overflow guard; i64 is wide enough for any int input.
        if value > i32::MAX as i64 + 1 {
            return 0;
        }
        i += 1;
    }
    if i == start {
        return 0;
    }
    while matches!(byte(src, i), b' ' | b'\t') {
        i += 1;
    }
    if byte(src, i) != 0 {
        return 0;
    }
    let value = if neg { -value } else { value };
    if value < i32::MIN as i64 || value > i32::MAX as i64 {
        return 0;
    }
    *out = value as c_int;
    1
}

/// Constant-time-ish string equality bounded by `max`.
///
/// Length differences are rejected before the byte loop (hash lengths are not
/// secret); the contents are always compared without early exit.
#[no_mangle]
pub unsafe extern "C" fn xenus_safe_ct_equal(
    a: *const c_char,
    b: *const c_char,
    max: usize,
) -> c_int {
    if a.is_null() || b.is_null() || max == 0 {
        return 0;
    }
    let la = bound_len(a, max);
    let lb = bound_len(b, max);
    if la != lb {
        return 0;
    }
    let mut diff = 0u8;
    for i in 0..la {
        diff |= byte(a, i) ^ byte(b, i);
    }
    (diff == 0) as c_int
}

/// Validate the yescrypt verifier format used by `.auth`.
#[no_mangle]
pub unsafe extern "C" fn xenus_safe_hash_valid(
    hash: *const c_char,
    max: usize,
) -> c_int {
    if hash.is_null() || max < 12 {
        return 0;
    }
    let len = if let Some(n) = nul_within(hash, max) {
        n
    } else {
        return 0;
    };
    if len < 12 {
        return 0;
    }
    if byte(hash, 0) != b'$' || byte(hash, 1) != b'y' || byte(hash, 2) != b'$' {
        return 0;
    }
    let mut dollars = 0usize;
    for i in 0..len {
        let c = byte(hash, i);
        match c {
            b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'$' | b'.' | b'/' => {}
            _ => return 0,
        }
        if c == b'$' && i >= 3 {
            dollars += 1;
        }
    }
    (dollars >= 1) as c_int
}

/// Validate a 64-character hexadecimal recovery key.
#[no_mangle]
pub unsafe extern "C" fn xenus_safe_recovery_key_valid(
    key: *const c_char,
    max: usize,
) -> c_int {
    if key.is_null() || max < 65 {
        return 0;
    }
    let len = match nul_within(key, max) {
        Some(n) => n,
        None => return 0,
    };
    if len != 64 {
        return 0;
    }
    for i in 0..64 {
        if !byte(key, i).is_ascii_hexdigit() {
            return 0;
        }
    }
    1
}

fn bound_len(p: *const c_char, max: usize) -> usize {
    let mut n = 0usize;
    while n < max && byte(p, n) != 0 {
        n += 1;
    }
    n
}

fn nul_within(p: *const c_char, max: usize) -> Option<usize> {
    let mut n = 0usize;
    while n < max {
        if byte(p, n) == 0 {
            return Some(n);
        }
        n += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::ffi::c_char;

    fn c(s: &[u8]) -> *const c_char {
        s.as_ptr() as *const c_char
    }

    #[test]
    fn copy_is_bounded_and_terminated() {
        let src = b"0123456789\0";
        let mut dst = [0x7fu8; 5];
        let n = unsafe { xenus_safe_copy(dst.as_mut_ptr() as *mut c_char, dst.len(), c(src)) };
        assert_eq!(n, 4);
        assert_eq!(&dst, b"0123\0");
    }

    #[test]
    fn parse_int_accepts_bounds_and_rejects_trailing() {
        let mut out = 0i32;
        assert_eq!(unsafe { xenus_safe_parse_int(c(b"  -42 \0"), &mut out) }, 1);
        assert_eq!(out, -42);
        assert_eq!(
            unsafe { xenus_safe_parse_int(c(b"2147483648\0"), &mut out) },
            0
        );
        assert_eq!(unsafe { xenus_safe_parse_int(c(b"12x\0"), &mut out) }, 0);
    }

    #[test]
    fn hash_and_recovery_validation() {
        assert_eq!(
            unsafe { xenus_safe_hash_valid(c(b"$y$j9T$abc$def\0"), 256) },
            1
        );
        assert_eq!(unsafe { xenus_safe_hash_valid(c(b"$6$abc$def\0"), 256) }, 0);
        let key = b"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\0";
        assert_eq!(unsafe { xenus_safe_recovery_key_valid(c(key), 65) }, 1);
    }

    #[test]
    fn equality_rejects_length_mismatch() {
        assert_eq!(unsafe { xenus_safe_ct_equal(c(b"abc\0"), c(b"abc\0"), 16) }, 1);
        assert_eq!(unsafe { xenus_safe_ct_equal(c(b"abc\0"), c(b"abd\0"), 16) }, 0);
        assert_eq!(unsafe { xenus_safe_ct_equal(c(b"abc\0"), c(b"ab\0"), 16) }, 0);
    }
}
