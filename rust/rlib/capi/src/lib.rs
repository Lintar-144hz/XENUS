//! Stable C ABI for XENUS Rlib (Stage 7).
//!
//! The safe Rust core remains `#![forbid(unsafe_code)]`.  This crate isolates
//! all raw-pointer conversion in the small audited helpers at the top of this
//! file; every unsafe block has a `SAFETY:` comment.  No Rust panic may cross
//! the ABI: every exported function runs inside `catch_unwind`.
#![deny(unsafe_op_in_unsafe_fn)]

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ffi::{c_char, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;
use std::slice;

use xenus_rlib::client::{
    Client, ClientError, CreateWindowSpec, PropertyMode, Window, WindowAttributes,
    WindowConfig,
};
use xenus_rlib::protocol::reply::PropertyFormat;

#[allow(non_camel_case_types)]
type xr_window_t = u64;
#[allow(non_camel_case_types)]
type xr_gc_t = u64;
#[allow(non_camel_case_types)]
type xr_pixmap_t = u64;
#[allow(non_camel_case_types)]
type xr_font_t = u64;
use xenus_rlib::connection::{ConnectionError, Display};
use xenus_rlib::error::ServerError;
use xenus_rlib::events::QueuedEvent;
use xenus_rlib::extensions::XkbSupport;
use xenus_rlib::graphics::{
    Arc, CoordMode, Drawable, Font, GcFunction, GcValues, GraphicsContext, Image, ImageFormat,
    LineStyle, CapStyle, JoinStyle, FillStyle, FillRule, SubwindowMode, ArcMode, Pixmap, Point,
    PolyShape, Rectangle, Segment, ShapeKind, ShapeOp, ShapeOrdering,
};
use xenus_rlib::input::{FocusTarget, Keycode, RevertTo};
use xenus_rlib::resource::ResourceId;
use xenus_rlib::protocol::event::{ClientMessageData, Event, MappingRequest};
use xenus_rlib::protocol::reply::{QueryFontReply, WindowClass};

pub const XR_OK: i32 = 0;
pub const XR_ERR_ARG: i32 = -1;
pub const XR_ERR_DISPLAY: i32 = -2;
pub const XR_ERR_CONNECTION: i32 = -3;
pub const XR_ERR_PROTOCOL: i32 = -4;
pub const XR_ERR_RESOURCE: i32 = -5;
pub const XR_ERR_UNSUPPORTED: i32 = -6;
pub const XR_ERR_QUEUE: i32 = -7;
pub const XR_ERR_BUFFER: i32 = -8;
pub const XR_ERR_INTERNAL: i32 = -9;
pub const XR_ERR_TIMEOUT: i32 = -10;
pub const XR_ERR_CLOSED: i32 = -11;

type FfiResult<T> = Result<T, (i32, String)>;

fn arg_err(msg: impl Into<String>) -> (i32, String) {
    (XR_ERR_ARG, msg.into())
}

thread_local! {
    static LAST_ERROR: RefCell<CString> = RefCell::new(CString::new("").unwrap_or_default());
}

fn set_error(msg: &str) {
    let clean: String = msg.chars().map(|c| if c == '\0' { ' ' } else { c }).collect();
    LAST_ERROR.with(|slot| {
        *slot.borrow_mut() = CString::new(clean).unwrap_or_default();
    });
}

fn map_client_error(err: ClientError) -> (i32, String) {
    let message = err.to_string();
    let code = match &err {
        ClientError::Display(_) => XR_ERR_DISPLAY,
        ClientError::Connection(inner) => match inner {
            ConnectionError::Display(_) | ConnectionError::Auth(_) | ConnectionError::Connect { .. } => {
                XR_ERR_DISPLAY
            }
            ConnectionError::Encode(_) | ConnectionError::InvalidRequest { .. } => XR_ERR_ARG,
            ConnectionError::Decode(_)
            | ConnectionError::Setup(_)
            | ConnectionError::Protocol { .. }
            | ConnectionError::Server(_)
            | ConnectionError::ServerPacketTooLarge { .. } => XR_ERR_PROTOCOL,
            ConnectionError::RequestTooLarge { .. } => XR_ERR_BUFFER,
            ConnectionError::QueueLimitExceeded => XR_ERR_QUEUE,
            ConnectionError::Timeout { .. } => XR_ERR_TIMEOUT,
            ConnectionError::Closed { .. } => XR_ERR_CLOSED,
            ConnectionError::Io(_) | ConnectionError::WriteZero => XR_ERR_CONNECTION,
        },
        ClientError::Resource(_) => XR_ERR_RESOURCE,
        ClientError::Encode(_) => XR_ERR_ARG,
        ClientError::Decode(_) | ClientError::SequenceMismatch { .. } => XR_ERR_PROTOCOL,
        ClientError::EventQueue(_) => XR_ERR_QUEUE,
        ClientError::InvalidScreen { .. } => XR_ERR_DISPLAY,
        ClientError::PropertyTooLarge { .. } => XR_ERR_BUFFER,
        ClientError::PropertyInconsistent { .. } => XR_ERR_PROTOCOL,
        ClientError::Input(_) => XR_ERR_ARG,
        ClientError::Graphics(g) => match g {
            xenus_rlib::graphics::GraphicsError::ExtensionUnavailable { .. }
            | xenus_rlib::graphics::GraphicsError::UnsupportedExtensionVersion { .. }
            | xenus_rlib::graphics::GraphicsError::UnsupportedImageByteOrder => XR_ERR_UNSUPPORTED,
            _ => XR_ERR_ARG,
        },
    };
    (code, message)
}

fn client_err(err: ClientError) -> (i32, String) {
    map_client_error(err)
}

fn map_server_error(err: &ServerError) -> (i32, String) {
    (XR_ERR_PROTOCOL, format!("X11 server error: {err}"))
}

fn guard<F: FnOnce() -> FfiResult<()>>(f: F) -> i32 {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(())) => XR_OK,
        Ok(Err((code, msg))) => {
            set_error(&msg);
            code
        }
        Err(_) => {
            set_error("internal panic caught at C ABI boundary");
            XR_ERR_INTERNAL
        }
    }
}

fn guard_int<F: FnOnce() -> FfiResult<i32>>(f: F) -> i32 {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(value)) => value,
        Ok(Err((code, msg))) => {
            set_error(&msg);
            code
        }
        Err(_) => {
            set_error("internal panic caught at C ABI boundary");
            XR_ERR_INTERNAL
        }
    }
}

fn guard_ptr<T, F: FnOnce() -> FfiResult<*mut T>>(f: F) -> *mut T {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(value)) => value,
        Ok(Err((_, msg))) => {
            set_error(&msg);
            ptr::null_mut()
        }
        Err(_) => {
            set_error("internal panic caught at C ABI boundary");
            ptr::null_mut()
        }
    }
}

// ---------------------------------------------------------------------------
// Audited unsafe boundary: raw pointer conversion helpers only.
// ---------------------------------------------------------------------------

fn conn<'a>(ptr: *mut xr_connection) -> FfiResult<&'a mut xr_connection> {
    if ptr.is_null() {
        return Err(arg_err("null connection"));
    }
    // SAFETY: the C caller guarantees `ptr` is a live pointer returned by
    // xr_connection_open and not aliased by another active call.  Calls into
    // one connection are documented as single-threaded.
    Ok(unsafe { &mut *ptr })
}

fn read_out<T: Copy>(ptr: *const T, what: &str) -> FfiResult<T> {
    if ptr.is_null() {
        return Err(arg_err(format!("null {what} pointer")));
    }
    // SAFETY: checked non-null; C caller provides a readable T-sized object.
    Ok(unsafe { ptr.read() })
}

fn write_out<T>(ptr: *mut T, value: T, what: &str) -> FfiResult<()> {
    if ptr.is_null() {
        return Err(arg_err(format!("null {what} out-pointer")));
    }
    // SAFETY: checked non-null; C caller provides a writable T-sized object.
    unsafe {
        ptr.write(value);
    }
    Ok(())
}

fn c_name(ptr: *const c_char, what: &str) -> FfiResult<Vec<u8>> {
    if ptr.is_null() {
        return Err(arg_err(format!("null {what} string")));
    }
    // SAFETY: C caller provides a NUL-terminated string.
    let bytes = unsafe { CStr::from_ptr(ptr) }.to_bytes();
    Ok(bytes.to_vec())
}

fn raw_slice<'a, T>(ptr: *const T, len: usize, what: &str) -> FfiResult<&'a [T]> {
    if len == 0 {
        return Ok(&[]);
    }
    if ptr.is_null() {
        return Err(arg_err(format!("null {what} pointer with non-zero length")));
    }
    // SAFETY: non-null and caller guarantees `len` readable T elements.
    Ok(unsafe { slice::from_raw_parts(ptr, len) })
}

