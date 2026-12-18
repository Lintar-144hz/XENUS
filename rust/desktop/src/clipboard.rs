//! Clipboard ownership for PRIMARY and CLIPBOARD.
//!
//! XENUS owns both selections on a tiny invisible window.  Requests are
//! answered synchronously from bounded in-process buffers; pasting from a
//! foreign owner is asynchronous and completes in the existing event loop
//! (one XConvertSelection, no polling thread).  Cleanup releases ownership and
//! drops the stored text.

use core::ffi::{c_char, c_int, c_long};
use std::sync::Mutex;

use crate::util;
use crate::x11::{self, Atom, Display, Window};

const MAX_CLIP: usize = 1024 * 1024;
const SEL_PRIMARY: usize = 0;
const SEL_CLIPBOARD: usize = 1;

#[derive(Default, Clone, Copy)]
struct PendingPaste {
    selection: usize,
    property: Atom,
    target: Atom,
    failed_utf8: bool,
}

struct ClipboardState {
    dpy: usize,
    root: Window,
    window: Window,
    primary: Atom,
    clipboard: Atom,
    utf8: Atom,
    targets: Atom,
    text: Atom,
    plain: Atom,
    plain_utf8: Atom,
    xenus_property: Atom,
    content: [String; 2],
    owned: [bool; 2],
    pending: Option<PendingPaste>,
    paste: Option<String>,
    paste_error: bool,
    initialised: bool,
}

impl ClipboardState {
    fn selection_atom(&self, which: usize) -> Atom {
        if which == SEL_CLIPBOARD {
            self.clipboard
        } else {
            self.primary
        }
    }
}

static CLIP: Mutex<ClipboardState> = Mutex::new(ClipboardState {
    dpy: 0,
    root: 0,
    window: 0,
    primary: 0,
    clipboard: 0,
    utf8: 0,
    targets: 0,
    text: 0,
    plain: 0,
    plain_utf8: 0,
    xenus_property: 0,
    content: [String::new(), String::new()],
    owned: [false, false],
    pending: None,
    paste: None,
    paste_error: false,
    initialised: false,
});

fn selection_index(name: &str) -> Option<usize> {
    match name {
        "PRIMARY" => Some(SEL_PRIMARY),
        "CLIPBOARD" => Some(SEL_CLIPBOARD),
        _ => None,
    }
}

pub unsafe fn init(dpy: *mut Display, root: Window) -> bool {
    let mut state = CLIP.lock().unwrap();
    if state.initialised {
        return true;
    }
    let window = x11::XCreateSimpleWindow(dpy, root, 0, 0, 1, 1, 0, 0, 0);
    if window == x11::NONE {
        return false;
    }
    x11::XStoreName(dpy, window, b"xenus-clipboard\0".as_ptr() as *const c_char);
    state.dpy = dpy as usize;
    state.root = root;
    state.window = window;
    state.primary = x11::intern(dpy, "PRIMARY");
    state.clipboard = x11::intern(dpy, "CLIPBOARD");
    state.utf8 = x11::intern(dpy, "UTF8_STRING");
    state.targets = x11::intern(dpy, "TARGETS");
    state.text = x11::intern(dpy, "TEXT");
    state.plain = x11::intern(dpy, "text/plain");
    state.plain_utf8 = x11::intern(dpy, "text/plain;charset=utf-8");
    state.xenus_property = x11::intern(dpy, "_XENUS_CLIPBOARD_PASTE");
    state.initialised = true;
    true
}

