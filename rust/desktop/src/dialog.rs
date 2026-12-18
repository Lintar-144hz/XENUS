//! Small event-driven modal dialog used for logout/session actions and
//! destructive confirmations.  It is a regular X11 window handled by the
//! existing event loop; nothing blocks.

use core::ffi::{c_char, c_int, c_ulong, c_void};
use std::sync::Mutex;

use crate::util;
use crate::x11::{self, Display, Window};

const WHITE: c_ulong = 0x00F0F0F0;
const DIM: c_ulong = 0x00303030;
const OUTLINE: c_ulong = 0x00A0A0A0;

struct Button {
    label: String,
    result: c_int,
    rect: [c_int; 4],
}

struct DialogState {
    dpy: usize,
    window: Window,
    gc: x11::GContext,
    font: *mut x11::XFontStruct,
    message: String,
    buttons: Vec<Button>,
    selected: usize,
    result: c_int,
    active: bool,
    width: c_int,
    height: c_int,
}

// Xlib owns the display/GC/font; the shell is single-threaded, so the mutex is
// only a re-entrancy guard and the raw handles never cross threads.
unsafe impl Send for DialogState {}

static DIALOG: Mutex<DialogState> = Mutex::new(DialogState {
    dpy: 0,
    window: 0,
    gc: core::ptr::null_mut(),
    font: core::ptr::null_mut(),
    message: String::new(),
    buttons: Vec::new(),
    selected: 0,
    result: -1,
    active: false,
    width: 420,
    height: 160,
});

unsafe fn draw(state: &DialogState) {
    if state.window == 0 {
        return;
    }
    let dpy = state.dpy as *mut Display;
    x11::XSetForeground(dpy, state.gc, DIM);
    x11::XFillRectangle(
        dpy,
        state.window,
        state.gc,
        1,
        1,
        (state.width - 2) as core::ffi::c_uint,
        (state.height - 2) as core::ffi::c_uint,
    );
    x11::XSetForeground(dpy, state.gc, OUTLINE);
    x11::XDrawRectangle(
        dpy,
        state.window,
        state.gc,
        0,
        0,
        state.width as core::ffi::c_uint - 1,
        state.height as core::ffi::c_uint - 1,
    );
    x11::XSetForeground(dpy, state.gc, WHITE);
    let msg = state.message.as_bytes();
    let len = msg.len().min(120) as c_int;
    x11::XDrawString(dpy, state.window, state.gc, 18, 34, msg.as_ptr() as *const c_char, len);

    for (index, button) in state.buttons.iter().enumerate() {
        let [x, y, w, h] = button.rect;
        if index == state.selected {
            x11::XSetForeground(dpy, state.gc, OUTLINE);
            x11::XFillRectangle(
                dpy,
                state.window,
                state.gc,
                x,
                y,
                w as core::ffi::c_uint,
                h as core::ffi::c_uint,
            );
            x11::XSetForeground(dpy, state.gc, 0x00101010);
        } else {
            x11::XSetForeground(dpy, state.gc, OUTLINE);
            x11::XDrawRectangle(
                dpy,
                state.window,
                state.gc,
                x,
                y,
                w as core::ffi::c_uint,
                h as core::ffi::c_uint,
            );
            x11::XSetForeground(dpy, state.gc, WHITE);
        }
        let label = button.label.as_bytes();
        let tw = x11::XTextWidth(
            state.font,
            label.as_ptr() as *const c_char,
            label.len() as c_int,
        );
        x11::XDrawString(
            dpy,
            state.window,
            state.gc,
            x + (w - tw) / 2,
            y + h / 2 + 5,
            label.as_ptr() as *const c_char,
            label.len() as c_int,
        );
    }
    x11::XFlush(dpy);
}

fn button_labels(kind: c_int) -> Vec<(&'static str, c_int)> {
    match kind {
        1 => vec![("Cancel", 0), ("Log Out", 1), ("Restart Session", 2), ("Shut Down", 3)],
        2 => vec![("Cancel", 0), ("Confirm", 1)],
        _ => vec![("Cancel", 0), ("Log Out", 1)],
    }
}

pub unsafe fn open(
    dpy: *mut Display,
    root: Window,
    screen_width: c_int,
    screen_height: c_int,
    title: &str,
    message: &str,
    kind: c_int,
) -> bool {
    let mut state = DIALOG.lock().unwrap();
    if state.active {
        return false;
    }
    let width = 460;
    let height = if kind == 1 { 150 } else { 170 };
    let x = (screen_width - width) / 2;
    let y = (screen_height - height) / 2;
    let window = x11::XCreateSimpleWindow(
        dpy,
        root,
        x.max(0),
        y.max(0),
        width as core::ffi::c_uint,
        height as core::ffi::c_uint,
        1,
        OUTLINE,
        0,
    );
    if window == x11::NONE {
        return false;
    }
    x11::XSelectInput(
        dpy,
        window,
        x11::EXPOSURE_MASK | x11::BUTTON_PRESS_MASK | x11::KEY_PRESS_MASK,
    );
    x11::XStoreName(dpy, window, title.as_bytes().as_ptr() as *const c_char);
    let gc = x11::XCreateGC(dpy, window, 0, core::ptr::null_mut());
    let font = x11::XLoadQueryFont(dpy, b"fixed\0".as_ptr() as *const c_char);
    if !font.is_null() {
        x11::XSetFont(dpy, gc, font);
    }
    let mut buttons = Vec::new();
    let mut bx = width - 14;
    let by = height - 48;
    for (label, result) in button_labels(kind).into_iter().rev() {
        let tw = if font.is_null() {
            label.len() as c_int * 7
        } else {
            x11::XTextWidth(font, label.as_bytes().as_ptr() as *const c_char, label.len() as c_int)
        };
        let bw = (tw + 24).clamp(70, 150);
        bx -= bw;
        buttons.push(Button {
            label: label.to_string(),
            result,
            rect: [bx, by, bw, 30],
        });
        bx -= 8;
    }
    buttons.reverse();
    state.dpy = dpy as usize;
    state.window = window;
    state.gc = gc;
    state.font = font;
    state.message = message.chars().take(120).collect();
    state.buttons = buttons;
    state.selected = 0;
    state.result = -1;
    state.active = true;
    state.width = width;
    state.height = height;
    x11::XMapRaised(dpy, window);
    x11::XSetInputFocus(dpy, window, x11::REVERT_TO_POINTER_ROOT, x11::CURRENT_TIME);
    x11::XFlush(dpy);
    true
}

