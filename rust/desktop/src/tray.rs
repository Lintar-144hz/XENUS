//! Real X11 system tray host (_NET_SYSTEM_TRAY + XEmbed).
//!
//! XENUS owns `_NET_SYSTEM_TRAY_S<screen>` when no other tray manager is
//! running, announces itself with the MANAGER client message, accepts dock
//! requests and embeds icon windows into a child of the panel.  All state is
//! released on shutdown; no helper process is started.

use core::ffi::{c_char, c_int, c_long, c_uint, c_void};
use std::sync::Mutex;

use crate::util;
use crate::x11::{self, Atom, Display, Window};

const SLOT: i32 = 24;
const PAD: i32 = 2;
const MAX_ICONS: usize = 16;

const SYSTEM_TRAY_REQUEST_DOCK: c_long = 0;
const SYSTEM_TRAY_BEGIN_MESSAGE: c_long = 1;
const SYSTEM_TRAY_CANCEL_MESSAGE: c_long = 2;

const XEMBED_EMBEDDED_NOTIFY: c_long = 0;
const XEMBED_WINDOW_ACTIVATE: c_long = 1;

struct TrayState {
    dpy: usize,
    panel: Window,
    host: Window,
    selection: Atom,
    opcode: Atom,
    manager: Atom,
    xembed: Atom,
    orientation: Atom,
    icons: Vec<Window>,
    x: i32,
    y: i32,
    height: i32,
    owner: bool,
    initialised: bool,
}

impl Default for TrayState {
    fn default() -> Self {
        Self {
            dpy: 0,
            panel: 0,
            host: 0,
            selection: 0,
            opcode: 0,
            manager: 0,
            xembed: 0,
            orientation: 0,
            icons: Vec::new(),
            x: 0,
            y: 3,
            height: 22,
            owner: false,
            initialised: false,
        }
    }
}

static TRAY: Mutex<TrayState> = Mutex::new(TrayState {
    dpy: 0,
    panel: 0,
    host: 0,
    selection: 0,
    opcode: 0,
    manager: 0,
    xembed: 0,
    orientation: 0,
    icons: Vec::new(),
    x: 0,
    y: 3,
    height: 22,
    owner: false,
    initialised: false,
});

fn dpy_ptr(state: &TrayState) -> *mut Display {
    state.dpy as *mut Display
}

fn screen_selection(dpy: *mut Display) -> String {
    // The shell runs on the default screen.  XDefaultScreen is a macro in C;
    // the selection atom for screen 0 is the one every panel uses.
    let _ = dpy;
    "_NET_SYSTEM_TRAY_S0".to_string()
}

unsafe fn send_embed_notify(dpy: *mut Display, client: Window, host: Window, timestamp: c_long) {
    let xembed = x11::intern(dpy, "_XEMBED");
    let mut ev = x11::XClientMessageEvent {
        typ: x11::CLIENT_MESSAGE,
        serial: 0,
        send_event: 1,
        display: dpy,
        window: client,
        message_type: xembed,
        format: 32,
        data: [timestamp, XEMBED_EMBEDDED_NOTIFY, 0, host as c_long, 0],
    };
    x11::XSendEvent(
        dpy,
        client,
        0,
        0,
        &mut ev as *mut x11::XClientMessageEvent as *mut c_void,
    );
}

unsafe fn send_embed_activate(dpy: *mut Display, client: Window, timestamp: c_long) {
    let xembed = x11::intern(dpy, "_XEMBED");
    let mut ev = x11::XClientMessageEvent {
        typ: x11::CLIENT_MESSAGE,
        serial: 0,
        send_event: 1,
        display: dpy,
        window: client,
        message_type: xembed,
        format: 32,
        data: [timestamp, XEMBED_WINDOW_ACTIVATE, 0, 0, 0],
    };
    x11::XSendEvent(
        dpy,
        client,
        0,
        0,
        &mut ev as *mut x11::XClientMessageEvent as *mut c_void,
    );
}