pub fn set(selection: &str, text: &str) -> Result<(), String> {
    let which = selection_index(selection).ok_or_else(|| "unknown selection".to_string())?;
    if text.len() > MAX_CLIP {
        return Err("clipboard text is too large".into());
    }
    if text.bytes().any(|b| b == 0) {
        return Err("clipboard text contains NUL".into());
    }
    let mut state = CLIP.lock().unwrap();
    if !state.initialised {
        return Err("clipboard is not initialised".into());
    }
    let dpy = state.dpy as *mut Display;
    let atom = state.selection_atom(which);
    unsafe {
        x11::XSetSelectionOwner(dpy, atom, state.window, x11::CURRENT_TIME);
        if x11::XGetSelectionOwner(dpy, atom) != state.window {
            return Err("another client owns the selection".into());
        }
        x11::XFlush(dpy);
    }
    state.content[which].clear();
    state.content[which].push_str(text);
    state.owned[which] = true;
    Ok(())
}

pub fn get(selection: &str) -> Option<String> {
    let which = selection_index(selection)?;
    let state = CLIP.lock().ok()?;
    if state.owned[which] {
        Some(state.content[which].clone())
    } else {
        None
    }
}

pub fn is_owner(selection: &str) -> bool {
    let Some(which) = selection_index(selection) else {
        return false;
    };
    let Ok(state) = CLIP.lock() else {
        return false;
    };
    if !state.initialised {
        return false;
    }
    let atom = state.selection_atom(which);
    unsafe { x11::XGetSelectionOwner(state.dpy as *mut Display, atom) == state.window }
}

/// Start an asynchronous paste.  The result is collected by
/// `take_paste()` once the SelectionNotify has been handled.
pub fn request_paste(selection: &str) -> Result<(), String> {
    let which = selection_index(selection).ok_or_else(|| "unknown selection".to_string())?;
    let mut state = CLIP.lock().unwrap();
    if !state.initialised {
        return Err("clipboard is not initialised".into());
    }
    if state.owned[which] {
        state.paste = Some(state.content[which].clone());
        state.paste_error = false;
        state.pending = None;
        return Ok(());
    }
    let dpy = state.dpy as *mut Display;
    let atom = state.selection_atom(which);
    let target = state.utf8;
    let property = state.xenus_property;
    let window = state.window;
    let rc = unsafe {
        x11::XConvertSelection(
            dpy,
            atom,
            target,
            property,
            window,
            x11::CURRENT_TIME,
        )
    };
    if rc == 0 {
        return Err("could not request selection".into());
    }
    state.pending = Some(PendingPaste {
        selection: which,
        property,
        target,
        failed_utf8: false,
    });
    state.paste = None;
    state.paste_error = false;
    unsafe { x11::XFlush(dpy) };
    Ok(())
}

/// Take the completed paste, if any.  Returns `None` when nothing is ready
/// or an error occurred (use `paste_error()` to distinguish).
pub fn take_paste() -> Option<String> {
    let mut state = CLIP.lock().ok()?;
    state.paste.take()
}

pub fn paste_error() -> bool {
    CLIP.lock().map(|s| s.paste_error).unwrap_or(false)
}

fn serve_request(
    state: &ClipboardState,
    selection: Atom,
    target: Atom,
) -> Option<(Atom, &[u8], bool)> {
    if target == state.targets {
        return None;
    }
    if target == state.utf8 || target == state.text || target == state.plain || target == state.plain_utf8
        || target == x11::XA_STRING
    {
        let which = if selection == state.clipboard {
            SEL_CLIPBOARD
        } else {
            SEL_PRIMARY
        };
        if state.owned[which] {
            let typ = if target == x11::XA_STRING {
                x11::XA_STRING
            } else {
                state.utf8
            };
            return Some((typ, state.content[which].as_bytes(), false));
        }
    }
    None
}