fn copy_to_caller(dst: *mut u8, capacity: usize, data: &[u8], what: &str) -> FfiResult<()> {
    if data.is_empty() {
        return Ok(());
    }
    if dst.is_null() || capacity < data.len() {
        return Err((XR_ERR_BUFFER, format!("{what} buffer too small")));
    }
    // SAFETY: destination is non-null and was checked to hold data.len() bytes.
    unsafe {
        ptr::copy_nonoverlapping(data.as_ptr(), dst, data.len());
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Handle registry and connection wrapper.
// ---------------------------------------------------------------------------

struct CConnection {
    client: Client,
    connection_tag: u32,
    next_handle: u64,
    windows: HashMap<u64, Window>,
    borrowed_windows: HashSet<u64>,
    window_tokens: HashMap<u32, u64>,
    gcs: HashMap<u64, GraphicsContext>,
    pixmaps: HashMap<u64, Pixmap>,
    fonts: HashMap<u64, Font>,
    font_metrics: HashMap<u64, QueryFontReply>,
    cursors: HashMap<u64, ResourceId>,
    event_data: Vec<u8>,
    last_event_raw: Vec<u8>,
}

#[allow(non_camel_case_types)]
pub struct xr_connection {
    inner: CConnection,
}

impl CConnection {
    fn new(client: Client) -> Self {
        let connection_tag = (client.connection_id().get() as u32).max(1);
        Self {
            client,
            connection_tag,
            next_handle: 0,
            windows: HashMap::new(),
            borrowed_windows: HashSet::new(),
            window_tokens: HashMap::new(),
            gcs: HashMap::new(),
            pixmaps: HashMap::new(),
            fonts: HashMap::new(),
            font_metrics: HashMap::new(),
            cursors: HashMap::new(),
            event_data: Vec::new(),
            last_event_raw: Vec::new(),
        }
    }

    fn token(&mut self) -> u64 {
        loop {
            self.next_handle = self.next_handle.wrapping_add(1);
            let local = self.next_handle as u32;
            if local != 0 {
                return (u64::from(self.connection_tag) << 32) | u64::from(local);
            }
        }
    }

    fn window(&self, token: u64) -> FfiResult<Window> {
        self.windows
            .get(&token)
            .copied()
            .ok_or_else(|| (XR_ERR_RESOURCE, "invalid or stale window handle".to_string()))
    }

    fn gc(&self, token: u64) -> FfiResult<GraphicsContext> {
        self.gcs
            .get(&token)
            .copied()
            .ok_or_else(|| (XR_ERR_RESOURCE, "invalid or stale GC handle".to_string()))
    }

    fn pixmap(&self, token: u64) -> FfiResult<Pixmap> {
        self.pixmaps
            .get(&token)
            .copied()
            .ok_or_else(|| (XR_ERR_RESOURCE, "invalid or stale pixmap handle".to_string()))
    }

    fn font(&self, token: u64) -> FfiResult<Font> {
        self.fonts
            .get(&token)
            .copied()
            .ok_or_else(|| (XR_ERR_RESOURCE, "invalid or stale font handle".to_string()))
    }

    fn drawable(&self, d: xr_drawable_t) -> FfiResult<Drawable> {
        match d.kind {
            0 => Ok(Drawable::Root),
            1 => Ok(Drawable::Window(self.window(d.handle)?)),
            2 => Ok(Drawable::Pixmap(self.pixmap(d.handle)?)),
            _ => Err(arg_err("invalid drawable kind")),
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct xr_screen_info_t {
    pub root: u32,
    pub colormap: u32,
    pub root_visual: u32,
    pub white_pixel: u32,
    pub black_pixel: u32,
    pub width: u16,
    pub height: u16,
    pub width_mm: u16,
    pub height_mm: u16,
    pub root_depth: u8,
    pub min_keycode: u8,
    pub max_keycode: u8,
    pub image_byte_order: u8,
    pub bitmap_bit_order: u8,
    pub scanline_unit: u8,
    pub scanline_pad: u8,
    pub reserved: u8,
    pub resource_id_base: u32,
    pub resource_id_mask: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct xr_extension_info_t {
    pub present: u8,
    pub major_opcode: u8,
    pub first_event: u8,
    pub first_error: u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct xr_xkb_info_t {
    pub extension_present: u8,
    pub supported: u8,
    pub major: u16,
    pub minor: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct xr_server_error_t {
    pub resource_id: u32,
    pub sequence: u16,
    pub error_code: u8,
    pub major_opcode: u8,
    pub minor_opcode: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct xr_event_t {
    pub event_type: u32,
    pub window: u32,
    pub window_handle: u64,
    pub root: u32,
    pub send_event: u32,
    pub state: u32,
    pub time: u32,
    pub x: i32,
    pub y: i32,
    pub root_x: i32,
    pub root_y: i32,
    pub width: u32,
    pub height: u32,
    pub border_width: u32,
    pub keycode: u32,
    pub keysym: u32,
    pub button: u32,
    pub detail: u32,
    pub notify_type: u32,
    pub atom: u32,
    pub request: u32,
    pub first_keycode: u32,
    pub count: u32,
    pub override_redirect: u32,
    pub same_screen: u32,
    pub focus: u32,
    pub major_opcode: u32,
    pub minor_opcode: u32,
    pub data: [u64; 5],
    pub data_len: u32,
    pub payload: *const u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct xr_window_config_t {
    pub depth: u8,
    pub override_redirect: u8,
    pub has_override_redirect: u8,
    pub reserved: u8,
    pub x: i16,
    pub y: i16,
    pub width: u16,
    pub height: u16,
    pub border_width: u16,
    pub class_hint: u16,
    pub visual: u32,
    pub background_pixel: u32,
    pub event_mask: u32,
    pub has_background: u8,
    pub has_event_mask: u8,
    pub pad: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct xr_drawable_t {
    pub kind: u32,
    pub reserved: u32,
    pub handle: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct xr_gc_config_t {
    pub mask: u32,
    pub values: *const u32,
    pub value_count: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct xr_point_t {
    pub x: i16,
    pub y: i16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct xr_rectangle_t {
    pub x: i16,
    pub y: i16,
    pub width: u16,
    pub height: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct xr_segment_t {
    pub x1: i16,
    pub y1: i16,
    pub x2: i16,
    pub y2: i16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct xr_arc_t {
    pub x: i16,
    pub y: i16,
    pub width: u16,
    pub height: u16,
    pub angle1: i16,
    pub angle2: i16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct xr_rgb_t {
    pub red: u16,
    pub green: u16,
    pub blue: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct xr_font_info_t {
    pub ascent: i16,
    pub descent: i16,
    pub min_width: i16,
    pub max_width: i16,
    pub max_ascent: i16,
    pub max_descent: i16,
    pub min_char_or_byte2: u16,
    pub max_char_or_byte2: u16,
    pub default_char: u16,
    pub min_byte1: u8,
    pub max_byte1: u8,
    pub all_chars_exist: u8,
    pub draw_direction: u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct xr_shape_version_t {
    pub major: u16,
    pub minor: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct xr_shape_extents_t {
    pub bounding_shaped: u8,
    pub clip_shaped: u8,
    pub bounding: xr_rectangle_t,
    pub clip: xr_rectangle_t,
}

// ---------------------------------------------------------------------------
// Connection / extensions / errors
// ---------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn xr_abi_version() -> u32 {
    1
}

#[no_mangle]
pub extern "C" fn xr_last_error() -> *const c_char {
    LAST_ERROR.with(|slot| slot.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn xr_connection_open(display_name: *const c_char) -> *mut xr_connection {
    guard_ptr(|| {
        let display = if display_name.is_null() {
            Display::from_env().map_err(|e| (XR_ERR_DISPLAY, e.to_string()))?
        } else {
            let name = c_name(display_name, "display")?;
            let text = std::str::from_utf8(&name)
                .map_err(|_| arg_err("display name is not UTF-8"))?;
            Display::parse(text).map_err(|e| (XR_ERR_DISPLAY, e.to_string()))?
        };
        let client = Client::connect(&display).map_err(client_err)?;
        let conn = Box::new(xr_connection {
            inner: CConnection::new(client),
        });
        Ok(Box::into_raw(conn))
    })
}

#[no_mangle]
pub extern "C" fn xr_connection_close(conn_ptr: *mut xr_connection) {
    if conn_ptr.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: pointer came from Box::into_raw in xr_connection_open and
        // ownership is transferred back exactly once here.
        let mut boxed = unsafe { Box::from_raw(conn_ptr) };
        boxed.inner.client.invalidate_resources();
        boxed.inner.windows.clear();
        boxed.inner.borrowed_windows.clear();
        boxed.inner.window_tokens.clear();
        boxed.inner.gcs.clear();
        boxed.inner.pixmaps.clear();
        boxed.inner.fonts.clear();
        boxed.inner.font_metrics.clear();
        drop(boxed);
    }));
}

#[no_mangle]
pub extern "C" fn xr_connection_flush(conn_ptr: *mut xr_connection) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        c.inner.client.flush().map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_connection_sync(conn_ptr: *mut xr_connection) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        c.inner.client.sync().map(|_| ()).map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_connection_fd(conn_ptr: *mut xr_connection) -> i32 {
    match catch_unwind(AssertUnwindSafe(|| {
        if conn_ptr.is_null() {
            return -1;
        }
        // SAFETY: non-null pointer is a live connection supplied by the C
        // caller; this call only reads its descriptor.
        let c = unsafe { &*conn_ptr };
        c.inner.client.connection_fd()
    })) {
        Ok(fd) => fd,
        Err(_) => -1,
    }
}

#[no_mangle]
pub extern "C" fn xr_connection_id(conn_ptr: *mut xr_connection) -> u64 {
    match catch_unwind(AssertUnwindSafe(|| {
        if conn_ptr.is_null() {
            return 0;
        }
        // SAFETY: non-null pointer is a live connection supplied by the C
        // caller; this call only reads its identity.
        let c = unsafe { &*conn_ptr };
        c.inner.client.connection_id().get()
    })) {
        Ok(id) => id,
        Err(_) => 0,
    }
}

#[no_mangle]
pub extern "C" fn xr_connection_set_timeouts(
    conn_ptr: *mut xr_connection,
    read_timeout_ms: u32,
    write_timeout_ms: u32,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let read = (read_timeout_ms != 0).then(|| std::time::Duration::from_millis(u64::from(read_timeout_ms)));
        let write = (write_timeout_ms != 0).then(|| std::time::Duration::from_millis(u64::from(write_timeout_ms)));
        c.inner.client.set_read_timeout(read).map_err(client_err)?;
        c.inner.client.set_write_timeout(write).map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_connection_pending_events(conn_ptr: *mut xr_connection) -> u32 {
    match catch_unwind(AssertUnwindSafe(|| {
        if conn_ptr.is_null() {
            return 0;
        }
        // SAFETY: non-null live connection; this only reads queue metadata.
        let c = unsafe { &*conn_ptr };
        c.inner.client.event_queue().len() as u32
    })) {
        Ok(count) => count,
        Err(_) => 0,
    }
}


#[no_mangle]
pub extern "C" fn xr_get_screen_info(
    conn_ptr: *mut xr_connection,
    out_info: *mut xr_screen_info_t,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let setup = c.inner.client.setup();
        let screen = c.inner.client.screen_info();
        let info = xr_screen_info_t {
            root: screen.root,
            colormap: screen.colormap,
            root_visual: screen.root_visual,
            white_pixel: screen.white_pixel,
            black_pixel: screen.black_pixel,
            width: screen.width_pixels,
            height: screen.height_pixels,
            width_mm: screen.width_mm,
            height_mm: screen.height_mm,
            root_depth: screen.root_depth,
            min_keycode: setup.min_keycode,
            max_keycode: setup.max_keycode,
            image_byte_order: match setup.image_byte_order {
                xenus_rlib::connection::setup::ImageByteOrder::LsbFirst => 0,
                xenus_rlib::connection::setup::ImageByteOrder::MsbFirst => 1,
            },
            bitmap_bit_order: match setup.bitmap_bit_order {
                xenus_rlib::connection::setup::BitmapBitOrder::LeastSignificant => 0,
                xenus_rlib::connection::setup::BitmapBitOrder::MostSignificant => 1,
            },
            scanline_unit: setup.scanline_unit,
            scanline_pad: setup.scanline_pad,
            reserved: 0,
            resource_id_base: setup.resource_id_base,
            resource_id_mask: setup.resource_id_mask,
        };
        write_out(out_info, info, "screen info")
    })
}

#[no_mangle]
pub extern "C" fn xr_query_extension(
    conn_ptr: *mut xr_connection,
    name: *const c_char,
    out_info: *mut xr_extension_info_t,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let bytes = c_name(name, "extension name")?;
        let reply = c.inner.client.query_extension(&bytes).map_err(client_err)?;
        let info = xr_extension_info_t {
            present: u8::from(reply.present),
            major_opcode: reply.major_opcode,
            first_event: reply.first_event,
            first_error: reply.first_error,
        };
        write_out(out_info, info, "extension info")
    })
}

#[no_mangle]
pub extern "C" fn xr_query_xkb(
    conn_ptr: *mut xr_connection,
    out_info: *mut xr_xkb_info_t,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let result = c.inner.client.query_xkb_version().map_err(client_err)?;
        let info = match result {
            None => xr_xkb_info_t {
                extension_present: 0,
                supported: 0,
                major: 0,
                minor: 0,
            },
            Some(XkbSupport::Unsupported) => xr_xkb_info_t {
                extension_present: 1,
                supported: 0,
                major: 0,
                minor: 0,
            },
            Some(XkbSupport::Supported(v)) => xr_xkb_info_t {
                extension_present: 1,
                supported: 1,
                major: v.major,
                minor: v.minor,
            },
        };
        write_out(out_info, info, "XKB info")
    })
}

#[no_mangle]
pub extern "C" fn xr_take_error(
    conn_ptr: *mut xr_connection,
    out_error: *mut xr_server_error_t,
) -> i32 {
    guard_int(|| {
        let c = conn(conn_ptr)?;
        let Some(err) = c.inner.client.take_error() else {
            return Ok(0);
        };
        let out = xr_server_error_t {
            resource_id: err.resource_id,
            sequence: err.sequence,
            error_code: err.code.as_u8(),
            major_opcode: err.major_opcode,
            minor_opcode: err.minor_opcode,
        };
        write_out(out_error, out, "server error")?;
        Ok(1)
    })
}

fn map_mapping_request(request: MappingRequest) -> u32 {
    match request {
        MappingRequest::Modifier => 0,
        MappingRequest::Keyboard => 1,
        MappingRequest::Pointer => 2,
        MappingRequest::Unknown(v) => u32::from(v),
    }
}

fn copy_common(out: &mut xr_event_t, code: u32, send_event: bool) {
    out.event_type = code;
    out.send_event = u32::from(send_event);
}

fn next_queued_event(
    conn_ptr: *mut xr_connection,
    out_ptr: *mut xr_event_t,
    blocking: bool,
) -> FfiResult<i32> {
    let c = conn(conn_ptr)?;
    if out_ptr.is_null() {
        return Err(arg_err("null event out-pointer"));
    }
    let queued: Option<QueuedEvent> = if blocking {
        Some(c.inner.client.wait_event().map_err(client_err)?)
    } else {
        c.inner.client.poll_event().map_err(client_err)?
    };
    let Some(queued) = queued else {
        return Ok(0);
    };
    let raw = queued.raw().to_vec();
    c.inner.last_event_raw = raw.clone();
    let mut event = xr_event_t {
        event_type: 0,
        window: 0,
        window_handle: 0,
        root: 0,
        send_event: 0,
        state: 0,
        time: 0,
        x: 0,
        y: 0,
        root_x: 0,
        root_y: 0,
        width: 0,
        height: 0,
        border_width: 0,
        keycode: 0,
        keysym: 0,
        button: 0,
        detail: 0,
        notify_type: 0,
        atom: 0,
        request: 0,
        first_keycode: 0,
        count: 0,
        override_redirect: 0,
        same_screen: 0,
        focus: 0,
        major_opcode: 0,
        minor_opcode: 0,
        data: [0; 5],
        data_len: 0,
        payload: ptr::null(),
    };
    let mut keycode_for_lookup: Option<u8> = None;
    let decoded = queued.decode().map_err(|e| (XR_ERR_PROTOCOL, e.to_string()))?;
    match decoded {
        Event::KeyPress(ev) => {
            copy_common(&mut event, 2, ev.send_event);
            event.window = ev.event;
            event.root = ev.root;
            event.time = ev.time;
            event.state = u32::from(ev.state);
            event.x = i32::from(ev.event_x);
            event.y = i32::from(ev.event_y);
            event.root_x = i32::from(ev.root_x);
            event.root_y = i32::from(ev.root_y);
            event.keycode = u32::from(ev.detail);
            event.same_screen = u32::from(ev.same_screen);
            keycode_for_lookup = Some(ev.detail);
        }
        Event::KeyRelease(ev) => {
            copy_common(&mut event, 3, ev.send_event);
            event.window = ev.event;
            event.root = ev.root;
            event.time = ev.time;
            event.state = u32::from(ev.state);
            event.x = i32::from(ev.event_x);
            event.y = i32::from(ev.event_y);
            event.root_x = i32::from(ev.root_x);
            event.root_y = i32::from(ev.root_y);
            event.keycode = u32::from(ev.detail);
            event.same_screen = u32::from(ev.same_screen);
            keycode_for_lookup = Some(ev.detail);
        }
        Event::ButtonPress(ev) => {
            copy_common(&mut event, 4, ev.send_event);
            event.window = ev.event;
            event.root = ev.root;
            event.time = ev.time;
            event.state = u32::from(ev.state);
            event.x = i32::from(ev.event_x);
            event.y = i32::from(ev.event_y);
            event.root_x = i32::from(ev.root_x);
            event.root_y = i32::from(ev.root_y);
            event.button = u32::from(ev.detail);
            event.same_screen = u32::from(ev.same_screen);
        }
        Event::ButtonRelease(ev) => {
            copy_common(&mut event, 5, ev.send_event);
            event.window = ev.event;
            event.root = ev.root;
            event.time = ev.time;
            event.state = u32::from(ev.state);
            event.x = i32::from(ev.event_x);
            event.y = i32::from(ev.event_y);
            event.root_x = i32::from(ev.root_x);
            event.root_y = i32::from(ev.root_y);
            event.button = u32::from(ev.detail);
            event.same_screen = u32::from(ev.same_screen);
        }
        Event::MotionNotify(ev) => {
            copy_common(&mut event, 6, ev.send_event);
            event.window = ev.event;
            event.root = ev.root;
            event.time = ev.time;
            event.state = u32::from(ev.state);
            event.x = i32::from(ev.event_x);
            event.y = i32::from(ev.event_y);
            event.root_x = i32::from(ev.root_x);
            event.root_y = i32::from(ev.root_y);
            event.detail = u32::from(ev.detail);
            event.same_screen = u32::from(ev.same_screen);
        }
        Event::EnterNotify(ev) | Event::LeaveNotify(ev) => {
            let code = match decoded {
                Event::EnterNotify(_) => 7,
                _ => 8,
            };
            copy_common(&mut event, code, ev.send_event);
            event.window = ev.event;
            event.root = ev.root;
            event.time = ev.time;
            event.state = u32::from(ev.state);
            event.x = i32::from(ev.event_x);
            event.y = i32::from(ev.event_y);
            event.root_x = i32::from(ev.root_x);
            event.root_y = i32::from(ev.root_y);
            event.detail = ev.detail.raw() as u32;
            event.focus = u32::from(ev.focus);
            event.same_screen = u32::from(ev.same_screen);
        }
        Event::FocusIn(ev) | Event::FocusOut(ev) => {
            let code = match decoded {
                Event::FocusIn(_) => 9,
                _ => 10,
            };
            copy_common(&mut event, code, ev.send_event);
            event.window = ev.event;
            event.detail = ev.detail.raw() as u32;
            event.notify_type = ev.mode.raw() as u32;
        }
        Event::KeymapNotify(_) => {
            copy_common(&mut event, 11, false);
        }
        Event::Expose(ev) => {
            copy_common(&mut event, 12, ev.send_event);
            event.window = ev.window;
            event.x = i32::from(ev.x);
            event.y = i32::from(ev.y);
            event.width = u32::from(ev.width);
            event.height = u32::from(ev.height);
            event.count = u32::from(ev.count);
        }
        Event::GraphicsExpose(ev) => {
            copy_common(&mut event, 13, ev.send_event);
            event.window = ev.drawable;
            event.x = i32::from(ev.x);
            event.y = i32::from(ev.y);
            event.width = u32::from(ev.width);
            event.height = u32::from(ev.height);
            event.count = u32::from(ev.count);
            event.major_opcode = u32::from(ev.major_opcode);
            event.minor_opcode = u32::from(ev.minor_opcode);
        }
        Event::NoExpose(ev) => {
            copy_common(&mut event, 14, ev.send_event);
            event.window = ev.drawable;
            event.major_opcode = u32::from(ev.major_opcode);
            event.minor_opcode = u32::from(ev.minor_opcode);
        }
        Event::VisibilityNotify(ev) => {
            copy_common(&mut event, 15, ev.send_event);
            event.window = ev.window;
            event.state = ev.state.raw() as u32;
        }
        Event::CreateNotify(ev) => {
            copy_common(&mut event, 16, ev.send_event);
            event.window = ev.window;
            event.x = i32::from(ev.x);
            event.y = i32::from(ev.y);
            event.width = u32::from(ev.width);
            event.height = u32::from(ev.height);
            event.border_width = u32::from(ev.border_width);
            event.override_redirect = u32::from(ev.override_redirect);
        }
        Event::DestroyNotify(ev) => {
            copy_common(&mut event, 17, ev.send_event);
            event.window = ev.window;
        }
        Event::UnmapNotify(ev) => {
            copy_common(&mut event, 18, ev.send_event);
            event.window = ev.window;
            event.detail = u32::from(ev.from_configure);
        }
        Event::MapNotify(ev) => {
            copy_common(&mut event, 19, ev.send_event);
            event.window = ev.window;
            event.override_redirect = u32::from(ev.override_redirect);
        }
        Event::MapRequest(ev) => {
            copy_common(&mut event, 20, ev.send_event);
            event.window = ev.window;
        }
        Event::ReparentNotify(ev) => {
            copy_common(&mut event, 21, ev.send_event);
            event.window = ev.window;
            event.root = ev.parent;
            event.x = i32::from(ev.x);
            event.y = i32::from(ev.y);
            event.override_redirect = u32::from(ev.override_redirect);
        }
        Event::ConfigureNotify(ev) => {
            copy_common(&mut event, 22, ev.send_event);
            event.window = ev.window;
            event.x = i32::from(ev.x);
            event.y = i32::from(ev.y);
            event.width = u32::from(ev.width);
            event.height = u32::from(ev.height);
            event.border_width = u32::from(ev.border_width);
            event.override_redirect = u32::from(ev.override_redirect);
        }
        Event::ConfigureRequest(ev) => {
            copy_common(&mut event, 23, ev.send_event);
            event.window = ev.window;
            event.x = i32::from(ev.x);
            event.y = i32::from(ev.y);
            event.width = u32::from(ev.width);
            event.height = u32::from(ev.height);
            event.border_width = u32::from(ev.border_width);
            event.detail = u32::from(ev.value_mask);
            event.request = ev.stack_mode.raw() as u32;
        }
        Event::GravityNotify(ev) => {
            copy_common(&mut event, 24, ev.send_event);
            event.window = ev.window;
            event.x = i32::from(ev.x);
            event.y = i32::from(ev.y);
        }
        Event::ResizeRequest(ev) => {
            copy_common(&mut event, 25, ev.send_event);
            event.window = ev.window;
            event.width = u32::from(ev.width);
            event.height = u32::from(ev.height);
        }
        Event::CirculateNotify(ev) => {
            copy_common(&mut event, 26, ev.send_event);
            event.window = ev.window;
            event.detail = ev.place.raw() as u32;
        }
        Event::CirculateRequest(ev) => {
            copy_common(&mut event, 27, ev.send_event);
            event.window = ev.window;
            event.detail = ev.place.raw() as u32;
        }
        Event::PropertyNotify(ev) => {
            copy_common(&mut event, 28, ev.send_event);
            event.window = ev.window;
            event.atom = ev.atom;
            event.time = ev.time;
            event.state = ev.state.raw() as u32;
        }
        Event::SelectionClear(ev) => {
            copy_common(&mut event, 29, ev.send_event);
            event.window = ev.owner;
            event.time = ev.time;
            event.atom = ev.selection;
        }
        Event::SelectionRequest(ev) => {
            copy_common(&mut event, 30, ev.send_event);
            event.window = ev.owner;
            event.time = ev.time;
            event.atom = ev.selection;
            event.data[0] = u64::from(ev.requestor);
            event.data[1] = u64::from(ev.target);
            event.data[2] = u64::from(ev.property);
        }
        Event::SelectionNotify(ev) => {
            copy_common(&mut event, 31, ev.send_event);
            event.window = ev.requestor;
            event.time = ev.time;
            event.atom = ev.selection;
            event.data[0] = u64::from(ev.target);
            event.data[1] = u64::from(ev.property);
        }
        Event::ColormapNotify(ev) => {
            copy_common(&mut event, 32, ev.send_event);
            event.window = ev.window;
            event.atom = ev.colormap;
            event.detail = u32::from(ev.new);
            event.state = ev.state.raw() as u32;
        }
        Event::ClientMessage(ev) => {
            copy_common(&mut event, 33, ev.send_event);
            event.window = ev.window;
            event.atom = ev.message_type;
            match ev.data {
                ClientMessageData::Bytes(bytes) => {
                    for (i, chunk) in bytes.chunks_exact(4).enumerate() {
                        event.data[i] = u64::from(u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
                    }
                }
                ClientMessageData::Shorts(shorts) => {
                    for (i, chunk) in shorts.chunks_exact(2).enumerate() {
                        event.data[i] = u64::from(chunk[0]) | (u64::from(chunk[1]) << 16);
                    }
                }
                ClientMessageData::Longs(longs) => {
                    for (i, value) in longs.iter().enumerate() {
                        event.data[i] = u64::from(*value);
                    }
                }
            }
        }
        Event::MappingNotify(ev) => {
            copy_common(&mut event, 34, ev.send_event);
            event.request = map_mapping_request(ev.request);
            event.first_keycode = u32::from(ev.first_keycode);
            event.count = u32::from(ev.count);
        }
        Event::Generic(ev) => {
            copy_common(&mut event, 35, ev.send_event);
            event.detail = u32::from(ev.extension);
            event.notify_type = u32::from(ev.event_type);
        }
        Event::Unknown { code, send_event } => {
            copy_common(&mut event, u32::from(code), send_event);
        }
    }
    if let Some(keycode) = keycode_for_lookup {
        let mapping_present = c.inner.client.input_state().keyboard_mapping().is_some();
        if !mapping_present {
            let setup = c.inner.client.setup();
            let count = setup
                .max_keycode
                .saturating_sub(setup.min_keycode)
                .saturating_add(1);
            if count > 0 {
                let _ = c.inner.client.get_keyboard_mapping(
                    Keycode(setup.min_keycode),
                    count,
                );
            }
        }
        if let Some(mapping) = c.inner.client.input_state().keyboard_mapping() {
            if let Some(keysyms) = mapping.keysyms_for(Keycode(keycode)) {
                let column0 = keysyms.first().map(|k| k.0).unwrap_or(0);
                event.keysym = column0;
            }
        }
    }
    if event.window != 0 {
        if let Some(token) = c.inner.window_tokens.get(&event.window) {
            event.window_handle = *token;
        }
    }
    if matches!(decoded, Event::Generic(_) | Event::Unknown { .. }) {
        c.inner.event_data = raw;
        event.payload = c.inner.event_data.as_ptr();
        event.data_len = c.inner.event_data.len() as u32;
    }
    write_out(out_ptr, event, "event")?;
    Ok(1)
}

#[no_mangle]
pub extern "C" fn xr_poll_event(conn_ptr: *mut xr_connection, out_event: *mut xr_event_t) -> i32 {
    guard_int(|| next_queued_event(conn_ptr, out_event, false))
}

#[no_mangle]
pub extern "C" fn xr_wait_event(conn_ptr: *mut xr_connection, out_event: *mut xr_event_t) -> i32 {
    guard_int(|| next_queued_event(conn_ptr, out_event, true))
}

// ---------------------------------------------------------------------------
// Windows and input
// ---------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn xr_window_create(
    conn_ptr: *mut xr_connection,
    cfg_ptr: *const xr_window_config_t,
    out_window: *mut xr_window_t,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let cfg = read_out(cfg_ptr, "window config")?;
        if cfg.width == 0 || cfg.height == 0 {
            return Err(arg_err("window width and height must be non-zero"));
        }
        let mut attributes = WindowAttributes::default();
        if cfg.has_background != 0 {
            attributes.background_pixel = Some(cfg.background_pixel);
        }
        if cfg.has_event_mask != 0 {
            attributes.event_mask = Some(cfg.event_mask);
        }
        if cfg.has_override_redirect != 0 {
            attributes.override_redirect = Some(cfg.override_redirect != 0);
        }
        let spec = CreateWindowSpec {
            depth: cfg.depth,
            x: cfg.x,
            y: cfg.y,
            width: cfg.width,
            height: cfg.height,
            border_width: cfg.border_width,
            class: cfg.class_hint,
            visual: cfg.visual,
            attributes,
        };
        let root = c.inner.client.root();
        let window = c.inner.client.create_window(root, &spec).map_err(client_err)?;
        let token = c.inner.token();
        c.inner.windows.insert(token, window);
        c.inner.window_tokens.insert(window.raw(), token);
        write_out(out_window, token, "window handle")
    })
}

#[no_mangle]
pub extern "C" fn xr_window_destroy(conn_ptr: *mut xr_connection, window: xr_window_t) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        if c.inner.borrowed_windows.contains(&window) {
            return Err((
                XR_ERR_RESOURCE,
                "borrowed foreign window must not be destroyed by this connection".to_string(),
            ));
        }
        let raw = w.raw();
        c.inner.client.destroy_window(w).map_err(client_err)?;
        c.inner.windows.remove(&window);
        c.inner.window_tokens.remove(&raw);
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn xr_window_borrow(
    conn_ptr: *mut xr_connection,
    raw_xid: u32,
    out_window: *mut xr_window_t,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        if raw_xid == 0 {
            return Err(arg_err("foreign window XID must be non-zero"));
        }
        if let Some(existing) = c.inner.window_tokens.get(&raw_xid).copied() {
            if c.inner.borrowed_windows.contains(&existing) {
                return write_out(out_window, existing, "window handle");
            }
            return Err((
                XR_ERR_RESOURCE,
                "window XID is already owned by this connection".to_string(),
            ));
        }
        let window = c.inner.client.borrow_window(raw_xid).map_err(client_err)?;
        let token = c.inner.token();
        c.inner.windows.insert(token, window);
        c.inner.borrowed_windows.insert(token);
        c.inner.window_tokens.insert(raw_xid, token);
        write_out(out_window, token, "window handle")
    })
}

#[no_mangle]
pub extern "C" fn xr_window_forget(conn_ptr: *mut xr_connection, window: xr_window_t) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        if !c.inner.borrowed_windows.contains(&window) {
            return Err((
                XR_ERR_RESOURCE,
                "owned window must be destroyed, not forgotten".to_string(),
            ));
        }
        let raw = w.raw();
        c.inner.client.forget_window(w).map_err(client_err)?;
        c.inner.borrowed_windows.remove(&window);
        c.inner.windows.remove(&window);
        c.inner.window_tokens.remove(&raw);
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn xr_window_is_owned(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
) -> i32 {
    guard_int(|| {
        let c = conn(conn_ptr)?;
        let _ = c.inner.window(window)?;
        Ok(i32::from(!c.inner.borrowed_windows.contains(&window)))
    })
}

#[no_mangle]
pub extern "C" fn xr_window_map(conn_ptr: *mut xr_connection, window: xr_window_t) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        c.inner.client.map_window(w).map(|_| ()).map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_window_unmap(conn_ptr: *mut xr_connection, window: xr_window_t) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        c.inner.client.unmap_window(w).map(|_| ()).map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_window_raise(conn_ptr: *mut xr_connection, window: xr_window_t) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        c.inner.client.raise_window(w).map(|_| ()).map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_window_configure(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    has_x: i32,
    x: i16,
    has_y: i32,
    y: i16,
    has_width: i32,
    width: u16,
    has_height: i32,
    height: u16,
    has_border: i32,
    border: u16,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        if (has_width != 0 && width == 0) || (has_height != 0 && height == 0) {
            return Err(arg_err("window dimensions must be non-zero"));
        }
        let config = WindowConfig {
            x: (has_x != 0).then_some(x),
            y: (has_y != 0).then_some(y),
            width: (has_width != 0).then_some(width),
            height: (has_height != 0).then_some(height),
            border_width: (has_border != 0).then_some(border),
            sibling: None,
            stack_mode: None,
        };
        c.inner
            .client
            .configure_window(w, &config)
            .map(|_| ())
            .map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_window_set_background(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    pixel: u32,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        c.inner
            .client
            .change_window_attributes(
                w,
                &WindowAttributes {
                    background_pixel: Some(pixel),
                    ..WindowAttributes::default()
                },
            )
            .map_err(client_err)?;
        c.inner
            .client
            .clear_area(w, false, 0, 0, 0, 0)
            .map(|_| ())
            .map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_window_clear(conn_ptr: *mut xr_connection, window: xr_window_t) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        c.inner
            .client
            .clear_area(w, false, 0, 0, 0, 0)
            .map(|_| ())
            .map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_window_set_title(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    title: *const c_char,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        let bytes = c_name(title, "title")?;
        if bytes.len() > 65535 {
            return Err(arg_err("title is too long"));
        }
        c.inner
            .client
            .change_property(w, 39, 31, 8, &bytes, PropertyMode::Replace)
            .map(|_| ())
            .map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_window_set_wm_delete(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        let protocols = c.inner.client.intern_atom(b"WM_PROTOCOLS").map_err(client_err)?;
        let delete = c.inner.client.intern_atom(b"WM_DELETE_WINDOW").map_err(client_err)?;
        c.inner
            .client
            .change_property_u32(w, protocols, 4, &[delete], PropertyMode::Replace)
            .map(|_| ())
            .map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_window_get_geometry(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    out_x: *mut i16,
    out_y: *mut i16,
    out_width: *mut u16,
    out_height: *mut u16,
    out_border_width: *mut u16,
    out_depth: *mut u8,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        let reply = c.inner.client.get_geometry(w).map_err(client_err)?;
        write_out(out_x, reply.x, "geometry x")?;
        write_out(out_y, reply.y, "geometry y")?;
        write_out(out_width, reply.width, "geometry width")?;
        write_out(out_height, reply.height, "geometry height")?;
        write_out(out_border_width, reply.border_width, "geometry border")?;
        write_out(out_depth, reply.depth, "geometry depth")
    })
}

#[no_mangle]
pub extern "C" fn xr_window_get_attributes(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    out_event_mask: *mut u32,
    out_map_state: *mut u8,
    out_visual: *mut u32,
    out_class: *mut u8,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        let reply = c.inner.client.get_window_attributes(w).map_err(client_err)?;
        write_out(out_event_mask, reply.all_event_masks, "attribute event mask")?;
        let map_state = match reply.map_state {
            xenus_rlib::protocol::reply::MapState::Unmapped => 0,
            xenus_rlib::protocol::reply::MapState::Unviewable => 1,
            xenus_rlib::protocol::reply::MapState::Viewable => 2,
            xenus_rlib::protocol::reply::MapState::Unknown(v) => v,
        };
        write_out(out_map_state, map_state, "attribute map state")?;
        write_out(out_visual, reply.visual, "attribute visual")?;
        let class = match reply.class {
            WindowClass::CopyFromParent => 0,
            WindowClass::InputOutput => 1,
            WindowClass::InputOnly => 2,
            WindowClass::Unknown(v) => v.min(255) as u8,
        };
        write_out(out_class, class, "attribute class")
    })
}

#[no_mangle]
pub extern "C" fn xr_window_id(conn_ptr: *mut xr_connection, window: xr_window_t) -> u32 {
    match guard_int(|| {
        let c = conn(conn_ptr)?;
        Ok(c.inner.window(window)?.raw() as i32)
    }) {
        value if value < 0 => 0,
        value => value as u32,
    }
}

#[no_mangle]
pub extern "C" fn xr_window_set_input_focus(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    revert_to: u8,
    time: u32,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        let revert = match revert_to {
            0 => RevertTo::None,
            1 => RevertTo::PointerRoot,
            2 => RevertTo::Parent,
            _ => return Err(arg_err("invalid revert_to value")),
        };
        c.inner
            .client
            .set_input_focus(FocusTarget::Window(w.raw()), revert, time)
            .map(|_| ())
            .map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_window_get_input_focus(
    conn_ptr: *mut xr_connection,
    out_focus: *mut u32,
    out_revert_to: *mut u8,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let reply = c.inner.client.get_input_focus().map_err(client_err)?;
        write_out(out_focus, reply.focus, "input focus")?;
        write_out(out_revert_to, reply.revert_to, "input revert_to")
    })
}

#[no_mangle]
pub extern "C" fn xr_window_select_input(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    event_mask: u32,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        if event_mask & !0x01ff_ffff != 0 {
            return Err(arg_err("event mask contains unknown bits"));
        }
        c.inner
            .client
            .change_window_attributes(
                w,
                &WindowAttributes {
                    event_mask: Some(event_mask),
                    ..WindowAttributes::default()
                },
            )
            .map(|_| ())
            .map_err(client_err)
    })
}

// ---------------------------------------------------------------------------
// Properties
// ---------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn xr_atom_string() -> u32 {
    31
}

#[no_mangle]
pub extern "C" fn xr_atom_atom() -> u32 {
    4
}

#[no_mangle]
pub extern "C" fn xr_intern_atom(
    conn_ptr: *mut xr_connection,
    name: *const c_char,
    only_if_exists: i32,
    out_atom: *mut u32,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let bytes = c_name(name, "atom name")?;
        let atom = if only_if_exists != 0 {
            c.inner.client.find_atom(&bytes).map_err(client_err)?.unwrap_or(0)
        } else {
            c.inner.client.intern_atom(&bytes).map_err(client_err)?
        };
        write_out(out_atom, atom, "atom")
    })
}

#[no_mangle]
pub extern "C" fn xr_get_atom_name(
    conn_ptr: *mut xr_connection,
    atom: u32,
    buffer: *mut c_char,
    capacity: usize,
    out_len: *mut usize,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let name = c.inner.client.get_atom_name(atom).map_err(client_err)?;
        if name.len() + 1 > capacity || buffer.is_null() {
            return Err((XR_ERR_BUFFER, "atom name buffer too small".to_string()));
        }
        copy_to_caller(buffer as *mut u8, capacity, &name, "atom name")?;
        // SAFETY: capacity checked to be at least name.len()+1 and buffer non-null.
        unsafe {
            *buffer.add(name.len()) = 0;
        }
        write_out(out_len, name.len(), "atom name length")
    })
}

#[no_mangle]
pub extern "C" fn xr_change_property(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    property: u32,
    property_type: u32,
    format: u8,
    data: *const u8,
    data_len: usize,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        let bytes = raw_slice(data, data_len, "property data")?;
        if !matches!(format, 8 | 16 | 32) {
            return Err(arg_err("property format must be 8, 16, or 32"));
        }
        if format == 16 && data_len % 2 != 0 {
            return Err(arg_err("format-16 property data length must be even"));
        }
        if format == 32 && data_len % 4 != 0 {
            return Err(arg_err("format-32 property data length must be multiple of 4"));
        }
        c.inner
            .client
            .change_property(w, property, property_type, format, bytes, PropertyMode::Replace)
            .map(|_| ())
            .map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_change_property_u32(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    property: u32,
    property_type: u32,
    values: *const u32,
    count: usize,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        let values = raw_slice(values, count, "property values")?;
        c.inner
            .client
            .change_property_u32(w, property, property_type, values, PropertyMode::Replace)
            .map(|_| ())
            .map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_delete_property(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    property: u32,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        c.inner
            .client
            .delete_property(w, property)
            .map(|_| ())
            .map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_get_property(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    property: u32,
    property_type: u32,
    out_type: *mut u32,
    out_format: *mut u8,
    buffer: *mut u8,
    capacity: usize,
    out_len: *mut usize,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        let value = c
            .inner
            .client
            .get_property_all(w, property, property_type, capacity)
            .map_err(client_err)?;
        let format = match value.format {
            PropertyFormat::None => 0,
            PropertyFormat::Bytes => 8,
            PropertyFormat::Words => 16,
            PropertyFormat::Longs => 32,
        };
        write_out(out_type, value.property_type, "property type")?;
        write_out(out_format, format, "property format")?;
        copy_to_caller(buffer, capacity, &value.data, "property data")?;
        write_out(out_len, value.data.len(), "property length")
    })
}

// ---------------------------------------------------------------------------
// Graphics
// ---------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn xr_drawable_root() -> xr_drawable_t {
    xr_drawable_t {
        kind: 0,
        reserved: 0,
        handle: 0,
    }
}

#[no_mangle]
pub extern "C" fn xr_drawable_window(window: xr_window_t) -> xr_drawable_t {
    xr_drawable_t {
        kind: 1,
        reserved: 0,
        handle: window,
    }
}

#[no_mangle]
pub extern "C" fn xr_drawable_pixmap(pixmap: xr_pixmap_t) -> xr_drawable_t {
    xr_drawable_t {
        kind: 2,
        reserved: 0,
        handle: pixmap,
    }
}

fn parse_enum<T>(field: &'static str, value: u32, f: fn(u8) -> Option<T>) -> FfiResult<T> {
    let raw = u8::try_from(value).map_err(|_| arg_err(format!("{field} out of range")))?;
    f(raw).ok_or_else(|| arg_err(format!("invalid {field} value {value}")))
}

fn gc_values_from_config(cfg: &xr_gc_config_t) -> FfiResult<GcValues> {
    if cfg.mask & !0x007f_ffff != 0 {
        return Err(arg_err("GC mask contains unknown bits"));
    }
    let expected = cfg.mask.count_ones() as usize;
    if cfg.value_count != expected {
        return Err(arg_err("GC value count does not match mask bit count"));
    }
    let values = raw_slice(cfg.values, cfg.value_count, "GC values")?;
    let mut out = GcValues::default();
    let mut index = 0usize;
    macro_rules! next_value {
        () => {{
            let v = *values
                .get(index)
                .ok_or_else(|| arg_err("GC value list truncated"))?;
            index += 1;
            v
        }};
    }
    if cfg.mask & (1 << 0) != 0 {
        out.function = Some(parse_enum("GC function", next_value!(), |v| match GcFunction::from_raw(v) {
            Some(_) => GcFunction::from_raw(v),
            None => None,
        })?);
    }
    if cfg.mask & (1 << 1) != 0 {
        out.plane_mask = Some(next_value!());
    }
    if cfg.mask & (1 << 2) != 0 {
        out.foreground = Some(next_value!());
    }
    if cfg.mask & (1 << 3) != 0 {
        out.background = Some(next_value!());
    }
    if cfg.mask & (1 << 4) != 0 {
        let v = next_value!();
        if v > u32::from(u16::MAX) {
            return Err(arg_err("GC line_width out of range"));
        }
        out.line_width = Some(v as u16);
    }
    if cfg.mask & (1 << 5) != 0 {
        out.line_style = Some(parse_enum("GC line_style", next_value!(), LineStyle::from_raw)?);
    }
    if cfg.mask & (1 << 6) != 0 {
        out.cap_style = Some(parse_enum("GC cap_style", next_value!(), CapStyle::from_raw)?);
    }
    if cfg.mask & (1 << 7) != 0 {
        out.join_style = Some(parse_enum("GC join_style", next_value!(), JoinStyle::from_raw)?);
    }
    if cfg.mask & (1 << 8) != 0 {
        out.fill_style = Some(parse_enum("GC fill_style", next_value!(), FillStyle::from_raw)?);
    }
    if cfg.mask & (1 << 9) != 0 {
        out.fill_rule = Some(parse_enum("GC fill_rule", next_value!(), FillRule::from_raw)?);
    }
    if cfg.mask & (1 << 10) != 0 {
        out.tile = Some(next_value!());
    }
    if cfg.mask & (1 << 11) != 0 {
        out.stipple = Some(next_value!());
    }
    if cfg.mask & (1 << 12) != 0 {
        out.tile_stipple_x_origin = Some(next_value!() as u16 as i16);
    }
    if cfg.mask & (1 << 13) != 0 {
        out.tile_stipple_y_origin = Some(next_value!() as u16 as i16);
    }
    if cfg.mask & (1 << 14) != 0 {
        out.font = Some(next_value!());
    }
    if cfg.mask & (1 << 15) != 0 {
        out.subwindow_mode =
            Some(parse_enum("GC subwindow_mode", next_value!(), SubwindowMode::from_raw)?);
    }
    if cfg.mask & (1 << 16) != 0 {
        let v = next_value!();
        if v > 1 {
            return Err(arg_err("GC graphics_exposures must be 0 or 1"));
        }
        out.graphics_exposures = Some(v != 0);
    }
    if cfg.mask & (1 << 17) != 0 {
        out.clip_x_origin = Some(next_value!() as u16 as i16);
    }
    if cfg.mask & (1 << 18) != 0 {
        out.clip_y_origin = Some(next_value!() as u16 as i16);
    }
    if cfg.mask & (1 << 19) != 0 {
        out.clip_mask = Some(next_value!());
    }
    if cfg.mask & (1 << 20) != 0 {
        let v = next_value!();
        if v > u32::from(u16::MAX) {
            return Err(arg_err("GC dash_offset out of range"));
        }
        out.dash_offset = Some(v as u16);
    }
    if cfg.mask & (1 << 21) != 0 {
        let v = next_value!();
        if v > u32::from(u8::MAX) {
            return Err(arg_err("GC dash_list out of range"));
        }
        out.dash_list = Some(v as u8);
    }
    if cfg.mask & (1 << 22) != 0 {
        out.arc_mode = Some(parse_enum("GC arc_mode", next_value!(), ArcMode::from_raw)?);
    }
    let _ = index;
    Ok(out)
}

#[no_mangle]
pub extern "C" fn xr_gc_create(
    conn_ptr: *mut xr_connection,
    drawable: xr_drawable_t,
    cfg_ptr: *const xr_gc_config_t,
    out_gc: *mut xr_gc_t,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let cfg = read_out(cfg_ptr, "GC config")?;
        let values = gc_values_from_config(&cfg)?;
        let drawable = c.inner.drawable(drawable)?;
        let gc = c.inner.client.create_gc(drawable, &values).map_err(client_err)?;
        let token = c.inner.token();
        c.inner.gcs.insert(token, gc);
        write_out(out_gc, token, "GC handle")
    })
}

