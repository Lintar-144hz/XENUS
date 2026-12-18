//! Minimal raw Xlib bindings and event layouts.
//!
//! XENUS already links libX11.  The desktop crate declares only the small
//! surface it needs instead of pulling in a binding crate, which keeps the
//! build offline and the dependency footprint unchanged.

#![allow(non_snake_case, dead_code)]

use core::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void};

pub type Display = c_void;
pub type Window = c_ulong;
pub type Atom = c_ulong;
pub type Pixmap = c_ulong;
pub type Time = c_ulong;
pub type GContext = *mut c_void;

pub const NONE: Window = 0;
pub const CURRENT_TIME: Time = 0;
pub const PARENT_RELATIVE: Pixmap = 1;
pub const PROP_MODE_REPLACE: c_int = 0;
pub const PROP_MODE_APPEND: c_int = 2;
pub const XA_ATOM: Atom = 4;
pub const XA_CARDINAL: Atom = 6;
pub const XA_STRING: Atom = 31;
pub const XA_WINDOW: Atom = 33;
pub const ANY_PROPERTY_TYPE: Atom = 0;

pub const KEY_PRESS: c_int = 2;
pub const BUTTON_PRESS: c_int = 4;
pub const EXPOSE: c_int = 12;
pub const DESTROY_NOTIFY: c_int = 17;
pub const UNMAP_NOTIFY: c_int = 18;
pub const CONFIGURE_NOTIFY: c_int = 22;
pub const PROPERTY_NOTIFY: c_int = 28;
pub const SELECTION_CLEAR: c_int = 29;
pub const SELECTION_REQUEST: c_int = 30;
pub const SELECTION_NOTIFY: c_int = 31;
pub const CLIENT_MESSAGE: c_int = 33;

pub const KEY_PRESS_MASK: c_long = 1 << 0;
pub const BUTTON_PRESS_MASK: c_long = 1 << 2;
pub const EXPOSURE_MASK: c_long = 1 << 15;
pub const STRUCTURE_NOTIFY_MASK: c_long = 1 << 17;
pub const SUBSTRUCTURE_NOTIFY_MASK: c_long = 1 << 19;
pub const SUBSTRUCTURE_REDIRECT_MASK: c_long = 1 << 20;
pub const PROPERTY_CHANGE_MASK: c_long = 1 << 22;
pub const BUTTON1_MASK: c_uint = 1 << 8;
pub const SHIFT_MASK: c_uint = 1 << 0;
pub const CONTROL_MASK: c_uint = 1 << 2;