unsafe fn layout(state: &mut TrayState) {
    if state.host == 0 {
        return;
    }
    let dpy = dpy_ptr(state);
    let size = (state.height - 2 * PAD).clamp(12, SLOT);
    for (i, icon) in state.icons.iter().enumerate() {
        let x = PAD + i as i32 * SLOT;
        let y = (state.height - size) / 2;
        x11::XMoveResizeWindow(dpy, *icon, x, y, size as c_uint, size as c_uint);
    }
    let width = tray_width_for(state.icons.len());
    x11::XResizeWindow(dpy, state.host, width as c_uint, state.height.max(1) as c_uint);
    x11::XClearWindow(dpy, state.host);
    x11::XFlush(dpy);
}

fn tray_width_for(count: usize) -> i32 {
    if count == 0 {
        0
    } else {
        2 * PAD + count as i32 * SLOT
    }
}

unsafe fn dock(state: &mut TrayState, window: Window) -> bool {
    if window == 0 || window == state.host || state.icons.contains(&window) {
        return false;
    }
    if state.icons.len() >= MAX_ICONS {
        return false;
    }
    let dpy = dpy_ptr(state);
    if x11::window_size(dpy, window).is_none() {
        return false;
    }
    x11::XSelectInput(
        dpy,
        window,
        x11::STRUCTURE_NOTIFY_MASK | x11::PROPERTY_CHANGE_MASK,
    );
    x11::XReparentWindow(dpy, window, state.host, PAD, PAD);
    x11::XMapRaised(dpy, window);
    state.icons.push(window);
    send_embed_notify(dpy, window, state.host, x11::CURRENT_TIME as c_long);
    send_embed_activate(dpy, window, x11::CURRENT_TIME as c_long);
    layout(state);
    x11::XFlush(dpy);
    true
}

unsafe fn undock(state: &mut TrayState, window: Window) {
    if let Some(pos) = state.icons.iter().position(|w| *w == window) {
        state.icons.remove(pos);
        if state.host != 0 {
            let dpy = dpy_ptr(state);
            // Give the client back to the root window instead of destroying it
            // with the host window.
            x11::XReparentWindow(dpy, window, x11::NONE, 0, 0);
            x11::XUnmapWindow(dpy, window);
            layout(state);
        }
    }
}

unsafe fn release_icons(state: &mut TrayState) {
    if state.host == 0 {
        state.icons.clear();
        return;
    }
    let dpy = dpy_ptr(state);
    for icon in state.icons.drain(..) {
        x11::XReparentWindow(dpy, icon, x11::NONE, 0, 0);
        x11::XUnmapWindow(dpy, icon);
    }
    x11::XResizeWindow(dpy, state.host, 1, state.height.max(1) as c_uint);
    x11::XFlush(dpy);
}

pub fn is_available() -> bool {
    TRAY.lock().map(|s| s.owner).unwrap_or(false)
}

pub fn width() -> i32 {
    TRAY
        .lock()
        .map(|s| {
            if s.owner {
                tray_width_for(s.icons.len())
            } else {
                0
            }
        })
        .unwrap_or(0)
}

pub fn count() -> i32 {
    TRAY
        .lock()
        .map(|s| if s.owner { s.icons.len() as i32 } else { 0 })
        .unwrap_or(0)
}