#[no_mangle]
pub extern "C" fn xr_gc_change(
    conn_ptr: *mut xr_connection,
    gc: xr_gc_t,
    cfg_ptr: *const xr_gc_config_t,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let handle = c.inner.gc(gc)?;
        let cfg = read_out(cfg_ptr, "GC config")?;
        let values = gc_values_from_config(&cfg)?;
        c.inner
            .client
            .change_gc(handle, &values)
            .map(|_| ())
            .map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_gc_copy(
    conn_ptr: *mut xr_connection,
    src: xr_gc_t,
    dst: xr_gc_t,
    components_mask: u32,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let src = c.inner.gc(src)?;
        let dst = c.inner.gc(dst)?;
        let mask = xenus_rlib::graphics::GcMask::from_bits(components_mask)
            .map_err(|e| (XR_ERR_ARG, e.to_string()))?;
        c.inner
            .client
            .copy_gc(src, dst, mask)
            .map(|_| ())
            .map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_gc_free(conn_ptr: *mut xr_connection, gc: xr_gc_t) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let handle = c.inner.gc(gc)?;
        c.inner.client.free_gc(handle).map_err(client_err)?;
        c.inner.gcs.remove(&gc);
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn xr_gc_set_foreground(
    conn_ptr: *mut xr_connection,
    gc: xr_gc_t,
    foreground: u32,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let handle = c.inner.gc(gc)?;
        let values = GcValues {
            foreground: Some(foreground),
            ..GcValues::default()
        };
        c.inner
            .client
            .change_gc(handle, &values)
            .map(|_| ())
            .map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_pixmap_create(
    conn_ptr: *mut xr_connection,
    drawable: xr_drawable_t,
    depth: u8,
    width: u16,
    height: u16,
    out_pixmap: *mut xr_pixmap_t,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let drawable = c.inner.drawable(drawable)?;
        let pixmap = c
            .inner
            .client
            .create_pixmap(drawable, depth, width, height)
            .map_err(client_err)?;
        let token = c.inner.token();
        c.inner.pixmaps.insert(token, pixmap);
        write_out(out_pixmap, token, "pixmap handle")
    })
}

#[no_mangle]
pub extern "C" fn xr_pixmap_free(conn_ptr: *mut xr_connection, pixmap: xr_pixmap_t) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let handle = c.inner.pixmap(pixmap)?;
        c.inner.client.free_pixmap(handle).map_err(client_err)?;
        c.inner.pixmaps.remove(&pixmap);
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn xr_put_image(
    conn_ptr: *mut xr_connection,
    drawable: xr_drawable_t,
    gc: xr_gc_t,
    format: u8,
    depth: u8,
    width: u16,
    height: u16,
    left_pad: u8,
    data: *const u8,
    data_len: usize,
    dst_x: i16,
    dst_y: i16,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let drawable = c.inner.drawable(drawable)?;
        let gc = c.inner.gc(gc)?;
        let format = ImageFormat::from_raw(format)
            .ok_or_else(|| arg_err("invalid image format"))?;
        let bytes = raw_slice(data, data_len, "image data")?;
        let image = Image::new(width, height, depth, format, left_pad, bytes.to_vec());
        c.inner
            .client
            .put_image(drawable, gc, &image, dst_x, dst_y)
            .map(|_| ())
            .map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_get_image(
    conn_ptr: *mut xr_connection,
    drawable: xr_drawable_t,
    format: u8,
    x: i16,
    y: i16,
    width: u16,
    height: u16,
    plane_mask: u32,
    out_depth: *mut u8,
    out_data: *mut u8,
    capacity: usize,
    out_len: *mut usize,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let drawable = c.inner.drawable(drawable)?;
        let format = ImageFormat::from_raw(format)
            .ok_or_else(|| arg_err("invalid image format"))?;
        let result = c
            .inner
            .client
            .get_image(drawable, format, x, y, width, height, plane_mask)
            .map_err(client_err)?;
        if result.image.data.len() > capacity {
            return Err((XR_ERR_BUFFER, "image output buffer too small".to_string()));
        }
        copy_to_caller(out_data, capacity, &result.image.data, "image data")?;
        write_out(out_depth, result.image.depth, "image depth")?;
        write_out(out_len, result.image.data.len(), "image length")
    })
}

