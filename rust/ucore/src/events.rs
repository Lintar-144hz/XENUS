//! Fixed-size event ring, subscriber dispatch and the App API bridge.

use core::ffi::{c_char, c_int, c_void};

use crate::log;
use crate::state::core;
use crate::types::*;
use crate::util::now_ms;

#[repr(C)]
struct ApiEvent {
    typ: i32,
    time_ms: u32,
    id: u64,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    state: u32,
    code: u32,
    text: [u8; 128],
    window: *mut c_void,
}

const API_EVENT_CUSTOM: i32 = 1000;

extern "C" {
    fn xenus_event_post(event: *const ApiEvent) -> c_int;
}

pub fn subscribe(typ: i32, cb: Option<EventCb>, user: *mut c_void) -> i32 {
    let cb = match cb {
        Some(cb) => cb,
        None => return ERR_ARG,
    };
    if typ < 0 {
        return ERR_ARG;
    }
    let c = core();
    for i in 0..EVENT_SUBS {
        if c.subs[i].used == 0 {
            c.subs[i].used = 1;
            c.subs[i].typ = typ;
            c.subs[i].cb = Some(cb);
            c.subs[i].user = user;
            return OK;
        }
    }
    ERR_FULL
}

pub fn unsubscribe(cb: Option<EventCb>, user: *mut c_void) -> i32 {
    let cb = match cb {
        Some(cb) => cb,
        None => return ERR_ARG,
    };
    let c = core();
    for i in 0..EVENT_SUBS {
        if c.subs[i].used != 0 {
            if let Some(existing) = c.subs[i].cb {
                if existing as usize == cb as usize && c.subs[i].user == user {
                    c.subs[i] = ZERO_SUB;
                    return OK;
                }
            }
        }
    }
    ERR_UNAVAILABLE
}

pub fn emit(typ: i32, source: &[u8], text: &[u8]) -> i32 {
    if typ <= 0 {
        return ERR_ARG;
    }

    let mut ev = ZERO_EVENT;
    {
        let c = core();
        c.ev_seq = c.ev_seq.wrapping_add(1);
        ev.seq = c.ev_seq;
        ev.time_ms = now_ms() as u32;
        ev.typ = typ;
        copy_cstr(&mut ev.source, source);
        copy_cstr(&mut ev.text, text);

        if c.ev_len == EVENT_RING as i32 {
            c.ev_head = (c.ev_head + 1) % EVENT_RING as i32;
            c.ev_len -= 1;
        }
        let slot = (c.ev_head + c.ev_len) % EVENT_RING as i32;
        c.events[slot as usize] = ev;
        c.ev_len += 1;
    }

    // Snapshot subscribers before dispatch: changes made inside a callback
    // apply to the next event, exactly like the C implementation.
    let mut cbs: [Option<EventCb>; EVENT_SUBS] = [None; EVENT_SUBS];
    let mut users: [*mut c_void; EVENT_SUBS] = [core::ptr::null_mut(); EVENT_SUBS];
    let mut count = 0usize;
    {
        let c = core();
        for i in 0..EVENT_SUBS {
            if c.subs[i].used != 0 && (c.subs[i].typ == 0 || c.subs[i].typ == typ) {
                cbs[count] = c.subs[i].cb;
                users[count] = c.subs[i].user;
                count += 1;
            }
        }
    }
    for i in 0..count {
        if let Some(cb) = cbs[i] {
            unsafe {
                cb(&ev, users[i]);
            }
        }
    }

    bridge(&ev);
    OK
}

fn bridge(ev: &Event) {
    let mut api = ApiEvent {
        typ: API_EVENT_CUSTOM + 100 + ev.typ,
        time_ms: ev.time_ms,
        id: ev.seq,
        x: 0,
        y: 0,
        width: 0,
        height: 0,
        state: 0,
        code: 0,
        text: [0; 128],
        window: core::ptr::null_mut(),
    };

    let cap = api.text.len();
    let src = &ev.source[..cstr_len(&ev.source)];
    let mut used = src.len().min(cap - 1);
    api.text[..used].copy_from_slice(&src[..used]);

    if ev.text[0] != 0 && used < cap - 1 {
        api.text[used] = b':';
        used += 1;
        if used < cap - 1 {
            api.text[used] = b' ';
            used += 1;
        }
        let tail = &ev.text[..cstr_len(&ev.text)];
        let n = tail.len().min(cap.saturating_sub(used + 1));
        api.text[used..used + n].copy_from_slice(&tail[..n]);
        used += n;
    }
    if used < cap {
        api.text[used] = 0;
    }
    unsafe {
        xenus_event_post(&api);
    }
}

pub fn poll(out: *mut Event) -> i32 {
    if out.is_null() {
        return 0;
    }
    let c = core();
    if c.ev_len == 0 {
        return 0;
    }
    unsafe {
        *out = c.events[c.ev_head as usize];
    }
    c.ev_head = (c.ev_head + 1) % EVENT_RING as i32;
    c.ev_len -= 1;
    1
}

pub fn pump() {
    // Subscribers are synchronous in emit(); nothing to drain here.
}

pub fn log_dnd(on: bool) {
    log::write(1, if on {
        b"notifications: Do Not Disturb on"
    } else {
        b"notifications: Do Not Disturb off"
    });
    emit(
        EV_NOTIFY,
        b"dnd",
        if on { b"Do Not Disturb on" } else { b"Do Not Disturb off" },
    );
}

// Keep the compiler aware that c_char is used only through the C ABI.
const _: Option<c_char> = None;