pub unsafe fn init(dpy: *mut Display, panel: Window, x: i32, y: i32, height: i32) -> bool {
    let mut state = TRAY.lock().unwrap();
    if state.initialised {
        state.x = x;
        state.y = y;
        state.height = height.max(12);
        if state.host != 0 {
            x11::XMoveResizeWindow(
                dpy,
                state.host,
                x,
                y,
                tray_width_for(state.icons.len()).max(1) as c_uint,
                state.height as c_uint,
            );
            layout(&mut state);
        }
        return state.owner;
    }

    let selection = x11::intern(dpy, &screen_selection(dpy));
    let host = x11::XCreateSimpleWindow(
        dpy,
        panel,
        x,
        y,
        1,
        height.max(12) as c_uint,
        0,
        0,
        0,
    );
    x11::XSelectInput(
        dpy,
        host,
        x11::EXPOSURE_MASK
            | x11::STRUCTURE_NOTIFY_MASK
            | x11::SUBSTRUCTURE_NOTIFY_MASK
            | x11::PROPERTY_CHANGE_MASK,
    );
    x11::XSetWindowBackgroundPixmap(dpy, host, x11::PARENT_RELATIVE);
    x11::XStoreName(
        dpy,
        host,
        b"xenus-tray\0".as_ptr() as *const c_char,
    );

    state.dpy = dpy as usize;
    state.panel = panel;
    state.host = host;
    state.selection = selection;
    state.opcode = x11::intern(dpy, "_NET_SYSTEM_TRAY_OPCODE");
    state.manager = x11::intern(dpy, "MANAGER");
    state.xembed = x11::intern(dpy, "_XEMBED");
    state.orientation = x11::intern(dpy, "_NET_SYSTEM_TRAY_ORIENTATION");
    state.x = x;
    state.y = y;
    state.height = height.max(12);
    state.initialised = true;

    let existing = x11::XGetSelectionOwner(dpy, selection);
    if existing != x11::NONE {
        // Another tray manager is active.  Do not steal its selection; the
        // panel keeps its fallback area and reports the tray as unavailable.
        state.owner = false;
        x11::XDestroyWindow(dpy, host);
        state.host = 0;
        return false;
    }

    x11::XSetSelectionOwner(dpy, selection, host, x11::CURRENT_TIME);
    if x11::XGetSelectionOwner(dpy, selection) != host {
        state.owner = false;
        x11::XDestroyWindow(dpy, host);
        state.host = 0;
        return false;
    }
    state.owner = true;

    // Horizontal orientation, matching the panel.
    let orientation: c_long = 0;
    x11::change_property32(
        dpy,
        host,
        state.orientation,
        x11::XA_CARDINAL,
        &[orientation],
    );

    // Announce the new manager to the root window.
    let mut ev = x11::XClientMessageEvent {
        typ: x11::CLIENT_MESSAGE,
        serial: 0,
        send_event: 1,
        display: dpy,
        window: x11::NONE,
        message_type: state.manager,
        format: 32,
        data: [
            x11::CURRENT_TIME as c_long,
            selection as c_long,
            host as c_long,
            0,
            0,
        ],
    };
    // The root window is the default root; use the host's root via geometry.
    let mut root: Window = 0;
    let mut rx = 0;
    let mut ry = 0;
    let mut rw: c_uint = 0;
    let mut rh: c_uint = 0;
    let mut border: c_uint = 0;
    let mut depth: c_uint = 0;
    if x11::XGetGeometry(
        dpy,
        host,
        &mut root,
        &mut rx,
        &mut ry,
        &mut rw,
        &mut rh,
        &mut border,
        &mut depth,
    ) != 0
    {
        ev.window = root;
        x11::XSendEvent(
            dpy,
            root,
            0,
            x11::STRUCTURE_NOTIFY_MASK,
            &mut ev as *mut x11::XClientMessageEvent as *mut c_void,
        );
    }

    x11::XMapWindow(dpy, host);
    x11::XFlush(dpy);
    true
}

