//! Fixed-size log ring.

use crate::state::core;
use crate::types::*;
use crate::util::now_ms;

/// Store one already-formatted record.  Called by the variadic C shim.
#[no_mangle]
pub unsafe extern "C" fn xenus_core_log_write(level: i32, text: *const core::ffi::c_char) {
    let mut lvl = level;
    if lvl < 0 {
        lvl = 0;
    }
    if lvl > 3 {
        lvl = 3;
    }
    let src = crate::util::cstr(text).unwrap_or(b"");
    write(lvl, src);
}

pub fn write(level: i32, text: &[u8]) {
    let c = core();
    let slot = if c.log_len == LOG_RING as i32 {
        let s = c.log_head;
        c.log_head = (c.log_head + 1) % LOG_RING as i32;
        s
    } else {
        let s = (c.log_head + c.log_len) % LOG_RING as i32;
        c.log_len += 1;
        s
    };
    let mut e = ZERO_LOG;
    c.log_seq = c.log_seq.wrapping_add(1);
    e.seq = c.log_seq;
    e.time_ms = now_ms() as u32;
    e.level = level;
    copy_cstr(&mut e.source, b"ucore");
    copy_cstr(&mut e.text, text);
    c.logs[slot as usize] = e;
}

pub fn entries(out: &mut [LogEntry], max: i32) -> i32 {
    if max <= 0 {
        return 0;
    }
    let c = core();
    let mut i = 0i32;
    while i < c.log_len && i < max {
        let idx = (c.log_head + c.log_len - 1 - i) % LOG_RING as i32;
        out[i as usize] = c.logs[idx as usize];
        i += 1;
    }
    i
}

pub fn clear() {
    let c = core();
    c.logs = [ZERO_LOG; LOG_RING];
    c.log_head = 0;
    c.log_len = 0;
}
