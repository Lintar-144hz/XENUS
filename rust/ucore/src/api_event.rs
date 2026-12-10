//! App API event bus, migrated from `src/api/event.c`.
//!
//! Contract preserved exactly:
//! * fixed 64-slot queue, oldest event dropped when full;
//! * 32-subscriber table, wildcard (`type == 0`) subscriptions;
//! * synchronous dispatch in subscriber-table order;
//! * posting copies the whole value object, so a queued event never points at
//!   caller memory (the `window` field is an opaque value, not dereferenced).
//!
//! Safety boundary: the exported functions are the only `unsafe` entry points.
//! They validate every pointer and capacity before touching memory; all queue
//! and subscriber bookkeeping below is ordinary safe Rust.

use core::cell::UnsafeCell;
use core::ffi::{c_int, c_void};

use crate::util::now_ms;

const QUEUE_LEN: usize = 64;
const MAX_SUBS: usize = 32;
const TEXT_LEN: usize = 128;

const OK: i32 = 0;
const ERR_ARG: i32 = -2;
const ERR_NOT_FOUND: i32 = -5;
const ERR_FULL: i32 = -8;

/// Mirrors `xenus_event_t` from `<xenus/event.h>`.
#[repr(C)]
#[derive(Copy, Clone)]
pub struct ApiEvent {
    pub typ: i32,
    pub time_ms: u32,
    pub id: u64,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub state: u32,
    pub code: u32,
    pub text: [u8; TEXT_LEN],
    pub window: *mut c_void,
}

const ZERO_EVENT: ApiEvent = ApiEvent {
    typ: 0,
    time_ms: 0,
    id: 0,
    x: 0,
    y: 0,
    width: 0,
    height: 0,
    state: 0,
    code: 0,
    text: [0; TEXT_LEN],
    window: core::ptr::null_mut(),
};

pub type ApiEventFn = unsafe extern "C" fn(event: *const ApiEvent, user: *mut c_void);

#[derive(Copy, Clone)]
struct ApiSub {
    used: i32,
    typ: i32,
    cb: Option<ApiEventFn>,
    user: *mut c_void,
}

const ZERO_SUB: ApiSub = ApiSub {
    used: 0,
    typ: 0,
    cb: None,
    user: core::ptr::null_mut(),
};

struct ApiBus {
    queue: [ApiEvent; QUEUE_LEN],
    head: usize,
    len: usize,
    subs: [ApiSub; MAX_SUBS],
}

impl ApiBus {
    const fn new() -> Self {
        Self {
            queue: [ZERO_EVENT; QUEUE_LEN],
            head: 0,
            len: 0,
            subs: [ZERO_SUB; MAX_SUBS],
        }
    }
}

struct Global<T>(UnsafeCell<T>);

// XENUS is single-threaded by architecture (one process, one poll loop).
unsafe impl<T> Sync for Global<T> {}

static BUS: Global<ApiBus> = Global(UnsafeCell::new(ApiBus::new()));

#[inline]
fn bus() -> &'static mut ApiBus {
    unsafe { &mut *BUS.0.get() }
}

#[no_mangle]
pub extern "C" fn xenus_event_now_ms() -> u32 {
    now_ms() as u32
}

#[no_mangle]
pub unsafe extern "C" fn xenus_event_subscribe(
    typ: c_int,
    cb: Option<ApiEventFn>,
    user: *mut c_void,
) -> c_int {
    if typ < 0 || cb.is_none() {
        return ERR_ARG;
    }
    let b = bus();
    for i in 0..MAX_SUBS {
        if b.subs[i].used == 0 {
            b.subs[i].used = 1;
            b.subs[i].typ = typ;
            b.subs[i].cb = cb;
            b.subs[i].user = user;
            return OK;
        }
    }
    ERR_FULL
}

#[no_mangle]
pub unsafe extern "C" fn xenus_event_unsubscribe(
    cb: Option<ApiEventFn>,
    user: *mut c_void,
) -> c_int {
    let want = match cb {
        Some(f) => f,
        None => return ERR_ARG,
    };
    let b = bus();
    for i in 0..MAX_SUBS {
        if b.subs[i].used != 0 {
            if let Some(existing) = b.subs[i].cb {
                if existing as usize == want as usize && b.subs[i].user == user {
                    b.subs[i] = ZERO_SUB;
                    return OK;
                }
            }
        }
    }
    ERR_NOT_FOUND
}

#[no_mangle]
pub unsafe extern "C" fn xenus_event_post(event: *const ApiEvent) -> c_int {
    if event.is_null() {
        return ERR_ARG;
    }
    let mut ev = *event;
    if ev.typ == 0 {
        return ERR_ARG;
    }
    if ev.time_ms == 0 {
        ev.time_ms = now_ms() as u32;
    }

    let b = bus();
    if b.len == QUEUE_LEN {
        // Full: drop the oldest event and keep going.
        b.head = (b.head + 1) % QUEUE_LEN;
        b.len -= 1;
    }
    let slot = (b.head + b.len) % QUEUE_LEN;
    b.queue[slot] = ev;
    b.len += 1;
    OK
}

#[no_mangle]
pub extern "C" fn xenus_event_pending() -> c_int {
    bus().len as c_int
}

#[no_mangle]
pub extern "C" fn xenus_event_clear() {
    let b = bus();
    b.head = 0;
    b.len = 0;
    b.queue = [ZERO_EVENT; QUEUE_LEN];
}

#[no_mangle]
pub extern "C" fn xenus_event_dispatch() -> c_int {
    let b = bus();
    let mut delivered = 0i32;

    while b.len > 0 {
        let ev = b.queue[b.head];
        b.head = (b.head + 1) % QUEUE_LEN;
        b.len -= 1;

        // Same live-table iteration as the C implementation: subscribe or
        // unsubscribe calls made inside a callback affect later deliveries.
        for i in 0..MAX_SUBS {
            let sub = b.subs[i];
            if sub.used == 0 {
                continue;
            }
            if sub.typ != 0 && sub.typ != ev.typ {
                continue;
            }
            if let Some(cb) = sub.cb {
                unsafe {
                    cb(&ev, sub.user);
                }
                delivered += 1;
            }
        }
    }
    delivered
}

// Keep the C string type referenced for the ABI documentation in this module.

#[cfg(test)]
mod tests {
    use super::*;

    fn post(typ: i32) {
        let ev = ApiEvent { typ, ..ZERO_EVENT };
        unsafe {
            assert_eq!(xenus_event_post(&ev), OK);
        }
    }

    #[test]
    fn queue_drops_oldest_and_rejects_any() {
        xenus_event_clear();
        for i in 0..(QUEUE_LEN + 3) {
            post(1000 + i as i32);
        }
        assert_eq!(xenus_event_pending() as usize, QUEUE_LEN);
        assert_eq!(bus().queue[bus().head].typ, 1003);
        xenus_event_clear();
        assert_eq!(xenus_event_pending(), 0);
    }

    #[test]
    fn posting_any_and_null_is_rejected() {
        unsafe {
            assert_eq!(xenus_event_post(core::ptr::null()), ERR_ARG);
        }
        let ev = ApiEvent { typ: 0, ..ZERO_EVENT };
        unsafe {
            assert_eq!(xenus_event_post(&ev), ERR_ARG);
        }
    }
}