/// Returns true when the event belonged to the tray host and was consumed.
pub unsafe fn handle_event(event: *mut c_void) -> bool {
    if event.is_null() {
        return false;
    }
    let mut state = match TRAY.lock() {
        Ok(s) => s,
        Err(_) => return false,
    };
    if !state.initialised || state.host == 0 {
        return false;
    }
    let dpy = dpy_ptr(&state);
    if dpy.is_null() {
        return false;
    }
    let any = &*(event as *const x11::XAnyEvent);

    match any.typ {
        x11::CLIENT_MESSAGE => {
            let msg = &*(event as *const x11::XClientMessageEvent);
            if msg.window != state.host {
                return false;
            }
            if msg.message_type == state.opcode {
                let opcode = msg.data[1];
                let client = msg.data[2] as Window;
                match opcode {
                    SYSTEM_TRAY_REQUEST_DOCK => {
                        dock(&mut state, client);
                        return true;
                    }
                    SYSTEM_TRAY_BEGIN_MESSAGE => {
                        // Balloon messages are ignored; the tray still works.
                        return true;
                    }
                    SYSTEM_TRAY_CANCEL_MESSAGE => return true,
                    _ => return true,
                }
            }
            if msg.message_type == state.xembed {
                // Focus/modality requests are accepted but require no action.
                return true;
            }
            false
        }
        x11::DESTROY_NOTIFY => {
            let destroyed = (*(event as *const x11::XDestroyWindowEvent)).window;
            if state.icons.contains(&destroyed) {
                let pos = state.icons.iter().position(|w| *w == destroyed).unwrap();
                state.icons.remove(pos);
                layout(&mut state);
                return true;
            }
            false
        }
        x11::SELECTION_CLEAR => {
            let ev = &*(event as *const x11::XSelectionClearEvent);
            if ev.window == state.host && ev.selection == state.selection {
                state.owner = false;
                release_icons(&mut state);
                return true;
            }
            false
        }
        x11::EXPOSE => {
            let ev = &*(event as *const x11::XExposeEvent);
            if ev.window == state.host {
                x11::XClearWindow(dpy, state.host);
                return true;
            }
            false
        }
        x11::CONFIGURE_NOTIFY => {
            let ev = &*(event as *const x11::XConfigureEvent);
            if ev.window == state.host {
                return true;
            }
            if state.icons.contains(&ev.window) {
                // Keep icons inside the slot grid even if the client resizes.
                layout(&mut state);
                return true;
            }
            false
        }
        _ => false,
    }
}

pub unsafe fn set_geometry(x: i32, y: i32, height: i32) {
    let mut state = TRAY.lock().unwrap();
    state.x = x;
    state.y = y;
    state.height = height.max(12);
    if state.initialised && state.host != 0 {
        let dpy = dpy_ptr(&state);
        x11::XMoveResizeWindow(
            dpy,
            state.host,
            x,
            y,
            tray_width_for(state.icons.len()).max(1) as c_uint,
            state.height as c_uint,
        );
        layout(&mut state);
        x11::XFlush(dpy);
    }
}

pub unsafe fn cleanup() {
    let mut state = TRAY.lock().unwrap();
    if !state.initialised {
        return;
    }
    let dpy = dpy_ptr(&state);
    if dpy.is_null() {
        return;
    }
    if state.owner {
        let current = x11::XGetSelectionOwner(dpy, state.selection);
        if current == state.host {
            x11::XSetSelectionOwner(dpy, state.selection, x11::NONE, x11::CURRENT_TIME);
        }
        state.owner = false;
    }
    release_icons(&mut state);
    if state.host != 0 {
        x11::XDestroyWindow(dpy, state.host);
        state.host = 0;
    }
    state.initialised = false;
    state.panel = 0;
    state.dpy = 0;
    x11::XFlush(dpy);
}

// ---------------------------------------------------------------- C ABI --

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_tray_init(
    dpy: *mut c_void,
    panel: core::ffi::c_ulong,
    x: c_int,
    y: c_int,
    height: c_int,
) -> c_int {
    if init(dpy as *mut Display, panel, x, y, height) {
        1
    } else {
        0
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_tray_available() -> c_int {
    if is_available() {
        1
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn xenus_desktop_tray_width() -> c_int {
    width()
}

#[no_mangle]
pub extern "C" fn xenus_desktop_tray_count() -> c_int {
    count()
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_tray_event(event: *mut c_void) -> c_int {
    if handle_event(event) {
        1
    } else {
        0
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_tray_set_geometry(
    x: c_int,
    y: c_int,
    height: c_int,
) {
    set_geometry(x, y, height);
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_tray_cleanup() {
    cleanup();
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_tray_owner_name(out: *mut c_char, out_size: usize) {
    if out.is_null() || out_size == 0 {
        return;
    }
    let state = TRAY.lock().unwrap();
    let text = if state.owner { "xenus" } else { "" };
    util::copy_cstr(
        core::slice::from_raw_parts_mut(out as *mut u8, out_size),
        text.as_bytes(),
    );
}