#[no_mangle]
pub extern "C" fn xr_fill_rectangle(
    conn_ptr: *mut xr_connection,
    drawable: xr_drawable_t,
    gc: xr_gc_t,
    x: i16,
    y: i16,
    width: u16,
    height: u16,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let drawable = c.inner.drawable(drawable)?;
        let gc = c.inner.gc(gc)?;
        let rect = [Rectangle { x, y, width, height }];
        c.inner
            .client
            .poly_fill_rectangle(drawable, gc, &rect)
            .map(|_| ())
            .map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_draw_line(
    conn_ptr: *mut xr_connection,
    drawable: xr_drawable_t,
    gc: xr_gc_t,
    x1: i16,
    y1: i16,
    x2: i16,
    y2: i16,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let drawable = c.inner.drawable(drawable)?;
        let gc = c.inner.gc(gc)?;
        let points = [Point { x: x1, y: y1 }, Point { x: x2, y: y2 }];
        c.inner
            .client
            .poly_line(drawable, gc, CoordMode::Origin, &points)
            .map(|_| ())
            .map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_poly_point(
    conn_ptr: *mut xr_connection,
    drawable: xr_drawable_t,
    gc: xr_gc_t,
    coord_mode: u8,
    points: *const xr_point_t,
    count: usize,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let drawable = c.inner.drawable(drawable)?;
        let gc = c.inner.gc(gc)?;
        let mode = CoordMode::from_raw(coord_mode).ok_or_else(|| arg_err("invalid coord_mode"))?;
        let src = raw_slice(points, count, "points")?;
        let pts: Vec<Point> = src.iter().map(|p| Point { x: p.x, y: p.y }).collect();
        c.inner
            .client
            .poly_point(drawable, gc, mode, &pts)
            .map(|_| ())
            .map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_poly_line(
    conn_ptr: *mut xr_connection,
    drawable: xr_drawable_t,
    gc: xr_gc_t,
    coord_mode: u8,
    points: *const xr_point_t,
    count: usize,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let drawable = c.inner.drawable(drawable)?;
        let gc = c.inner.gc(gc)?;
        let mode = CoordMode::from_raw(coord_mode).ok_or_else(|| arg_err("invalid coord_mode"))?;
        let src = raw_slice(points, count, "points")?;
        let pts: Vec<Point> = src.iter().map(|p| Point { x: p.x, y: p.y }).collect();
        c.inner
            .client
            .poly_line(drawable, gc, mode, &pts)
            .map(|_| ())
            .map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_poly_segment(
    conn_ptr: *mut xr_connection,
    drawable: xr_drawable_t,
    gc: xr_gc_t,
    segments: *const xr_segment_t,
    count: usize,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let drawable = c.inner.drawable(drawable)?;
        let gc = c.inner.gc(gc)?;
        let src = raw_slice(segments, count, "segments")?;
        let segs: Vec<Segment> = src
            .iter()
            .map(|s| Segment { x1: s.x1, y1: s.y1, x2: s.x2, y2: s.y2 })
            .collect();
        c.inner
            .client
            .poly_segment(drawable, gc, &segs)
            .map(|_| ())
            .map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_poly_rectangle(
    conn_ptr: *mut xr_connection,
    drawable: xr_drawable_t,
    gc: xr_gc_t,
    rects: *const xr_rectangle_t,
    count: usize,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let drawable = c.inner.drawable(drawable)?;
        let gc = c.inner.gc(gc)?;
        let src = raw_slice(rects, count, "rectangles")?;
        let out: Vec<Rectangle> = src
            .iter()
            .map(|r| Rectangle { x: r.x, y: r.y, width: r.width, height: r.height })
            .collect();
        c.inner
            .client
            .poly_rectangle(drawable, gc, &out)
            .map(|_| ())
            .map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_poly_fill_rectangle(
    conn_ptr: *mut xr_connection,
    drawable: xr_drawable_t,
    gc: xr_gc_t,
    rects: *const xr_rectangle_t,
    count: usize,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let drawable = c.inner.drawable(drawable)?;
        let gc = c.inner.gc(gc)?;
        let src = raw_slice(rects, count, "rectangles")?;
        let out: Vec<Rectangle> = src
            .iter()
            .map(|r| Rectangle { x: r.x, y: r.y, width: r.width, height: r.height })
            .collect();
        c.inner
            .client
            .poly_fill_rectangle(drawable, gc, &out)
            .map(|_| ())
            .map_err(client_err)
    })
}

fn convert_arcs(arcs: *const xr_arc_t, count: usize) -> FfiResult<Vec<Arc>> {
    let src = raw_slice(arcs, count, "arcs")?;
    Ok(src
        .iter()
        .map(|a| Arc {
            x: a.x,
            y: a.y,
            width: a.width,
            height: a.height,
            angle1: a.angle1,
            angle2: a.angle2,
        })
        .collect())
}

#[no_mangle]
pub extern "C" fn xr_poly_arc(
    conn_ptr: *mut xr_connection,
    drawable: xr_drawable_t,
    gc: xr_gc_t,
    arcs: *const xr_arc_t,
    count: usize,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let drawable = c.inner.drawable(drawable)?;
        let gc = c.inner.gc(gc)?;
        let arcs = convert_arcs(arcs, count)?;
        c.inner
            .client
            .poly_arc(drawable, gc, &arcs)
            .map(|_| ())
            .map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_poly_fill_arc(
    conn_ptr: *mut xr_connection,
    drawable: xr_drawable_t,
    gc: xr_gc_t,
    arcs: *const xr_arc_t,
    count: usize,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let drawable = c.inner.drawable(drawable)?;
        let gc = c.inner.gc(gc)?;
        let arcs = convert_arcs(arcs, count)?;
        c.inner
            .client
            .poly_fill_arc(drawable, gc, &arcs)
            .map(|_| ())
            .map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_fill_polygon(
    conn_ptr: *mut xr_connection,
    drawable: xr_drawable_t,
    gc: xr_gc_t,
    shape: u8,
    coord_mode: u8,
    points: *const xr_point_t,
    count: usize,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let drawable = c.inner.drawable(drawable)?;
        let gc = c.inner.gc(gc)?;
        let shape = PolyShape::from_raw(shape).ok_or_else(|| arg_err("invalid polygon shape"))?;
        let mode = CoordMode::from_raw(coord_mode).ok_or_else(|| arg_err("invalid coord_mode"))?;
        let src = raw_slice(points, count, "points")?;
        let pts: Vec<Point> = src.iter().map(|p| Point { x: p.x, y: p.y }).collect();
        c.inner
            .client
            .fill_poly(drawable, gc, shape, mode, &pts)
            .map(|_| ())
            .map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_copy_area(
    conn_ptr: *mut xr_connection,
    src: xr_drawable_t,
    dst: xr_drawable_t,
    gc: xr_gc_t,
    src_x: i16,
    src_y: i16,
    dst_x: i16,
    dst_y: i16,
    width: u16,
    height: u16,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let src = c.inner.drawable(src)?;
        let dst = c.inner.drawable(dst)?;
        let gc = c.inner.gc(gc)?;
        c.inner
            .client
            .copy_area(src, dst, gc, src_x, src_y, dst_x, dst_y, width, height)
            .map(|_| ())
            .map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_copy_plane(
    conn_ptr: *mut xr_connection,
    src: xr_drawable_t,
    dst: xr_drawable_t,
    gc: xr_gc_t,
    src_x: i16,
    src_y: i16,
    dst_x: i16,
    dst_y: i16,
    width: u16,
    height: u16,
    bit_plane: u32,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let src = c.inner.drawable(src)?;
        let dst = c.inner.drawable(dst)?;
        let gc = c.inner.gc(gc)?;
        c.inner
            .client
            .copy_plane(src, dst, gc, src_x, src_y, dst_x, dst_y, width, height, bit_plane)
            .map(|_| ())
            .map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_clear_area(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    exposures: i32,
    x: i16,
    y: i16,
    width: u16,
    height: u16,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        c.inner
            .client
            .clear_area(w, exposures != 0, x, y, width, height)
            .map(|_| ())
            .map_err(client_err)
    })
}

// ---------------------------------------------------------------------------
// Colors
// ---------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn xr_alloc_color(
    conn_ptr: *mut xr_connection,
    colormap: u32,
    red: u16,
    green: u16,
    blue: u16,
    out_red: *mut u16,
    out_green: *mut u16,
    out_blue: *mut u16,
    out_pixel: *mut u32,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let reply = c
            .inner
            .client
            .alloc_color(colormap, red, green, blue)
            .map_err(client_err)?;
        write_out(out_red, reply.red, "color red")?;
        write_out(out_green, reply.green, "color green")?;
        write_out(out_blue, reply.blue, "color blue")?;
        write_out(out_pixel, reply.pixel, "color pixel")
    })
}

#[no_mangle]
pub extern "C" fn xr_alloc_named_color(
    conn_ptr: *mut xr_connection,
    colormap: u32,
    name: *const c_char,
    out_pixel: *mut u32,
    out_exact: *mut xr_rgb_t,
    out_visual: *mut xr_rgb_t,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let name = c_name(name, "color name")?;
        let reply = c
            .inner
            .client
            .alloc_named_color(colormap, &name)
            .map_err(client_err)?;
        write_out(out_pixel, reply.pixel, "color pixel")?;
        write_out(
            out_exact,
            xr_rgb_t { red: reply.exact.red, green: reply.exact.green, blue: reply.exact.blue },
            "exact color",
        )?;
        write_out(
            out_visual,
            xr_rgb_t { red: reply.visual.red, green: reply.visual.green, blue: reply.visual.blue },
            "visual color",
        )
    })
}

#[no_mangle]
pub extern "C" fn xr_lookup_color(
    conn_ptr: *mut xr_connection,
    colormap: u32,
    name: *const c_char,
    out_exact: *mut xr_rgb_t,
    out_visual: *mut xr_rgb_t,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let name = c_name(name, "color name")?;
        let reply = c
            .inner
            .client
            .lookup_color(colormap, &name)
            .map_err(client_err)?;
        write_out(
            out_exact,
            xr_rgb_t { red: reply.exact.red, green: reply.exact.green, blue: reply.exact.blue },
            "exact color",
        )?;
        write_out(
            out_visual,
            xr_rgb_t { red: reply.visual.red, green: reply.visual.green, blue: reply.visual.blue },
            "visual color",
        )
    })
}

