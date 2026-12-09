//! Module registry and lifecycle callbacks.

use crate::events;
use crate::log;
use crate::state::core;
use crate::types::*;
use crate::util::{now_ms, Buf};

fn name_bytes(slot: &ModuleSlot) -> &[u8] {
    &slot.public.name[..cstr_len(&slot.public.name)]
}

fn valid_name(name: &[u8]) -> bool {
    !name.is_empty() && name.len() < NAME
}

pub fn find(name: &[u8]) -> Option<usize> {
    if name.is_empty() {
        return None;
    }
    let c = core();
    for i in 0..MAX_MODULES {
        if c.modules[i].used != 0 && name_bytes(&c.modules[i]) == name {
            return Some(i);
        }
    }
    None
}

pub(crate) fn add(name: &[u8], version: &[u8], description: &[u8],
       init: Option<InitFn>, shutdown: Option<ShutdownFn>) -> i32 {
    if !valid_name(name) {
        return ERR_ARG;
    }
    if find(name).is_some() {
        return ERR_STATE;
    }

    let slot = {
        let c = core();
        let mut found = None;
        for i in 0..MAX_MODULES {
            if c.modules[i].used == 0 {
                found = Some(i);
                break;
            }
        }
        match found {
            Some(i) => i,
            None => return ERR_FULL,
        }
    };

    let mut name_copy = [0u8; NAME];
    copy_cstr(&mut name_copy, name);
    let mut version_copy = [0u8; 16];
    copy_cstr(&mut version_copy, if version.is_empty() { b"1.0" } else { version });
    let mut desc_copy = [0u8; 96];
    copy_cstr(&mut desc_copy, description);

    {
        let c = core();
        let mut slot_value = ZERO_MODULE_SLOT;
        slot_value.used = 1;
        slot_value.init = init;
        slot_value.shutdown = shutdown;
        copy_cstr(&mut slot_value.public.name, name);
        copy_cstr(&mut slot_value.public.version, &version_copy[..cstr_len(&version_copy)]);
        copy_cstr(&mut slot_value.public.description, &desc_copy[..cstr_len(&desc_copy)]);
        c.modules[slot] = slot_value;
        c.n_modules += 1;
    }

    if let Some(init) = init {
        {
            let c = core();
            c.modules[slot].public.calls = c.modules[slot].public.calls.wrapping_add(1);
        }
        let rc = unsafe { init() };
        if rc != 0 {
            let mut msg = Buf::<256>::new();
            msg.push_str("module ");
            msg.push_bytes(&name_copy[..cstr_len(&name_copy)]);
            msg.push_str(" init failed (");
            push_i32(&mut msg, rc);
            msg.push(b')');
            log::write(3, msg.as_slice());
            return ERR;
        }
    }

    let c = core();
    c.modules[slot].public.active = 1;
    c.modules[slot].public.started_ms = now_ms();
    OK
}

fn push_i32(buf: &mut Buf<256>, value: i32) {
    let mut tmp = [0u8; 16];
    let mut v = value;
    let neg = v < 0;
    if neg {
        v = -v;
    }
    let mut i = tmp.len();
    if v == 0 {
        i -= 1;
        tmp[i] = b'0';
    } else {
        while v > 0 {
            i -= 1;
            tmp[i] = b'0' + (v % 10) as u8;
            v /= 10;
        }
    }
    if neg {
        i -= 1;
        tmp[i] = b'-';
    }
    buf.push_bytes(&tmp[i..]);
}

pub fn register(name: Option<&[u8]>, version: Option<&[u8]>,
                description: Option<&[u8]>, init: Option<InitFn>,
                shutdown: Option<ShutdownFn>) -> i32 {
    {
        let c = core();
        if c.state != CORE_RUNNING && c.state != CORE_STARTING {
            return ERR_STATE;
        }
    }
    let name = match name {
        Some(n) if !n.is_empty() => n,
        _ => return ERR_ARG,
    };
    if find(name).is_some() {
        return ERR_STATE;
    }
    let rc = add(
        name,
        version.unwrap_or(b""),
        description.unwrap_or(b""),
        init,
        shutdown,
    );
    if rc == OK {
        events::emit(EV_MODULE, name, b"module registered and active");
    } else if find(name).is_some() {
        events::emit(EV_MODULE, name, b"module registered but inactive");
    }
    rc
}

pub fn start(name: Option<&[u8]>) -> i32 {
    {
        let c = core();
        if c.state != CORE_RUNNING && c.state != CORE_STARTING {
            return ERR_STATE;
        }
    }
    let name = match name {
        Some(n) if !n.is_empty() => n,
        _ => return ERR_ARG,
    };
    let idx = match find(name) {
        Some(i) => i,
        None => return ERR_UNAVAILABLE,
    };
    let (active, init) = {
        let c = core();
        (c.modules[idx].public.active, c.modules[idx].init)
    };
    if active != 0 {
        return OK;
    }
    if let Some(init) = init {
        {
            let c = core();
            c.modules[idx].public.calls = c.modules[idx].public.calls.wrapping_add(1);
        }
        let rc = unsafe { init() };
        if rc != 0 {
            let mut msg = Buf::<256>::new();
            msg.push_str("module ");
            msg.push_bytes(name);
            msg.push_str(" start failed (");
            push_i32(&mut msg, rc);
            msg.push(b')');
            log::write(3, msg.as_slice());
            return ERR;
        }
    }
    {
        let c = core();
        c.modules[idx].public.active = 1;
        c.modules[idx].public.started_ms = now_ms();
    }
    events::emit(EV_MODULE, name, b"module started");
    OK
}

pub fn stop(name: Option<&[u8]>) -> i32 {
    {
        let c = core();
        if c.state != CORE_RUNNING && c.state != CORE_STARTING {
            return ERR_STATE;
        }
    }
    let name = match name {
        Some(n) if !n.is_empty() => n,
        _ => return ERR_ARG,
    };
    let idx = match find(name) {
        Some(i) => i,
        None => return ERR_UNAVAILABLE,
    };
    let (active, shutdown) = {
        let c = core();
        (c.modules[idx].public.active, c.modules[idx].shutdown)
    };
    if active == 0 {
        return OK;
    }
    {
        let c = core();
        c.modules[idx].public.active = 0;
        c.modules[idx].public.started_ms = 0;
    }
    if let Some(shutdown) = shutdown {
        unsafe {
            shutdown();
        }
    }
    events::emit(EV_MODULE, name, b"module stopped");
    OK
}

pub fn snapshot(out: &mut [Module], max: i32) -> i32 {
    if max <= 0 {
        return 0;
    }
    let c = core();
    let mut n = 0i32;
    let mut i = 0usize;
    while i < MAX_MODULES && n < max {
        if c.modules[i].used != 0 {
            out[n as usize] = c.modules[i].public;
            n += 1;
        }
        i += 1;
    }
    n
}

pub fn shutdown_all() {
    let mut i = MAX_MODULES as i32 - 1;
    while i >= 0 {
        let shutdown = {
            let c = core();
            let slot = &c.modules[i as usize];
            if slot.used != 0 { slot.shutdown } else { None }
        };
        if let Some(f) = shutdown {
            unsafe {
                f();
            }
        }
        i -= 1;
    }
}