unsafe fn handle_request(event: *mut core::ffi::c_void) -> bool {
    let ev = &*(event as *const x11::XSelectionRequestEvent);
    let dpy = ev.display;
    let mut state = CLIP.lock().unwrap();
    if !state.initialised || ev.owner != state.window {
        return false;
    }
    let property = if ev.property != x11::NONE {
        ev.property
    } else {
        state.xenus_property
    };

    // TARGETS: advertise UTF8_STRING, STRING and text/plain.
    if ev.target == state.targets {
        let atoms: [c_long; 6] = [
            state.targets as c_long,
            state.utf8 as c_long,
            x11::XA_STRING as c_long,
            state.text as c_long,
            state.plain as c_long,
            state.plain_utf8 as c_long,
        ];
        x11::XChangeProperty(
            dpy,
            ev.requestor,
            property,
            x11::XA_ATOM,
            32,
            x11::PROP_MODE_REPLACE,
            atoms.as_ptr() as *const u8,
            atoms.len() as c_int,
        );
        x11::send_selection_notify(*ev, property);
        return true;
    }

    if let Some((typ, bytes, _)) = serve_request(&state, ev.selection, ev.target) {
        x11::XChangeProperty(
            dpy,
            ev.requestor,
            property,
            typ,
            8,
            x11::PROP_MODE_REPLACE,
            bytes.as_ptr(),
            bytes.len() as c_int,
        );
        x11::send_selection_notify(*ev, property);
        return true;
    }

    // Unsupported target: report failure rather than serving wrong data.
    x11::send_selection_notify(*ev, x11::NONE);
    let _ = &mut state;
    true
}

unsafe fn handle_notify(event: *mut core::ffi::c_void) -> bool {
    let ev = &*(event as *const x11::XSelectionEvent);
    let mut state = CLIP.lock().unwrap();
    if !state.initialised || ev.requestor != state.window {
        return false;
    }
    let Some(pending) = state.pending.clone() else {
        return false;
    };
    if ev.selection != state.selection_atom(pending.selection) {
        return false;
    }
    if ev.property == x11::NONE {
        // Fall back to STRING once when UTF8_STRING was not offered.
        if !pending.failed_utf8 && pending.target == state.utf8 {
            let dpy = state.dpy as *mut Display;
            let selection = state.selection_atom(pending.selection);
            let property = pending.property;
            state.pending = Some(PendingPaste {
                failed_utf8: true,
                target: x11::XA_STRING,
                ..pending
            });
            x11::XConvertSelection(
                dpy,
                selection,
                x11::XA_STRING,
                property,
                state.window,
                x11::CURRENT_TIME,
            );
            x11::XFlush(dpy);
            return true;
        }
        state.pending = None;
        state.paste = None;
        state.paste_error = true;
        return true;
    }
    let dpy = state.dpy as *mut Display;
    let mut actual_type: Atom = 0;
    let mut actual_format: c_int = 0;
    let mut nitems: core::ffi::c_ulong = 0;
    let mut bytes_after: core::ffi::c_ulong = 0;
    let mut prop: *mut u8 = core::ptr::null_mut();
    let rc = x11::XGetWindowProperty(
        dpy,
        state.window,
        ev.property,
        0,
        (MAX_CLIP / 4) as c_long,
        1,
        x11::ANY_PROPERTY_TYPE,
        &mut actual_type,
        &mut actual_format,
        &mut nitems,
        &mut bytes_after,
        &mut prop,
    );
    if rc != 0 || prop.is_null() {
        state.pending = None;
        state.paste_error = true;
        return true;
    }
    let bytes = if actual_format == 8 {
        nitems as usize
    } else if actual_format == 16 {
        nitems as usize * 2
    } else {
        nitems as usize * 4
    }
    .min(MAX_CLIP);
    let data = core::slice::from_raw_parts(prop, bytes).to_vec();
    x11::XFree(prop as *mut core::ffi::c_void);
    let text = String::from_utf8(data).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned());
    state.paste = Some(text);
    state.paste_error = false;
    state.pending = None;
    true
}

unsafe fn handle_clear(event: *mut core::ffi::c_void) -> bool {
    let ev = &*(event as *const x11::XSelectionClearEvent);
    let mut state = CLIP.lock().unwrap();
    if !state.initialised || ev.window != state.window {
        return false;
    }
    let which = if ev.selection == state.clipboard {
        Some(SEL_CLIPBOARD)
    } else if ev.selection == state.primary {
        Some(SEL_PRIMARY)
    } else {
        None
    };
    if let Some(which) = which {
        state.owned[which] = false;
        state.content[which].clear();
        return true;
    }
    false
}