#[no_mangle]
pub extern "C" fn xr_query_colors(
    conn_ptr: *mut xr_connection,
    colormap: u32,
    pixels: *const u32,
    count: usize,
    out_colors: *mut xr_rgb_t,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let pixels = raw_slice(pixels, count, "pixels")?;
        let reply = c
            .inner
            .client
            .query_colors(colormap, pixels)
            .map_err(client_err)?;
        if out_colors.is_null() && !reply.colors.is_empty() {
            return Err(arg_err("null colors out-pointer"));
        }
        for (i, color) in reply.colors.iter().enumerate() {
            let out = xr_rgb_t { red: color.red, green: color.green, blue: color.blue };
            // SAFETY: checked non-null and caller provides reply.colors.len()
            // xr_rgb_t elements (one per requested pixel).
            unsafe {
                out_colors.add(i).write(out);
            }
        }
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn xr_free_colors(
    conn_ptr: *mut xr_connection,
    colormap: u32,
    plane_mask: u32,
    pixels: *const u32,
    count: usize,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let pixels = raw_slice(pixels, count, "pixels")?;
        c.inner
            .client
            .free_colors(colormap, plane_mask, pixels)
            .map(|_| ())
            .map_err(client_err)
    })
}

// ---------------------------------------------------------------------------
// Fonts and text
// ---------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn xr_font_open(
    conn_ptr: *mut xr_connection,
    name: *const c_char,
    out_font: *mut xr_font_t,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let name = c_name(name, "font name")?;
        let font = c.inner.client.open_font(&name).map_err(client_err)?;
        let token = c.inner.token();
        c.inner.fonts.insert(token, font);
        write_out(out_font, token, "font handle")
    })
}