pub const REVERT_TO_POINTER_ROOT: c_int = 1;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct XAnyEvent {
    pub typ: c_int,
    pub serial: c_ulong,
    pub send_event: c_int,
    pub display: *mut Display,
    pub window: Window,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct XClientMessageEvent {
    pub typ: c_int,
    pub serial: c_ulong,
    pub send_event: c_int,
    pub display: *mut Display,
    pub window: Window,
    pub message_type: Atom,
    pub format: c_int,
    pub data: [c_long; 5],
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct XExposeEvent {
    pub typ: c_int,
    pub serial: c_ulong,
    pub send_event: c_int,
    pub display: *mut Display,
    pub window: Window,
    pub x: c_int,
    pub y: c_int,
    pub width: c_int,
    pub height: c_int,
    pub count: c_int,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct XSelectionRequestEvent {
    pub typ: c_int,
    pub serial: c_ulong,
    pub send_event: c_int,
    pub display: *mut Display,
    pub owner: Window,
    pub requestor: Window,
    pub selection: Atom,
    pub target: Atom,
    pub property: Atom,
    pub time: Time,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct XSelectionClearEvent {
    pub typ: c_int,
    pub serial: c_ulong,
    pub send_event: c_int,
    pub display: *mut Display,
    pub window: Window,
    pub selection: Atom,
    pub time: Time,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct XSelectionEvent {
    pub typ: c_int,
    pub serial: c_ulong,
    pub send_event: c_int,
    pub display: *mut Display,
    pub requestor: Window,
    pub selection: Atom,
    pub target: Atom,
    pub property: Atom,
    pub time: Time,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct XDestroyWindowEvent {
    pub typ: c_int,
    pub serial: c_ulong,
    pub send_event: c_int,
    pub display: *mut Display,
    pub event: Window,
    pub window: Window,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct XConfigureEvent {
    pub typ: c_int,
    pub serial: c_ulong,
    pub send_event: c_int,
    pub display: *mut Display,
    pub event: Window,
    pub window: Window,
    pub x: c_int,
    pub y: c_int,
    pub width: c_int,
    pub height: c_int,
    pub border_width: c_int,
    pub above: Window,
    pub override_redirect: c_int,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct XButtonEvent {
    pub typ: c_int,
    pub serial: c_ulong,
    pub send_event: c_int,
    pub display: *mut Display,
    pub window: Window,
    pub root: Window,
    pub subwindow: Window,
    pub time: Time,
    pub x: c_int,
    pub y: c_int,
    pub x_root: c_int,
    pub y_root: c_int,
    pub state: c_uint,
    pub button: c_uint,
    pub same_screen: c_int,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct XKeyEvent {
    pub typ: c_int,
    pub serial: c_ulong,
    pub send_event: c_int,
    pub display: *mut Display,
    pub window: Window,
    pub root: Window,
    pub subwindow: Window,
    pub time: Time,
    pub x: c_int,
    pub y: c_int,
    pub x_root: c_int,
    pub y_root: c_int,
    pub state: c_uint,
    pub keycode: c_uint,
    pub same_screen: c_int,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct XFontStruct {
    _private: [u8; 0],
}

extern "C" {
    pub fn XInternAtom(dpy: *mut Display, name: *const c_char, only_if_exists: c_int) -> Atom;
    pub fn XGetSelectionOwner(dpy: *mut Display, selection: Atom) -> Window;
    pub fn XConvertSelection(
        dpy: *mut Display,
        selection: Atom,
        target: Atom,
        property: Atom,
        requestor: Window,
        time: Time,
    ) -> c_int;
    pub fn XSetSelectionOwner(
        dpy: *mut Display,
        selection: Atom,
        owner: Window,
        time: Time,
    ) -> c_int;
    pub fn XChangeProperty(
        dpy: *mut Display,
        w: Window,
        property: Atom,
        typ: Atom,
        format: c_int,
        mode: c_int,
        data: *const u8,
        nelements: c_int,
    ) -> c_int;
    pub fn XDeleteProperty(dpy: *mut Display, w: Window, property: Atom) -> c_int;
    pub fn XGetWindowProperty(
        dpy: *mut Display,
        w: Window,
        property: Atom,
        long_offset: c_long,
        long_length: c_long,
        delete: c_int,
        req_type: Atom,
        actual_type: *mut Atom,
        actual_format: *mut c_int,
        nitems: *mut c_ulong,
        bytes_after: *mut c_ulong,
        prop: *mut *mut u8,
    ) -> c_int;
    pub fn XSendEvent(
        dpy: *mut Display,
        w: Window,
        propagate: c_int,
        event_mask: c_long,
        event: *mut c_void,
    ) -> c_int;
    pub fn XCreateSimpleWindow(
        dpy: *mut Display,
        parent: Window,
        x: c_int,
        y: c_int,
        width: c_uint,
        height: c_uint,
        border_width: c_uint,
        border: c_ulong,
        background: c_ulong,
    ) -> Window;
    pub fn XDestroyWindow(dpy: *mut Display, w: Window) -> c_int;
    pub fn XReparentWindow(dpy: *mut Display, w: Window, parent: Window, x: c_int, y: c_int) -> c_int;
    pub fn XMapWindow(dpy: *mut Display, w: Window) -> c_int;
    pub fn XMapRaised(dpy: *mut Display, w: Window) -> c_int;
    pub fn XUnmapWindow(dpy: *mut Display, w: Window) -> c_int;
    pub fn XResizeWindow(dpy: *mut Display, w: Window, width: c_uint, height: c_uint) -> c_int;
    pub fn XMoveWindow(dpy: *mut Display, w: Window, x: c_int, y: c_int) -> c_int;
    pub fn XMoveResizeWindow(
        dpy: *mut Display,
        w: Window,
        x: c_int,
        y: c_int,
        width: c_uint,
        height: c_uint,
    ) -> c_int;
    pub fn XRaiseWindow(dpy: *mut Display, w: Window) -> c_int;
    pub fn XFlush(dpy: *mut Display) -> c_int;
    pub fn XSync(dpy: *mut Display, discard: c_int) -> c_int;
    pub fn XGetGeometry(
        dpy: *mut Display,
        w: Window,
        root: *mut Window,
        x: *mut c_int,
        y: *mut c_int,
        width: *mut c_uint,
        height: *mut c_uint,
        border_width: *mut c_uint,
        depth: *mut c_uint,
    ) -> c_int;
    pub fn XSelectInput(dpy: *mut Display, w: Window, mask: c_long) -> c_int;
    pub fn XSetWindowBackgroundPixmap(dpy: *mut Display, w: Window, pixmap: Pixmap) -> c_int;
    pub fn XClearWindow(dpy: *mut Display, w: Window) -> c_int;
    pub fn XFree(data: *mut c_void) -> c_int;
    pub fn XStoreName(dpy: *mut Display, w: Window, name: *const c_char) -> c_int;
    pub fn XSetInputFocus(dpy: *mut Display, focus: Window, revert_to: c_int, time: Time) -> c_int;
    pub fn XLookupString(
        event: *mut XKeyEvent,
        buffer: *mut c_char,
        nbytes: c_int,
        keysym: *mut c_ulong,
        status: *mut c_void,
    ) -> c_int;
    pub fn XCreateGC(dpy: *mut Display, drawable: c_ulong, valuemask: c_ulong, values: *mut c_void) -> GContext;
    pub fn XFreeGC(dpy: *mut Display, gc: GContext) -> c_int;
    pub fn XSetForeground(dpy: *mut Display, gc: GContext, color: c_ulong) -> c_int;
    pub fn XFillRectangle(
        dpy: *mut Display,
        drawable: c_ulong,
        gc: GContext,
        x: c_int,
        y: c_int,
        width: c_uint,
        height: c_uint,
    ) -> c_int;
    pub fn XDrawRectangle(
        dpy: *mut Display,
        drawable: c_ulong,
        gc: GContext,
        x: c_int,
        y: c_int,
        width: c_uint,
        height: c_uint,
    ) -> c_int;
    pub fn XDrawString(
        dpy: *mut Display,
        drawable: c_ulong,
        gc: GContext,
        x: c_int,
        y: c_int,
        text: *const c_char,
        len: c_int,
    ) -> c_int;
    pub fn XLoadQueryFont(dpy: *mut Display, name: *const c_char) -> *mut XFontStruct;
    pub fn XFreeFont(dpy: *mut Display, font: *mut XFontStruct) -> c_int;
    pub fn XSetFont(dpy: *mut Display, gc: GContext, font: *mut XFontStruct) -> c_int;
    pub fn XTextWidth(font: *mut XFontStruct, text: *const c_char, count: c_int) -> c_int;
}

pub unsafe fn intern(dpy: *mut Display, name: &str) -> Atom {
    let mut buf = Vec::with_capacity(name.len() + 1);
    buf.extend_from_slice(name.as_bytes());
    buf.push(0);
    XInternAtom(dpy, buf.as_ptr() as *const c_char, 0)
}

pub unsafe fn read_property(
    dpy: *mut Display,
    w: Window,
    property: Atom,
    req_type: Atom,
    max_bytes: usize,
) -> Option<Vec<u8>> {
    let mut actual_type: Atom = 0;
    let mut actual_format: c_int = 0;
    let mut nitems: c_ulong = 0;
    let mut bytes_after: c_ulong = 0;
    let mut prop: *mut u8 = core::ptr::null_mut();
    let rc = XGetWindowProperty(
        dpy,
        w,
        property,
        0,
        (max_bytes / 4) as c_long,
        1,
        req_type,
        &mut actual_type,
        &mut actual_format,
        &mut nitems,
        &mut bytes_after,
        &mut prop,
    );
    if rc != 0 || prop.is_null() {
        return None;
    }
    let bytes = if actual_format == 8 {
        nitems as usize
    } else if actual_format == 16 {
        nitems as usize * 2
    } else {
        nitems as usize * 4
    }
    .min(max_bytes);
    let out = core::slice::from_raw_parts(prop, bytes).to_vec();
    XFree(prop as *mut c_void);
    Some(out)
}

pub unsafe fn send_client_message(
    dpy: *mut Display,
    target: Window,
    message_type: Atom,
    data: [c_long; 5],
) {
    let mut ev = XClientMessageEvent {
        typ: CLIENT_MESSAGE,
        serial: 0,
        send_event: 1,
        display: dpy,
        window: target,
        message_type,
        format: 32,
        data,
    };
    XSendEvent(
        dpy,
        target,
        0,
        0,
        &mut ev as *mut XClientMessageEvent as *mut c_void,
    );
}

pub unsafe fn send_selection_notify(request: XSelectionRequestEvent, property: Atom) {
    let mut ev = XSelectionEvent {
        typ: SELECTION_NOTIFY,
        serial: 0,
        send_event: 1,
        display: request.display,
        requestor: request.requestor,
        selection: request.selection,
        target: request.target,
        property,
        time: request.time,
    };
    XSendEvent(
        request.display,
        request.requestor,
        0,
        0,
        &mut ev as *mut XSelectionEvent as *mut c_void,
    );
    XFlush(request.display);
}

pub unsafe fn window_size(dpy: *mut Display, w: Window) -> Option<(u32, u32)> {
    let mut root: Window = 0;
    let mut x: c_int = 0;
    let mut y: c_int = 0;
    let mut width: c_uint = 0;
    let mut height: c_uint = 0;
    let mut border: c_uint = 0;
    let mut depth: c_uint = 0;
    if XGetGeometry(
        dpy,
        w,
        &mut root,
        &mut x,
        &mut y,
        &mut width,
        &mut height,
        &mut border,
        &mut depth,
    ) == 0
    {
        None
    } else {
        Some((width as u32, height as u32))
    }
}

pub unsafe fn change_property8(
    dpy: *mut Display,
    w: Window,
    property: Atom,
    typ: Atom,
    data: &[u8],
) {
    XChangeProperty(
        dpy,
        w,
        property,
        typ,
        8,
        PROP_MODE_REPLACE,
        data.as_ptr(),
        data.len() as c_int,
    );
}

pub unsafe fn change_property32(
    dpy: *mut Display,
    w: Window,
    property: Atom,
    typ: Atom,
    data: &[c_long],
) {
    XChangeProperty(
        dpy,
        w,
        property,
        typ,
        32,
        PROP_MODE_REPLACE,
        data.as_ptr() as *const u8,
        data.len() as c_int,
    );
}