unsafe fn close(state: &mut DialogState) {
    let dpy = state.dpy as *mut Display;
    if state.window != 0 {
        x11::XDestroyWindow(dpy, state.window);
    }
    if !state.gc.is_null() {
        x11::XFreeGC(dpy, state.gc);
    }
    if !state.font.is_null() {
        x11::XFreeFont(dpy, state.font);
    }
    state.window = 0;
    state.gc = core::ptr::null_mut();
    state.font = core::ptr::null_mut();
    state.buttons.clear();
    state.active = false;
    x11::XFlush(dpy);
}

fn activate(state: &mut DialogState, index: usize) {
    if let Some(button) = state.buttons.get(index) {
        state.result = button.result;
    }
}

pub unsafe fn handle_event(event: *mut c_void) -> bool {
    if event.is_null() {
        return false;
    }
    let mut state = DIALOG.lock().unwrap();
    if !state.active || state.window == 0 {
        return false;
    }
    let dpy = state.dpy as *mut Display;
    let any = &*(event as *const x11::XAnyEvent);
    if any.window != state.window {
        return false;
    }
    match any.typ {
        x11::EXPOSE => {
            draw(&state);
            true
        }
        x11::BUTTON_PRESS => {
            let ev = &*(event as *const x11::XButtonEvent);
            if ev.button == 1 {
                for (i, button) in state.buttons.iter().enumerate() {
                    let [bx, by, bw, bh] = button.rect;
                    if ev.x >= bx && ev.x < bx + bw && ev.y >= by && ev.y < by + bh {
                        activate(&mut state, i);
                        if state.result >= 0 {
                            close(&mut state);
                        }
                        return true;
                    }
                }
            }
            true
        }
        x11::KEY_PRESS => {
            let ev = &mut *(event as *mut x11::XKeyEvent);
            let mut buf = [0u8; 8];
            let mut keysym: c_ulong = 0;
            x11::XLookupString(ev, buf.as_mut_ptr(), 8, &mut keysym, core::ptr::null_mut());
            match keysym {
                0xFF09 => {
                    if !state.buttons.is_empty() {
                        state.selected = (state.selected + 1) % state.buttons.len();
                    }
                }
                0xFF1B => {
                    state.result = 0;
                    close(&mut state);
                }
                0xFF0D | 0xFF8D => {
                    let selected = state.selected;
                    activate(&mut state, selected);
                    if state.result >= 0 {
                        close(&mut state);
                    }
                }
                _ => {
                    let key = (buf[0] as char).to_ascii_lowercase();
                    if key == 'q' {
                        state.result = 0;
                        close(&mut state);
                    }
                }
            }
            draw(&state);
            true
        }
        _ => false,
    }
}

pub unsafe fn cleanup() {
    let mut state = DIALOG.lock().unwrap();
    if state.active {
        close(&mut state);
    }
    state.result = -1;
}

// ---------------------------------------------------------------- C ABI --

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_dialog_open(
    dpy: *mut c_void,
    root: c_ulong,
    screen_width: c_int,
    screen_height: c_int,
    title: *const c_char,
    message: *const c_char,
    kind: c_int,
) -> c_int {
    let title = util::cstr(title)
        .map(|b| String::from_utf8_lossy(b).into_owned())
        .unwrap_or_else(|| "XENUS".to_string());
    let message = util::cstr(message)
        .map(|b| String::from_utf8_lossy(b).into_owned())
        .unwrap_or_default();
    if open(dpy as *mut Display, root, screen_width, screen_height, &title, &message, kind) {
        1
    } else {
        0
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_dialog_event(event: *mut c_void) -> c_int {
    if handle_event(event) {
        1
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn xenus_desktop_dialog_active() -> c_int {
    if DIALOG.lock().map(|s| s.active).unwrap_or(false) {
        1
    } else {
        0
    }
}

/// Returns -1 when no result is pending, otherwise the selected action and
/// clears it.  Actions: 0 cancel, 1 confirm/log out, 2 restart session,
/// 3 shut down session.
#[no_mangle]
pub extern "C" fn xenus_desktop_dialog_take_result() -> c_int {
    let mut state = DIALOG.lock().unwrap();
    let result = state.result;
    state.result = -1;
    result
}

#[no_mangle]
pub unsafe extern "C" fn xenus_desktop_dialog_cleanup() {
    cleanup();
}