#[no_mangle]
pub extern "C" fn xr_font_close(conn_ptr: *mut xr_connection, font: xr_font_t) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let handle = c.inner.font(font)?;
        c.inner.client.close_font(handle).map_err(client_err)?;
        c.inner.fonts.remove(&font);
        c.inner.font_metrics.remove(&font);
        Ok(())
    })
}

fn query_font_cached(conn: &mut CConnection, font_token: xr_font_t) -> FfiResult<QueryFontReply> {
    let handle = conn.font(font_token)?;
    if let Some(metrics) = conn.font_metrics.get(&font_token) {
        return Ok(metrics.clone());
    }
    let metrics = conn.client.query_font(handle).map_err(client_err)?;
    conn.font_metrics.insert(font_token, metrics.clone());
    Ok(metrics)
}

#[no_mangle]
pub extern "C" fn xr_font_query(
    conn_ptr: *mut xr_connection,
    font: xr_font_t,
    out_info: *mut xr_font_info_t,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let metrics = query_font_cached(&mut c.inner, font)?;
        let info = xr_font_info_t {
            ascent: metrics.font_ascent,
            descent: metrics.font_descent,
            min_width: metrics.min_bounds.character_width,
            max_width: metrics.max_bounds.character_width,
            max_ascent: metrics.max_bounds.ascent,
            max_descent: metrics.max_bounds.descent,
            min_char_or_byte2: metrics.min_char_or_byte2,
            max_char_or_byte2: metrics.max_char_or_byte2,
            default_char: metrics.default_char,
            min_byte1: metrics.min_byte1,
            max_byte1: metrics.max_byte1,
            all_chars_exist: u8::from(metrics.all_chars_exist),
            draw_direction: match metrics.draw_direction {
                xenus_rlib::protocol::reply::FontDrawDirection::LeftToRight => 0,
                xenus_rlib::protocol::reply::FontDrawDirection::RightToLeft => 1,
            },
        };
        write_out(out_info, info, "font info")
    })
}

fn char_width(metrics: &QueryFontReply, index: u16) -> i32 {
    let min = metrics.min_char_or_byte2;
    let max = metrics.max_char_or_byte2;
    if index >= min && index <= max {
        let offset = usize::from(index - min);
        if let Some(info) = metrics.char_infos.get(offset) {
            return i32::from(info.character_width);
        }
    }
    if metrics.default_char >= min && metrics.default_char <= max {
        let offset = usize::from(metrics.default_char - min);
        if let Some(info) = metrics.char_infos.get(offset) {
            return i32::from(info.character_width);
        }
    }
    i32::from(metrics.max_bounds.character_width)
}

#[no_mangle]
pub extern "C" fn xr_font_text_width8(
    conn_ptr: *mut xr_connection,
    font: xr_font_t,
    text: *const u8,
    len: usize,
    out_width: *mut i32,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let metrics = query_font_cached(&mut c.inner, font)?;
        let bytes = raw_slice(text, len, "text")?;
        let mut total: i64 = 0;
        for &b in bytes {
            total += i64::from(char_width(&metrics, u16::from(b)));
            if total > i64::from(i32::MAX) || total < i64::from(i32::MIN) {
                return Err((XR_ERR_ARG, "text width overflow".to_string()));
            }
        }
        write_out(out_width, total as i32, "text width")
    })
}

#[no_mangle]
pub extern "C" fn xr_image_text8(
    conn_ptr: *mut xr_connection,
    drawable: xr_drawable_t,
    gc: xr_gc_t,
    x: i16,
    y: i16,
    text: *const u8,
    len: usize,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let drawable = c.inner.drawable(drawable)?;
        let gc = c.inner.gc(gc)?;
        let bytes = raw_slice(text, len, "text")?;
        c.inner
            .client
            .image_text8(drawable, gc, x, y, bytes)
            .map(|_| ())
            .map_err(client_err)
    })
}

// ---------------------------------------------------------------------------
// SHAPE
// ---------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn xr_shape_query_version(
    conn_ptr: *mut xr_connection,
    out_present: *mut i32,
    out_version: *mut xr_shape_version_t,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        match c.inner.client.query_shape_version().map_err(client_err)? {
            None => {
                write_out(out_present, 0, "shape present")?;
                write_out(out_version, xr_shape_version_t { major: 0, minor: 0 }, "shape version")
            }
            Some(version) => {
                write_out(out_present, 1, "shape present")?;
                write_out(
                    out_version,
                    xr_shape_version_t {
                        major: version.major,
                        minor: version.minor,
                    },
                    "shape version",
                )
            }
        }
    })
}

fn shape_kind(value: u8) -> FfiResult<ShapeKind> {
    ShapeKind::from_raw(value).ok_or_else(|| arg_err("invalid SHAPE kind"))
}

fn shape_op(value: u8) -> FfiResult<ShapeOp> {
    ShapeOp::from_raw(value).ok_or_else(|| arg_err("invalid SHAPE opcode"))
}

#[no_mangle]
pub extern "C" fn xr_shape_rectangles(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    kind: u8,
    ordering: u8,
    opcode: u8,
    x_offset: i16,
    y_offset: i16,
    rects: *const xr_rectangle_t,
    count: usize,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        let kind = shape_kind(kind)?;
        let ordering = ShapeOrdering::from_raw(ordering)
            .ok_or_else(|| arg_err("invalid SHAPE ordering"))?;
        let op = shape_op(opcode)?;
        let src = raw_slice(rects, count, "SHAPE rectangles")?;
        let out: Vec<Rectangle> = src
            .iter()
            .map(|r| Rectangle { x: r.x, y: r.y, width: r.width, height: r.height })
            .collect();
        c.inner
            .client
            .shape_rectangles(w, kind, op, ordering, &out, x_offset, y_offset)
            .map(|_| ())
            .map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_shape_mask(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    kind: u8,
    x_offset: i16,
    y_offset: i16,
    opcode: u8,
    source: xr_pixmap_t,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        let kind = shape_kind(kind)?;
        let op = shape_op(opcode)?;
        let src = c.inner.pixmap(source)?;
        c.inner
            .client
            .shape_mask(w, kind, op, src, x_offset, y_offset)
            .map(|_| ())
            .map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_shape_combine(
    conn_ptr: *mut xr_connection,
    dst: xr_window_t,
    src: xr_window_t,
    kind: u8,
    x_offset: i16,
    y_offset: i16,
    opcode: u8,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let dst = c.inner.window(dst)?;
        let src = c.inner.window(src)?;
        let kind = shape_kind(kind)?;
        let op = shape_op(opcode)?;
        c.inner
            .client
            .shape_combine(dst, kind, op, src, kind, x_offset, y_offset)
            .map(|_| ())
            .map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_shape_offset(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    kind: u8,
    x_offset: i16,
    y_offset: i16,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        let kind = shape_kind(kind)?;
        c.inner
            .client
            .shape_offset(w, kind, x_offset, y_offset)
            .map(|_| ())
            .map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_shape_select_input(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    enable: i32,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        c.inner
            .client
            .shape_select_input(w, enable != 0)
            .map(|_| ())
            .map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_shape_query_extents(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    out_extents: *mut xr_shape_extents_t,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        let reply = c.inner.client.shape_query_extents(w).map_err(client_err)?;
        let extents = xr_shape_extents_t {
            bounding_shaped: u8::from(reply.bounding_shaped),
            clip_shaped: u8::from(reply.clip_shaped),
            bounding: xr_rectangle_t {
                x: reply.bounding.x,
                y: reply.bounding.y,
                width: reply.bounding.width,
                height: reply.bounding.height,
            },
            clip: xr_rectangle_t {
                x: reply.clip.x,
                y: reply.clip.y,
                width: reply.clip.width,
                height: reply.clip.height,
            },
        };
        write_out(out_extents, extents, "SHAPE extents")
    })
}

#[allow(dead_code)]
fn _map_server_error(err: &ServerError) -> (i32, String) {
    map_server_error(err)
}

// ---------------------------------------------------------------------------
// Extended window/WM/event/selection/input primitives (additive ABI)
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy)]
pub struct xr_window_create_full_t {
    pub parent: u64, /* 0 = root; otherwise xr_window_t */
    pub depth: u8,
    pub reserved: u8,
    pub class_hint: u16,
    pub x: i16,
    pub y: i16,
    pub width: u16,
    pub height: u16,
    pub border_width: u16,
    pub value_mask: u32,
    pub visual: u32,
    pub values: *const u32,
    pub value_count: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct xr_window_attrs_full_t {
    pub x: i16,
    pub y: i16,
    pub width: u16,
    pub height: u16,
    pub border_width: u16,
    pub depth: u8,
    pub map_state: u8,
    pub class_hint: u8,
    pub bit_gravity: u8,
    pub win_gravity: u8,
    pub backing_store: u8,
    pub override_redirect: u8,
    pub save_under: u8,
    pub map_installed: u8,
    pub reserved: u8,
    pub visual: u32,
    pub colormap: u32,
    pub all_event_masks: u32,
    pub your_event_mask: u32,
    pub do_not_propagate_mask: u16,
    pub backing_planes: u32,
    pub backing_pixel: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct xr_query_pointer_t {
    pub same_screen: u8,
    pub reserved: u8,
    pub mask: u16,
    pub root: u32,
    pub child: u32,
    pub root_x: i16,
    pub root_y: i16,
    pub win_x: i16,
    pub win_y: i16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct xr_event_ext_t {
    pub event_type: u32,
    pub window: u32,
    pub root: u32,
    pub parent: u32,
    pub above_sibling: u32,
    pub child: u32,
    pub x: i32,
    pub y: i32,
    pub root_x: i32,
    pub root_y: i32,
    pub width: u32,
    pub height: u32,
    pub border_width: u32,
    pub value_mask: u32,
    pub stack_mode: u32,
    pub state: u32,
    pub time: u32,
    pub detail: u32,
    pub mode: u32,
    pub focus: u32,
    pub same_screen: u32,
    pub override_redirect: u32,
    pub place: u32,
    pub keycode: u32,
    pub button: u32,
    pub atom: u32,
    pub request: u32,
    pub first_keycode: u32,
    pub count: u32,
}

fn parse_window_attrs(mask: u32, values: &[u32]) -> FfiResult<WindowAttributes> {
    if mask & !0x7fff != 0 {
        return Err(arg_err("window attribute mask contains unknown bits"));
    }
    if values.len() != mask.count_ones() as usize {
        return Err(arg_err("window attribute value count does not match mask"));
    }
    let mut out = WindowAttributes::default();
    let mut i = 0usize;
    macro_rules! next {
        () => {{
            let v = values[i];
            i += 1;
            v
        }};
    }
    macro_rules! bool_bit {
        ($bit:expr, $field:expr) => {
            if mask & (1 << $bit) != 0 {
                let v = next!();
                if v > 1 {
                    return Err(arg_err("boolean window attribute must be 0 or 1"));
                }
                $field = Some(v != 0);
            }
        };
    }
    if mask & (1 << 0) != 0 { out.background_pixmap = Some(next!()); }
    if mask & (1 << 1) != 0 { out.background_pixel = Some(next!()); }
    if mask & (1 << 2) != 0 { out.border_pixmap = Some(next!()); }
    if mask & (1 << 3) != 0 { out.border_pixel = Some(next!()); }
    if mask & (1 << 4) != 0 {
        let v = next!();
        if v > 15 { return Err(arg_err("bit_gravity out of range")); }
        out.bit_gravity = Some(v as u8);
    }
    if mask & (1 << 5) != 0 {
        let v = next!();
        if v > 10 { return Err(arg_err("win_gravity out of range")); }
        out.win_gravity = Some(v as u8);
    }
    if mask & (1 << 6) != 0 {
        let v = next!();
        if v > 2 { return Err(arg_err("backing_store out of range")); }
        out.backing_store = Some(v as u8);
    }
    if mask & (1 << 7) != 0 { out.backing_planes = Some(next!()); }
    if mask & (1 << 8) != 0 { out.backing_pixel = Some(next!()); }
    bool_bit!(9, out.override_redirect);
    bool_bit!(10, out.save_under);
    if mask & (1 << 11) != 0 { out.event_mask = Some(next!()); }
    if mask & (1 << 12) != 0 {
        let v = next!();
        if v > 0xffff { return Err(arg_err("do_not_propagate_mask out of range")); }
        out.do_not_propagate_mask = Some(v);
    }
    if mask & (1 << 13) != 0 { out.colormap = Some(next!()); }
    if mask & (1 << 14) != 0 { out.cursor = Some(next!()); }
    let _ = i;
    Ok(out)
}

#[no_mangle]
pub extern "C" fn xr_window_create_full(
    conn_ptr: *mut xr_connection,
    cfg_ptr: *const xr_window_create_full_t,
    out_window: *mut xr_window_t,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let cfg = read_out(cfg_ptr, "window create config")?;
        if cfg.width == 0 || cfg.height == 0 {
            return Err(arg_err("window width and height must be non-zero"));
        }
        let values = raw_slice(cfg.values, cfg.value_count, "window attribute values")?;
        let attributes = parse_window_attrs(cfg.value_mask, values)?;
        let parent_raw = if cfg.parent == 0 {
            c.inner.client.root()
        } else {
            c.inner.window(cfg.parent)?.raw()
        };
        let spec = CreateWindowSpec {
            depth: cfg.depth,
            x: cfg.x,
            y: cfg.y,
            width: cfg.width,
            height: cfg.height,
            border_width: cfg.border_width,
            class: cfg.class_hint,
            visual: cfg.visual,
            attributes,
        };
        let window = c.inner.client.create_window(parent_raw, &spec).map_err(client_err)?;
        let token = c.inner.token();
        c.inner.windows.insert(token, window);
        c.inner.window_tokens.insert(window.raw(), token);
        write_out(out_window, token, "window handle")
    })
}

#[no_mangle]
pub extern "C" fn xr_window_change_attributes(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    value_mask: u32,
    values: *const u32,
    value_count: usize,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        let values = raw_slice(values, value_count, "window attribute values")?;
        let attrs = parse_window_attrs(value_mask, values)?;
        c.inner.client.change_window_attributes(w, &attrs).map(|_| ()).map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_window_configure_full(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    value_mask: u32,
    values: *const u32,
    value_count: usize,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        if value_mask & !0x7f != 0 {
            return Err(arg_err("configure mask contains unknown bits"));
        }
        let values = raw_slice(values, value_count, "configure values")?;
        if values.len() != value_mask.count_ones() as usize {
            return Err(arg_err("configure value count does not match mask"));
        }
        let mut i = 0usize;
        macro_rules! next {
            () => {{ let v = values[i]; i += 1; v }};
        }
        let mut cfg = WindowConfig::default();
        if value_mask & (1 << 0) != 0 { cfg.x = Some(next!() as u16 as i16); }
        if value_mask & (1 << 1) != 0 { cfg.y = Some(next!() as u16 as i16); }
        if value_mask & (1 << 2) != 0 {
            let v = next!();
            if v == 0 || v > u32::from(u16::MAX) { return Err(arg_err("configure width out of range")); }
            cfg.width = Some(v as u16);
        }
        if value_mask & (1 << 3) != 0 {
            let v = next!();
            if v == 0 || v > u32::from(u16::MAX) { return Err(arg_err("configure height out of range")); }
            cfg.height = Some(v as u16);
        }
        if value_mask & (1 << 4) != 0 {
            let v = next!();
            if v > u32::from(u16::MAX) { return Err(arg_err("configure border width out of range")); }
            cfg.border_width = Some(v as u16);
        }
        if value_mask & (1 << 5) != 0 { cfg.sibling = Some(next!()); }
        if value_mask & (1 << 6) != 0 {
            let v = next!();
            if v > 4 { return Err(arg_err("configure stack mode out of range")); }
            cfg.stack_mode = Some(v as u8);
        }
        let _ = i;
        c.inner.client.configure_window(w, &cfg).map(|_| ()).map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_window_reparent(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    parent: xr_window_t,
    x: i16,
    y: i16,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        let p = c.inner.window(parent)?;
        c.inner.client.reparent_window(w, p, x, y).map(|_| ()).map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_window_query_tree(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    out_root: *mut u32,
    out_parent: *mut u32,
    children: *mut u32,
    capacity: usize,
    out_count: *mut usize,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        let reply = c.inner.client.query_tree(w).map_err(client_err)?;
        let mut raw_children = Vec::with_capacity(reply.children.len());
        for child in &reply.children {
            // Treat child XIDs as foreign windows: local token mapping is not needed
            // for raw XID query APIs.
            raw_children.push(*child);
        }
        if raw_children.len() > capacity {
            return Err((XR_ERR_BUFFER, "query tree child buffer too small".to_string()));
        }
        if !raw_children.is_empty() {
            if children.is_null() {
                return Err(arg_err("null query tree children pointer"));
            }
            // SAFETY: capacity checked >= len and pointer is non-null.
            unsafe { ptr::copy_nonoverlapping(raw_children.as_ptr(), children, raw_children.len()); }
        }
        write_out(out_root, reply.root, "query tree root")?;
        write_out(out_parent, reply.parent, "query tree parent")?;
        write_out(out_count, raw_children.len(), "query tree count")
    })
}

#[no_mangle]
pub extern "C" fn xr_window_translate_coordinates(
    conn_ptr: *mut xr_connection,
    src: xr_window_t,
    dst: xr_window_t,
    src_x: i16,
    src_y: i16,
    out_same_screen: *mut i32,
    out_child: *mut u32,
    out_dst_x: *mut i16,
    out_dst_y: *mut i16,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let s = c.inner.window(src)?;
        let d = c.inner.window(dst)?;
        let reply = c.inner.client.translate_coordinates(s, d, src_x, src_y).map_err(client_err)?;
        write_out(out_same_screen, i32::from(reply.same_screen), "translate same_screen")?;
        write_out(out_child, reply.child, "translate child")?;
        write_out(out_dst_x, reply.dst_x, "translate dst_x")?;
        write_out(out_dst_y, reply.dst_y, "translate dst_y")
    })
}

#[no_mangle]
pub extern "C" fn xr_window_query_pointer(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    out_ptr: *mut xr_query_pointer_t,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        let r = c.inner.client.query_pointer(w).map_err(client_err)?;
        write_out(out_ptr, xr_query_pointer_t {
            same_screen: u8::from(r.same_screen),
            reserved: 0,
            mask: r.mask,
            root: r.root,
            child: r.child,
            root_x: r.root_x,
            root_y: r.root_y,
            win_x: r.win_x,
            win_y: r.win_y,
        }, "query pointer")
    })
}