pub unsafe fn handle_event(event: *mut core::ffi::c_void) -> bool {
    if event.is_null() {
        return false;
    }
    let typ = (*(event as *const x11::XAnyEvent)).typ;
    match typ {
        x11::SELECTION_REQUEST => handle_request(event),
        x11::SELECTION_NOTIFY => handle_notify(event),
        x11::SELECTION_CLEAR => handle_clear(event),
        _ => false,
    }
}

pub unsafe fn cleanup() {
    let mut state = CLIP.lock().unwrap();
    if !state.initialised {
        return;
    }
    let dpy = state.dpy as *mut Display;
    for which in 0..2 {
        if state.owned[which] {
            let atom = state.selection_atom(which);
            if x11::XGetSelectionOwner(dpy, atom) == state.window {
                x11::XSetSelectionOwner(dpy, atom, x11::NONE, x11::CURRENT_TIME);
            }
        }
        state.owned[which] = false;
        state.content[which].clear();
    }
    if state.window != 0 {
        x11::XDestroyWindow(dpy, state.window);
        state.window = 0;
    }
    state.pending = None;
    state.paste = None;
    state.initialised = false;
    x11::XFlush(dpy);
}

// ---------------------------------------------------------------- C ABI --

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_clipboard_init(
    dpy: *mut core::ffi::c_void,
    root: core::ffi::c_ulong,
) -> c_int {
    if init(dpy as *mut Display, root) {
        1
    } else {
        0
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_clipboard_set(
    selection: *const c_char,
    text: *const c_char,
) -> c_int {
    let (Some(sel), Some(text)) = (util::cstr(selection), util::cstr(text)) else {
        return -1;
    };
    match set(
        &String::from_utf8_lossy(sel),
        &String::from_utf8_lossy(text),
    ) {
        Ok(()) => 0,
        Err(_) => -1,
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_clipboard_is_owner(selection: *const c_char) -> c_int {
    let Some(sel) = util::cstr(selection) else {
        return 0;
    };
    if is_owner(&String::from_utf8_lossy(sel)) {
        1
    } else {
        0
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_clipboard_request_paste(selection: *const c_char) -> c_int {
    let Some(sel) = util::cstr(selection) else {
        return -1;
    };
    match request_paste(&String::from_utf8_lossy(sel)) {
        Ok(()) => 0,
        Err(_) => -1,
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_clipboard_take_paste(
    out: *mut c_char,
    out_size: usize,
) -> c_int {
    if out.is_null() || out_size == 0 {
        return 0;
    }
    match take_paste() {
        Some(text) => {
            if text.len() >= out_size {
                // Do not truncate silently: the caller sees an error and can
                // retry with a larger buffer.
                copy_paste_error(out, out_size, "clipboard text does not fit");
                return -1;
            }
            util::copy_cstr(
                core::slice::from_raw_parts_mut(out as *mut u8, out_size),
                text.as_bytes(),
            );
            1
        }
        None => {
            if paste_error() {
                copy_paste_error(out, out_size, "clipboard request failed");
                -1
            } else {
                0
            }
        }
    }
}

unsafe fn copy_paste_error(out: *mut c_char, out_size: usize, message: &str) {
    util::copy_cstr(
        core::slice::from_raw_parts_mut(out as *mut u8, out_size),
        message.as_bytes(),
    );
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_clipboard_event(event: *mut core::ffi::c_void) -> c_int {
    if handle_event(event) {
        1
    } else {
        0
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_clipboard_cleanup() {
    cleanup();
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_clipboard_pending() -> c_int {
    CLIP
        .lock()
        .map(|s| if s.pending.is_some() { 1 } else { 0 })
        .unwrap_or(0)
}