#[no_mangle]
pub extern "C" fn xr_window_get_attributes_full(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    out_attr: *mut xr_window_attrs_full_t,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        let geo = c.inner.client.get_geometry(w).map_err(client_err)?;
        let r = c.inner.client.get_window_attributes(w).map_err(client_err)?;
        let map_state = match r.map_state {
            xenus_rlib::protocol::reply::MapState::Unmapped => 0,
            xenus_rlib::protocol::reply::MapState::Unviewable => 1,
            xenus_rlib::protocol::reply::MapState::Viewable => 2,
            xenus_rlib::protocol::reply::MapState::Unknown(v) => v,
        };
        let class = match r.class {
            WindowClass::CopyFromParent => 0,
            WindowClass::InputOutput => 1,
            WindowClass::InputOnly => 2,
            WindowClass::Unknown(v) => v.min(255) as u8,
        };
        let attr = xr_window_attrs_full_t {
            x: geo.x, y: geo.y,
            width: geo.width, height: geo.height,
            border_width: geo.border_width,
            depth: geo.depth,
            map_state,
            class_hint: class,
            bit_gravity: r.bit_gravity,
            win_gravity: r.win_gravity,
            backing_store: match r.backing_store {
                xenus_rlib::protocol::reply::BackingStore::NotUseful => 0,
                xenus_rlib::protocol::reply::BackingStore::WhenMapped => 1,
                xenus_rlib::protocol::reply::BackingStore::Always => 2,
                xenus_rlib::protocol::reply::BackingStore::Unknown(v) => v,
            },
            override_redirect: u8::from(r.override_redirect),
            save_under: u8::from(r.save_under),
            map_installed: u8::from(r.map_installed),
            reserved: 0,
            visual: r.visual,
            colormap: r.colormap,
            all_event_masks: r.all_event_masks,
            your_event_mask: r.your_event_mask,
            do_not_propagate_mask: r.do_not_propagate_mask,
            backing_planes: r.backing_planes,
            backing_pixel: r.backing_pixel,
        };
        write_out(out_attr, attr, "window attributes")
    })
}

#[no_mangle]
pub extern "C" fn xr_send_event(
    conn_ptr: *mut xr_connection,
    destination: xr_window_t,
    propagate: i32,
    event_mask: u32,
    event: *const u8,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(destination)?;
        let bytes = raw_slice(event, 32, "event packet")?;
        let mut packet = [0u8; 32];
        packet.copy_from_slice(bytes);
        c.inner.client.send_event(w, propagate != 0, event_mask, &packet)
            .map(|_| ()).map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_event_extras(
    conn_ptr: *mut xr_connection,
    out_ext: *mut xr_event_ext_t,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        if c.inner.last_event_raw.len() != 32 {
            return Err(arg_err("no decoded event available"));
        }
        let raw = c.inner.last_event_raw.clone();
        let decoded = xenus_rlib::protocol::event::decode_event(&raw)
            .map_err(|e| (XR_ERR_PROTOCOL, e.to_string()))?;
        let mut ext = xr_event_ext_t {
            event_type: 0, window: 0, root: 0, parent: 0, above_sibling: 0, child: 0,
            x: 0, y: 0, root_x: 0, root_y: 0, width: 0, height: 0, border_width: 0,
            value_mask: 0, stack_mode: 0, state: 0, time: 0, detail: 0, mode: 0,
            focus: 0, same_screen: 0, override_redirect: 0, place: 0, keycode: 0,
            button: 0, atom: 0, request: 0, first_keycode: 0, count: 0,
        };
        match decoded {
            Event::KeyPress(e) | Event::KeyRelease(e) => {
                ext.event_type = if matches!(decoded, Event::KeyPress(_)) { 2 } else { 3 };
                ext.window = e.event; ext.root = e.root; ext.child = e.child;
                ext.root_x = i32::from(e.root_x); ext.root_y = i32::from(e.root_y);
                ext.x = i32::from(e.event_x); ext.y = i32::from(e.event_y);
                ext.state = u32::from(e.state); ext.time = e.time; ext.keycode = u32::from(e.detail);
                ext.same_screen = u32::from(e.same_screen);
            }
            Event::ButtonPress(e) | Event::ButtonRelease(e) => {
                ext.event_type = if matches!(decoded, Event::ButtonPress(_)) { 4 } else { 5 };
                ext.window = e.event; ext.root = e.root; ext.child = e.child;
                ext.root_x = i32::from(e.root_x); ext.root_y = i32::from(e.root_y);
                ext.x = i32::from(e.event_x); ext.y = i32::from(e.event_y);
                ext.state = u32::from(e.state); ext.time = e.time; ext.button = u32::from(e.detail);
                ext.same_screen = u32::from(e.same_screen);
            }
            Event::MotionNotify(e) => {
                ext.event_type = 6; ext.window = e.event; ext.root = e.root; ext.child = e.child;
                ext.root_x = i32::from(e.root_x); ext.root_y = i32::from(e.root_y);
                ext.x = i32::from(e.event_x); ext.y = i32::from(e.event_y);
                ext.state = u32::from(e.state); ext.time = e.time; ext.detail = u32::from(e.detail);
                ext.same_screen = u32::from(e.same_screen);
            }
            Event::EnterNotify(e) | Event::LeaveNotify(e) => {
                ext.event_type = if matches!(decoded, Event::EnterNotify(_)) { 7 } else { 8 };
                ext.window = e.event; ext.root = e.root; ext.child = e.child;
                ext.root_x = i32::from(e.root_x); ext.root_y = i32::from(e.root_y);
                ext.x = i32::from(e.event_x); ext.y = i32::from(e.event_y);
                ext.state = u32::from(e.state); ext.time = e.time;
                ext.detail = e.detail.raw() as u32; ext.mode = e.mode.raw() as u32;
                ext.focus = u32::from(e.focus); ext.same_screen = u32::from(e.same_screen);
            }
            Event::FocusIn(e) | Event::FocusOut(e) => {
                ext.event_type = if matches!(decoded, Event::FocusIn(_)) { 9 } else { 10 };
                ext.window = e.event; ext.detail = e.detail.raw() as u32;
                ext.mode = e.mode.raw() as u32;
            }
            Event::CreateNotify(e) => {
                ext.event_type = 16; ext.window = e.window; ext.parent = e.parent;
                ext.x = i32::from(e.x); ext.y = i32::from(e.y);
                ext.width = u32::from(e.width); ext.height = u32::from(e.height);
                ext.border_width = u32::from(e.border_width);
                ext.override_redirect = u32::from(e.override_redirect);
            }
            Event::DestroyNotify(e) => { ext.event_type = 17; ext.window = e.window; }
            Event::UnmapNotify(e) => {
                ext.event_type = 18; ext.window = e.window; ext.detail = u32::from(e.from_configure);
            }
            Event::MapNotify(e) => {
                ext.event_type = 19; ext.window = e.window;
                ext.override_redirect = u32::from(e.override_redirect);
            }
            Event::MapRequest(e) => { ext.event_type = 20; ext.window = e.window; }
            Event::ReparentNotify(e) => {
                ext.event_type = 21; ext.window = e.window; ext.parent = e.parent;
                ext.x = i32::from(e.x); ext.y = i32::from(e.y);
                ext.override_redirect = u32::from(e.override_redirect);
            }
            Event::ConfigureNotify(e) => {
                ext.event_type = 22; ext.window = e.window; ext.above_sibling = e.above_sibling;
                ext.x = i32::from(e.x); ext.y = i32::from(e.y);
                ext.width = u32::from(e.width); ext.height = u32::from(e.height);
                ext.border_width = u32::from(e.border_width);
                ext.override_redirect = u32::from(e.override_redirect);
            }
            Event::ConfigureRequest(e) => {
                ext.event_type = 23; ext.window = e.window; ext.parent = e.parent;
                ext.above_sibling = e.sibling;
                ext.x = i32::from(e.x); ext.y = i32::from(e.y);
                ext.width = u32::from(e.width); ext.height = u32::from(e.height);
                ext.border_width = u32::from(e.border_width);
                ext.value_mask = u32::from(e.value_mask);
                ext.stack_mode = e.stack_mode.raw() as u32;
            }
            Event::GravityNotify(e) => {
                ext.event_type = 24; ext.window = e.window;
                ext.x = i32::from(e.x); ext.y = i32::from(e.y);
            }
            Event::ResizeRequest(e) => {
                ext.event_type = 25; ext.window = e.window;
                ext.width = u32::from(e.width); ext.height = u32::from(e.height);
            }
            Event::CirculateNotify(e) => {
                ext.event_type = 26; ext.window = e.window; ext.place = e.place.raw() as u32;
            }
            Event::CirculateRequest(e) => {
                ext.event_type = 27; ext.window = e.window; ext.place = e.place.raw() as u32;
            }
            Event::PropertyNotify(e) => {
                ext.event_type = 28; ext.window = e.window; ext.atom = e.atom;
                ext.time = e.time; ext.state = e.state.raw() as u32;
            }
            Event::SelectionClear(e) => {
                ext.event_type = 29; ext.window = e.owner; ext.atom = e.selection; ext.time = e.time;
            }
            Event::SelectionRequest(e) => {
                ext.event_type = 30; ext.window = e.owner; ext.atom = e.selection; ext.time = e.time;
            }
            Event::SelectionNotify(e) => {
                ext.event_type = 31; ext.window = e.requestor; ext.atom = e.selection; ext.time = e.time;
            }
            Event::ColormapNotify(e) => {
                ext.event_type = 32; ext.window = e.window; ext.atom = e.colormap;
                ext.detail = u32::from(e.new); ext.state = e.state.raw() as u32;
            }
            Event::ClientMessage(e) => {
                ext.event_type = 33; ext.window = e.window; ext.atom = e.message_type;
            }
            Event::MappingNotify(e) => {
                ext.event_type = 34; ext.request = map_mapping_request(e.request);
                ext.first_keycode = u32::from(e.first_keycode); ext.count = u32::from(e.count);
            }
            Event::Expose(e) => {
                ext.event_type = 12; ext.window = e.window;
                ext.x = i32::from(e.x); ext.y = i32::from(e.y);
                ext.width = u32::from(e.width); ext.height = u32::from(e.height);
                ext.count = u32::from(e.count);
            }
            Event::GraphicsExpose(e) => {
                ext.event_type = 13; ext.window = e.drawable;
                ext.x = i32::from(e.x); ext.y = i32::from(e.y);
                ext.width = u32::from(e.width); ext.height = u32::from(e.height);
                ext.count = u32::from(e.count);
            }
            Event::NoExpose(e) => { ext.event_type = 14; ext.window = e.drawable; }
            Event::VisibilityNotify(e) => { ext.event_type = 15; ext.window = e.window; ext.state = e.state.raw() as u32; }
            Event::KeymapNotify(_) => { ext.event_type = 11; }
            Event::Generic(e) => { ext.event_type = 35; ext.detail = u32::from(e.extension); }
            Event::Unknown { code, .. } => { ext.event_type = u32::from(code); }
        }
        write_out(out_ext, ext, "event extras")
    })
}

#[no_mangle]
pub extern "C" fn xr_set_selection_owner(
    conn_ptr: *mut xr_connection,
    owner: xr_window_t,
    selection: u32,
    time: u32,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let owner = if owner == 0 { None } else { Some(c.inner.window(owner)?) };
        c.inner.client.set_selection_owner(owner, selection, time).map(|_| ()).map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_get_selection_owner(
    conn_ptr: *mut xr_connection,
    selection: u32,
    out_owner: *mut u32,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let owner = c.inner.client.get_selection_owner(selection).map_err(client_err)?;
        write_out(out_owner, owner, "selection owner")
    })
}

#[no_mangle]
pub extern "C" fn xr_convert_selection(
    conn_ptr: *mut xr_connection,
    requestor: xr_window_t,
    selection: u32,
    target: u32,
    property: u32,
    time: u32,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let requestor = c.inner.window(requestor)?;
        c.inner.client.convert_selection(requestor, selection, target, property, time)
            .map(|_| ()).map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_save_set_change(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    insert: i32,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        c.inner.client.save_set_change(w, insert != 0).map(|_| ()).map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_grab_key(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    key: u8,
    modifiers: u16,
    owner_events: i32,
    pointer_mode: u8,
    keyboard_mode: u8,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        c.inner.client.grab_key(w, key, modifiers, owner_events != 0, pointer_mode, keyboard_mode)
            .map(|_| ()).map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_ungrab_key(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    key: u8,
    modifiers: u16,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        c.inner.client.ungrab_key(w, key, modifiers).map(|_| ()).map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_grab_button(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    button: u8,
    modifiers: u16,
    event_mask: u16,
    owner_events: i32,
    pointer_mode: u8,
    keyboard_mode: u8,
    confine_to: xr_window_t,
    cursor: u32,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        let confine = if confine_to == 0 { 0 } else { c.inner.window(confine_to)?.raw() };
        c.inner.client.grab_button(w, button, modifiers, event_mask, owner_events != 0,
            pointer_mode, keyboard_mode, confine, cursor)
            .map(|_| ()).map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_ungrab_button(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    button: u8,
    modifiers: u16,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        c.inner.client.ungrab_button(w, button, modifiers).map(|_| ()).map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_allow_events(conn_ptr: *mut xr_connection, mode: u8, time: u32) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        c.inner.client.allow_events(mode, time).map(|_| ()).map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_cursor_create(
    conn_ptr: *mut xr_connection,
    shape: u16,
    out_cursor: *mut u64,
    out_raw_id: *mut u32,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let handle = c.inner.client.create_font_cursor(shape).map_err(client_err)?;
        let token = c.inner.token();
        let raw = handle.raw();
        c.inner.cursors.insert(token, handle);
        write_out(out_cursor, token, "cursor handle")?;
        write_out(out_raw_id, raw, "cursor raw id")
    })
}

#[no_mangle]
pub extern "C" fn xr_cursor_free(conn_ptr: *mut xr_connection, cursor: u64) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let handle = *c.inner.cursors.get(&cursor)
            .ok_or_else(|| (XR_ERR_RESOURCE, "invalid or stale cursor handle".to_string()))?;
        c.inner.client.free_cursor(handle).map_err(client_err)?;
        c.inner.cursors.remove(&cursor);
        Ok(())
    })
}

fn ensure_keyboard_mapping(c: &mut CConnection) -> FfiResult<xenus_rlib::input::KeyboardMapping> {
    if let Some(mapping) = c.client.input_state().keyboard_mapping() {
        return Ok(mapping.clone());
    }
    let setup = c.client.setup();
    let count = setup.max_keycode.saturating_sub(setup.min_keycode).saturating_add(1);
    if count == 0 {
        return Err(arg_err("server reported empty keycode range"));
    }
    c.client.get_keyboard_mapping(Keycode(setup.min_keycode), count).map_err(client_err)
}

#[no_mangle]
pub extern "C" fn xr_keyboard_keysym(
    conn_ptr: *mut xr_connection,
    keycode: u8,
    index: u32,
    out_keysym: *mut u32,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let mapping = ensure_keyboard_mapping(&mut c.inner)?;
        let mut value = 0u32;
        if let Some(syms) = mapping.keysyms_for(Keycode(keycode)) {
            if let Some(sym) = syms.get(index as usize) {
                value = sym.0;
            }
        }
        write_out(out_keysym, value, "keysym")
    })
}

#[no_mangle]
pub extern "C" fn xr_keysym_to_keycode(
    conn_ptr: *mut xr_connection,
    keysym: u32,
    out_keycode: *mut u8,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let mapping = ensure_keyboard_mapping(&mut c.inner)?;
        let mut found = 0u8;
        let first = mapping.first_keycode().0;
        let per = usize::from(mapping.keysyms_per_keycode());
        for (idx, sym) in mapping.keysyms().iter().enumerate() {
            if sym.0 == keysym {
                let kc = u32::from(first) + (idx / per) as u32;
                if kc <= 255 {
                    found = kc as u8;
                }
                break;
            }
        }
        write_out(out_keycode, found, "keycode")
    })
}

#[no_mangle]
pub extern "C" fn xr_modifier_mapping(
    conn_ptr: *mut xr_connection,
    out_per: *mut u8,
    out_keycodes: *mut u8,
    capacity: usize,
    out_count: *mut usize,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let mapping = c.inner.client.get_modifier_mapping().map_err(client_err)?;
        let data = mapping.keycodes();
        if data.len() > capacity {
            return Err((XR_ERR_BUFFER, "modifier mapping buffer too small".to_string()));
        }
        if !data.is_empty() {
            if out_keycodes.is_null() {
                return Err(arg_err("null modifier keycodes pointer"));
            }
            // SAFETY: checked capacity and non-null.
            unsafe { ptr::copy_nonoverlapping(data.as_ptr(), out_keycodes, data.len()); }
        }
        write_out(out_per, mapping.keycodes_per_modifier(), "modifier per")?;
        write_out(out_count, data.len(), "modifier count")
    })
}

#[no_mangle]
pub extern "C" fn xr_refresh_keyboard_mapping(conn_ptr: *mut xr_connection) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let setup = c.inner.client.setup();
        let count = setup.max_keycode.saturating_sub(setup.min_keycode).saturating_add(1);
        if count > 0 {
            c.inner.client.get_keyboard_mapping(Keycode(setup.min_keycode), count).map_err(client_err)?;
        }
        c.inner.client.get_modifier_mapping().map_err(client_err)?;
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn xr_change_property_mode(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    property: u32,
    property_type: u32,
    format: u8,
    mode: u8,
    data: *const u8,
    data_len: usize,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        let bytes = raw_slice(data, data_len, "property data")?;
        let mode = match mode {
            0 => PropertyMode::Replace,
            1 => PropertyMode::Prepend,
            2 => PropertyMode::Append,
            _ => return Err(arg_err("invalid property mode")),
        };
        if !matches!(format, 8 | 16 | 32) {
            return Err(arg_err("property format must be 8, 16, or 32"));
        }
        c.inner.client.change_property(w, property, property_type, format, bytes, mode)
            .map(|_| ()).map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_get_property_full(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    property: u32,
    property_type: u32,
    long_offset: u32,
    long_length: u32,
    delete: i32,
    out_type: *mut u32,
    out_format: *mut u8,
    out_bytes_after: *mut u32,
    buffer: *mut u8,
    capacity: usize,
    out_len: *mut usize,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        let value = c.inner.client.get_property(
            w, property, property_type, long_offset, long_length, delete != 0,
        ).map_err(client_err)?;
        let format = match value.format {
            PropertyFormat::None => 0,
            PropertyFormat::Bytes => 8,
            PropertyFormat::Words => 16,
            PropertyFormat::Longs => 32,
        };
        if value.data.len() > capacity {
            return Err((XR_ERR_BUFFER, "property output buffer too small".to_string()));
        }
        write_out(out_type, value.property_type, "property type")?;
        write_out(out_format, format, "property format")?;
        write_out(out_bytes_after, value.bytes_after, "property bytes_after")?;
        copy_to_caller(buffer, capacity, &value.data, "property data")?;
        write_out(out_len, value.data.len(), "property length")
    })
}

#[no_mangle]
pub extern "C" fn xr_font_raw(
    conn_ptr: *mut xr_connection,
    font: xr_font_t,
    out_raw: *mut u32,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let f = c.inner.font(font)?;
        write_out(out_raw, f.raw(), "font raw id")
    })
}

#[no_mangle]
pub extern "C" fn xr_pixmap_raw(
    conn_ptr: *mut xr_connection,
    pixmap: xr_pixmap_t,
    out_raw: *mut u32,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let p = c.inner.pixmap(pixmap)?;
        write_out(out_raw, p.raw(), "pixmap raw id")
    })
}

fn grab_mode_from_u8(value: u8) -> xenus_rlib::input::GrabMode {
    match value {
        0 => xenus_rlib::input::GrabMode::Sync,
        _ => xenus_rlib::input::GrabMode::Async,
    }
}

fn grab_status_raw(status: xenus_rlib::protocol::reply::GrabStatus) -> i32 {
    use xenus_rlib::protocol::reply::GrabStatus;
    match status {
        GrabStatus::Success => 0,
        GrabStatus::AlreadyGrabbed => 1,
        GrabStatus::InvalidTime => 2,
        GrabStatus::NotViewable => 3,
        GrabStatus::Frozen => 4,
    }
}

#[no_mangle]
pub extern "C" fn xr_grab_keyboard(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    owner_events: i32,
    pointer_mode: u8,
    keyboard_mode: u8,
    time: u32,
) -> i32 {
    guard_int(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        let reply = c.inner.client.grab_keyboard(
            w, owner_events != 0, grab_mode_from_u8(pointer_mode),
            grab_mode_from_u8(keyboard_mode), time,
        ).map_err(client_err)?;
        Ok(grab_status_raw(reply.status))
    })
}

#[no_mangle]
pub extern "C" fn xr_ungrab_keyboard(conn_ptr: *mut xr_connection, time: u32) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        c.inner.client.ungrab_keyboard(time).map(|_| ()).map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_grab_pointer(
    conn_ptr: *mut xr_connection,
    window: xr_window_t,
    owner_events: i32,
    event_mask: u32,
    pointer_mode: u8,
    keyboard_mode: u8,
    confine_to: xr_window_t,
    cursor: u32,
    time: u32,
) -> i32 {
    guard_int(|| {
        let c = conn(conn_ptr)?;
        let w = c.inner.window(window)?;
        let confine = if confine_to == 0 { None } else { Some(c.inner.window(confine_to)?) };
        let reply = c.inner.client.grab_pointer(
            w, owner_events != 0, event_mask,
            grab_mode_from_u8(pointer_mode), grab_mode_from_u8(keyboard_mode),
            confine, cursor, time,
        ).map_err(client_err)?;
        Ok(grab_status_raw(reply.status))
    })
}

#[no_mangle]
pub extern "C" fn xr_ungrab_pointer(conn_ptr: *mut xr_connection, time: u32) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        c.inner.client.ungrab_pointer(time).map(|_| ()).map_err(client_err)
    })
}

#[no_mangle]
pub extern "C" fn xr_xkb_get_repeat(
    conn_ptr: *mut xr_connection,
    out_delay: *mut u16,
    out_interval: *mut u16,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let settings = c.inner.client.xkb_get_repeat().map_err(client_err)?;
        let settings = settings.ok_or_else(|| (XR_ERR_UNSUPPORTED, "XKB extension unavailable".to_string()))?;
        write_out(out_delay, settings.delay_ms, "repeat delay")?;
        write_out(out_interval, settings.interval_ms, "repeat interval")
    })
}

#[no_mangle]
pub extern "C" fn xr_xkb_set_repeat(
    conn_ptr: *mut xr_connection,
    delay: u16,
    interval: u16,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let ok = c.inner.client.xkb_set_repeat(delay, interval).map_err(client_err)?;
        if !ok {
            return Err((XR_ERR_UNSUPPORTED, "XKB extension unavailable".to_string()));
        }
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn xr_xkb_get_symbols_name(
    conn_ptr: *mut xr_connection,
    out_symbols: *mut u32,
) -> i32 {
    guard(|| {
        let c = conn(conn_ptr)?;
        let symbols = c.inner.client.xkb_get_symbols_name().map_err(client_err)?;
        let symbols = symbols.ok_or_else(|| (XR_ERR_UNSUPPORTED, "XKB extension unavailable".to_string()))?;
        write_out(out_symbols, symbols, "XKB symbols atom")
    })
}
