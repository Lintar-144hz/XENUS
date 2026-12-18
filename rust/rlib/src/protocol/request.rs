//! X11 request encoding.
//!
//! Every encoder appends exactly one request to `out`.  On error, `out` is left
//! unchanged.  All multi-byte values are little-endian (the X11 LSBFirst
//! client byte order).
//!
//! # Negotiation contracts
//!
//! * **Byte order:** this crate implements `LSBFirst` only.  Future connection
//!   setup must select `LSBFirst` and reject an `MSBFirst` connection before
//!   any request is encoded or reply/event is decoded.
//! * **BIG-REQUESTS:** pass `big_requests = true` only after `QueryExtension`
//!   confirms `BIG-REQUESTS` and a `BigReqEnable` request has returned the
//!   server's maximum request length.  Until then, requests whose standard
//!   16-bit length would overflow fail with
//!   [`EncodeError::BigRequestsRequired`].
//! * **Maximum request length (Dmax):** the value returned by `BigReqEnable`
//!   is in 32-bit units and includes the request header and, for extended
//!   requests, the extra length word.  The caller/transport must reject any
//!   request whose total words exceed `Dmax`; [`RequestBuilder::finish`] checks
//!   only the codec's 32-bit wire limit.

use crate::error::EncodeError;
use crate::graphics::{Arc, Point, Rectangle, Segment, GC_VALUE_MASK_ALLOWED};

/// Window attributes mask accepted by CreateWindow/ChangeWindowAttributes.
pub const CW_MASK: u32 = 0x0000_7fff;
/// Value mask accepted by ConfigureWindow.
pub const CONFIGURE_MASK: u32 = 0x0000_007f;
/// Maximum total length of a standard X11 request in 32-bit words, including
/// the request header.
pub const STANDARD_REQUEST_MAX_WORDS: u32 = u16::MAX as u32;
/// Header + extended-length overhead in 32-bit words for a BIG-REQUESTS
/// request; total wire words are `body_words + 2`.
pub const BIG_REQUEST_HEADER_WORDS: u32 = 2;
/// All defined core event-mask bits (bits 0..=24).
pub const EVENT_MASK_ALLOWED: u32 = 0x01ff_ffff;
/// Event mask bits permitted on GrabPointer (bits 0..=13).
pub const POINTER_GRAB_EVENT_MASK: u16 = 0x3fff;

/// X11 connection byte order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ByteOrder {
    LsbFirst,
    MsbFirst,
}

/// The only byte order implemented by this crate's codecs.
///
/// A future transport must negotiate this order during connection setup and
/// reject `ByteOrder::MsbFirst`; codecs have no runtime byte-order switch.
pub const SUPPORTED_BYTE_ORDER: ByteOrder = ByteOrder::LsbFirst;

/// Low-level single-request writer.
///
/// Callers write the header data byte and fixed body fields, then call
/// [`RequestBuilder::finish`].  `finish` patches the length field and, when
/// needed and allowed, inserts a BIG-REQUESTS extended length.
///
/// The builder is transactional: dropping it without calling `finish`, or
/// returning an error from `finish`, truncates `out` back to the length it had
/// before this builder was created.
pub struct RequestBuilder<'a> {
    out: &'a mut Vec<u8>,
    start: usize,
    committed: bool,
}

impl<'a> RequestBuilder<'a> {
    pub fn new(out: &'a mut Vec<u8>, opcode: u8, data: u8) -> Self {
        let start = out.len();
        out.extend_from_slice(&[opcode, data, 0, 0]);
        Self {
            out,
            start,
            committed: false,
        }
    }

    pub fn word(&mut self, value: u32) {
        self.out.extend_from_slice(&value.to_le_bytes());
    }

    pub fn pair_u16(&mut self, first: u16, second: u16) {
        self.out.extend_from_slice(&first.to_le_bytes());
        self.out.extend_from_slice(&second.to_le_bytes());
    }

    pub fn pair_i16(&mut self, first: i16, second: i16) {
        self.pair_u16(first as u16, second as u16);
    }

    pub fn bytes_padded(&mut self, bytes: &[u8]) {
        self.out.extend_from_slice(bytes);
        let pad = (4 - (bytes.len() % 4)) % 4;
        self.out.resize(self.out.len() + pad, 0);
    }

    /// Finish and commit the request.
    ///
    /// `big_requests` asserts that BIG-REQUESTS has been negotiated.  The
    /// caller must also enforce the negotiated `Dmax`
    /// ([`RequestBuilder`] contract); this method only enforces the wire
    /// format's u32 length bound.
    pub fn finish(mut self, big_requests: bool) -> Result<(), EncodeError> {
        let result = self.finalize(big_requests);
        if result.is_ok() {
            self.committed = true;
        }
        result
    }

    fn finalize(&mut self, big_requests: bool) -> Result<(), EncodeError> {
        let packet_len = self.out.len() - self.start;
        let body_bytes = packet_len - 4;
        if body_bytes % 4 != 0 {
            return Err(EncodeError::UnalignedRequest { bytes: body_bytes });
        }

        let body_words = body_bytes / 4;
        // Extended requests use the header plus one 32-bit length word.
        if body_words > (u32::MAX as usize) - 2 {
            return Err(EncodeError::LengthOverflow);
        }

        let standard_words = body_words + 1;
        if standard_words <= usize::from(u16::MAX) {
            let words = standard_words as u16;
            self.out[self.start + 2..self.start + 4].copy_from_slice(&words.to_le_bytes());
            return Ok(());
        }

        if !big_requests {
            return Err(EncodeError::BigRequestsRequired {
                words: standard_words as u32,
            });
        }

        let total_words = (body_words + 2) as u32;
        let old_len = self.out.len();
        self.out.resize(old_len + 4, 0);
        self.out.copy_within(self.start + 4..old_len, self.start + 8);
        self.out[self.start + 2..self.start + 4].copy_from_slice(&0u16.to_le_bytes());
        self.out[self.start + 4..self.start + 8].copy_from_slice(&total_words.to_le_bytes());
        Ok(())
    }
}

impl Drop for RequestBuilder<'_> {
    fn drop(&mut self) {
        if !self.committed {
            self.out.truncate(self.start);
        }
    }
}

fn check_u16_len(field: &'static str, len: usize) -> Result<(), EncodeError> {
    if len > usize::from(u16::MAX) {
        return Err(EncodeError::FieldTooLong {
            field,
            length: len,
            max: usize::from(u16::MAX),
        });
    }
    Ok(())
}

fn check_value_mask(field: &'static str, mask: u32, allowed: u32) -> Result<(), EncodeError> {
    if mask & !allowed != 0 {
        return Err(EncodeError::InvalidValue {
            field,
            value: u64::from(mask),
        });
    }
    Ok(())
}

fn check_value_count(mask: u32, values: &[u32]) -> Result<(), EncodeError> {
    let expected = mask.count_ones() as usize;
    if values.len() != expected {
        return Err(EncodeError::ValueCountMismatch {
            field: "values",
            expected,
            actual: values.len(),
        });
    }
    Ok(())
}

fn check_u32_max(field: &'static str, value: u32, max: u32) -> Result<(), EncodeError> {
    if value > max {
        return Err(EncodeError::InvalidValue {
            field,
            value: u64::from(value),
        });
    }
    Ok(())
}

fn check_u32_bool(field: &'static str, value: u32) -> Result<(), EncodeError> {
    check_u32_max(field, value, 1)
}

fn check_window_attribute_values(mask: u32, values: &[u32]) -> Result<(), EncodeError> {
    let mut index = 0usize;
    for bit in 0..15u32 {
        if mask & (1u32 << bit) == 0 {
            continue;
        }
        let value = values[index];
        index += 1;
        match bit {
            4 => check_u32_max("bit_gravity", value, 10)?,
            5 => check_u32_max("win_gravity", value, 10)?,
            6 => check_u32_max("backing_store", value, 2)?,
            9 => check_u32_bool("override_redirect", value)?,
            10 => check_u32_bool("save_under", value)?,
            11 => check_value_mask("event_mask", value, EVENT_MASK_ALLOWED)?,
            12 => check_value_mask("do_not_propagate_mask", value, EVENT_MASK_ALLOWED)?,
            _ => {}
        }
    }
    Ok(())
}

pub fn intern_atom(
    out: &mut Vec<u8>,
    name: &[u8],
    only_if_exists: bool,
    big_requests: bool,
) -> Result<(), EncodeError> {
    check_u16_len("name", name.len())?;
    let mut req = RequestBuilder::new(out, 16, u8::from(only_if_exists));
    req.pair_u16(name.len() as u16, 0);
    req.bytes_padded(name);
    req.finish(big_requests)
}

pub fn query_extension(
    out: &mut Vec<u8>,
    name: &[u8],
    big_requests: bool,
) -> Result<(), EncodeError> {
    check_u16_len("name", name.len())?;
    let mut req = RequestBuilder::new(out, 98, 0);
    req.pair_u16(name.len() as u16, 0);
    req.bytes_padded(name);
    req.finish(big_requests)
}


/// XKB GetControls request (minor opcode 6); only repeat settings are parsed.
pub fn xkb_get_controls(
    out: &mut Vec<u8>,
    opcode: u8,
    device_spec: u16,
    big_requests: bool,
) -> Result<(), EncodeError> {
    if opcode == 0 {
        return Err(EncodeError::InvalidValue { field: "opcode", value: 0 });
    }
    let mut req = RequestBuilder::new(out, opcode, 6);
    req.pair_u16(device_spec, 0);
    req.finish(big_requests)
}

/// XKB SetControls request (minor opcode 7) changing only repeat keys.
pub fn xkb_set_repeat(
    out: &mut Vec<u8>,
    opcode: u8,
    device_spec: u16,
    delay: u16,
    interval: u16,
    big_requests: bool,
) -> Result<(), EncodeError> {
    if opcode == 0 {
        return Err(EncodeError::InvalidValue { field: "opcode", value: 0 });
    }
    let mut req = RequestBuilder::new(out, opcode, 7);
    let mut body = [0u8; 96];
    body[0..2].copy_from_slice(&device_spec.to_le_bytes());
    // changeCtrls (wire offset 32, body offset 28) = XkbRepeatKeysMask
    body[28..32].copy_from_slice(&1u32.to_le_bytes());
    // repeatDelay (wire offset 36, body offset 32)
    body[32..34].copy_from_slice(&delay.to_le_bytes());
    // repeatInterval (wire offset 38, body offset 34)
    body[34..36].copy_from_slice(&interval.to_le_bytes());
    req.bytes_padded(&body);
    req.finish(big_requests)
}

/// XKB GetNames request (minor opcode 17).
pub fn xkb_get_names(
    out: &mut Vec<u8>,
    opcode: u8,
    device_spec: u16,
    which: u32,
    big_requests: bool,
) -> Result<(), EncodeError> {
    if opcode == 0 {
        return Err(EncodeError::InvalidValue { field: "opcode", value: 0 });
    }
    let mut req = RequestBuilder::new(out, opcode, 17);
    req.pair_u16(device_spec, 0);
    req.word(which);
    req.finish(big_requests)
}

/// Minimal XKB negotiation request (`XkbUseExtension`, minor opcode 0).
///
/// The request asks for XKB protocol version 1.0.  Response validation lives
/// in `decode_xkb_use_extension_reply`.
pub fn xkb_use_extension(
    out: &mut Vec<u8>,
    opcode: u8,
    client_major: u16,
    client_minor: u16,
    big_requests: bool,
) -> Result<(), EncodeError> {
    if opcode == 0 {
        return Err(EncodeError::InvalidValue {
            field: "opcode",
            value: 0,
        });
    }
    let mut req = RequestBuilder::new(out, opcode, 0);
    req.pair_u16(client_major, client_minor);
    req.finish(big_requests)
}

pub fn get_atom_name(
    out: &mut Vec<u8>,
    atom: u32,
    big_requests: bool,
) -> Result<(), EncodeError> {
    let mut req = RequestBuilder::new(out, 17, 0);
    req.word(atom);
    req.finish(big_requests)
}

pub fn get_geometry(
    out: &mut Vec<u8>,
    drawable: u32,
    big_requests: bool,
) -> Result<(), EncodeError> {
    let mut req = RequestBuilder::new(out, 14, 0);
    req.word(drawable);
    req.finish(big_requests)
}

pub struct CreateWindow<'a> {
    pub depth: u8,
    pub window: u32,
    pub parent: u32,
    pub x: i16,
    pub y: i16,
    pub width: u16,
    pub height: u16,
    pub border_width: u16,
    pub class: u16,
    pub visual: u32,
    pub value_mask: u32,
    pub values: &'a [u32],
}

pub fn create_window(
    out: &mut Vec<u8>,
    req: CreateWindow<'_>,
    big_requests: bool,
) -> Result<(), EncodeError> {
    check_value_mask("value_mask", req.value_mask, CW_MASK)?;
    check_value_count(req.value_mask, req.values)?;
    if req.class > 2 {
        return Err(EncodeError::InvalidValue {
            field: "class",
            value: u64::from(req.class),
        });
    }
    check_window_attribute_values(req.value_mask, req.values)?;
    let mut w = RequestBuilder::new(out, 1, req.depth);
    w.word(req.window);
    w.word(req.parent);
    w.pair_i16(req.x, req.y);
    w.pair_u16(req.width, req.height);
    w.pair_u16(req.border_width, req.class);
    w.word(req.visual);
    w.word(req.value_mask);
    for value in req.values {
        w.word(*value);
    }
    w.finish(big_requests)
}

pub fn change_window_attributes(
    out: &mut Vec<u8>,
    window: u32,
    value_mask: u32,
    values: &[u32],
    big_requests: bool,
) -> Result<(), EncodeError> {
    check_value_mask("value_mask", value_mask, CW_MASK)?;
    check_value_count(value_mask, values)?;
    check_window_attribute_values(value_mask, values)?;
    let mut req = RequestBuilder::new(out, 2, 0);
    req.word(window);
    req.word(value_mask);
    for value in values {
        req.word(*value);
    }
    req.finish(big_requests)
}

pub fn configure_window(
    out: &mut Vec<u8>,
    window: u32,
    value_mask: u32,
    values: &[u32],
    big_requests: bool,
) -> Result<(), EncodeError> {
    check_value_mask("value_mask", value_mask, CONFIGURE_MASK)?;
    check_value_count(value_mask, values)?;
    if value_mask & 0x0040 != 0 {
        let index = (value_mask & 0x003f).count_ones() as usize;
        check_u32_max("stack_mode", values[index], 4)?;
    }
    let mut req = RequestBuilder::new(out, 12, 0);
    req.word(window);
    req.pair_u16(value_mask as u16, 0);
    for value in values {
        req.word(*value);
    }
    req.finish(big_requests)
}

pub fn destroy_window(
    out: &mut Vec<u8>,
    window: u32,
    big_requests: bool,
) -> Result<(), EncodeError> {
    let mut req = RequestBuilder::new(out, 4, 0);
    req.word(window);
    req.finish(big_requests)
}

pub fn map_window(
    out: &mut Vec<u8>,
    window: u32,
    big_requests: bool,
) -> Result<(), EncodeError> {
    let mut req = RequestBuilder::new(out, 8, 0);
    req.word(window);
    req.finish(big_requests)
}

pub fn unmap_window(
    out: &mut Vec<u8>,
    window: u32,
    big_requests: bool,
) -> Result<(), EncodeError> {
    let mut req = RequestBuilder::new(out, 10, 0);
    req.word(window);
    req.finish(big_requests)
}

pub fn reparent_window(
    out: &mut Vec<u8>,
    window: u32,
    parent: u32,
    x: i16,
    y: i16,
    big_requests: bool,
) -> Result<(), EncodeError> {
    let mut req = RequestBuilder::new(out, 7, 0);
    req.word(window);
    req.word(parent);
    req.pair_i16(x, y);
    req.finish(big_requests)
}

pub fn query_tree(
    out: &mut Vec<u8>,
    window: u32,
    big_requests: bool,
) -> Result<(), EncodeError> {
    let mut req = RequestBuilder::new(out, 15, 0);
    req.word(window);
    req.finish(big_requests)
}

pub fn get_window_attributes(
    out: &mut Vec<u8>,
    window: u32,
    big_requests: bool,
) -> Result<(), EncodeError> {
    let mut req = RequestBuilder::new(out, 3, 0);
    req.word(window);
    req.finish(big_requests)
}

pub fn change_property(
    out: &mut Vec<u8>,
    window: u32,
    property: u32,
    property_type: u32,
    mode: u8,
    format: u8,
    data: &[u8],
    big_requests: bool,
) -> Result<(), EncodeError> {
    if mode > 2 {
        return Err(EncodeError::InvalidValue {
            field: "mode",
            value: u64::from(mode),
        });
    }
    let unit = match format {
        8 => 1usize,
        16 => 2,
        32 => 4,
        other => return Err(EncodeError::InvalidFormat { format: other }),
    };
    if data.len() % unit != 0 {
        return Err(EncodeError::InvalidDataLength {
            format,
            length: data.len(),
        });
    }
    let units = data.len() / unit;
    let units = u32::try_from(units).map_err(|_| EncodeError::LengthOverflow)?;

    let mut req = RequestBuilder::new(out, 18, mode);
    req.word(window);
    req.word(property);
    req.word(property_type);
    req.word(u32::from(format));
    req.word(units);
    req.bytes_padded(data);
    req.finish(big_requests)
}

pub fn delete_property(
    out: &mut Vec<u8>,
    window: u32,
    property: u32,
    big_requests: bool,
) -> Result<(), EncodeError> {
    let mut req = RequestBuilder::new(out, 19, 0);
    req.word(window);
    req.word(property);
    req.finish(big_requests)
}

pub fn get_property(
    out: &mut Vec<u8>,
    window: u32,
    property: u32,
    property_type: u32,
    long_offset: u32,
    long_length: u32,
    delete: bool,
    big_requests: bool,
) -> Result<(), EncodeError> {
    let mut req = RequestBuilder::new(out, 20, u8::from(delete));
    req.word(window);
    req.word(property);
    req.word(property_type);
    req.word(long_offset);
    req.word(long_length);
    req.finish(big_requests)
}

pub fn set_selection_owner(
    out: &mut Vec<u8>,
    owner: u32,
    selection: u32,
    time: u32,
    big_requests: bool,
) -> Result<(), EncodeError> {
    let mut req = RequestBuilder::new(out, 22, 0);
    req.word(owner);
    req.word(selection);
    req.word(time);
    req.finish(big_requests)
}

pub fn get_selection_owner(
    out: &mut Vec<u8>,
    selection: u32,
    big_requests: bool,
) -> Result<(), EncodeError> {
    let mut req = RequestBuilder::new(out, 23, 0);
    req.word(selection);
    req.finish(big_requests)
}

pub fn convert_selection(
    out: &mut Vec<u8>,
    requestor: u32,
    selection: u32,
    target: u32,
    property: u32,
    time: u32,
    big_requests: bool,
) -> Result<(), EncodeError> {
    let mut req = RequestBuilder::new(out, 24, 0);
    req.word(requestor);
    req.word(selection);
    req.word(target);
    req.word(property);
    req.word(time);
    req.finish(big_requests)
}

pub fn send_event(
    out: &mut Vec<u8>,
    propagate: bool,
    destination: u32,
    event_mask: u32,
    event: &[u8; 32],
    big_requests: bool,
) -> Result<(), EncodeError> {
    let raw_type = event[0];
    let event_type = raw_type & 0x7f;
    let valid_event_type = (2..=35).contains(&event_type) || (64..=127).contains(&event_type);
    if !valid_event_type {
        return Err(EncodeError::InvalidValue {
            field: "event_type",
            value: u64::from(raw_type),
        });
    }
    let mut req = RequestBuilder::new(out, 25, u8::from(propagate));
    req.word(destination);
    req.word(event_mask);
    req.bytes_padded(event);
    req.finish(big_requests)
}

pub fn query_pointer(
    out: &mut Vec<u8>,
    window: u32,
    big_requests: bool,
) -> Result<(), EncodeError> {
    let mut req = RequestBuilder::new(out, 38, 0);
    req.word(window);
    req.finish(big_requests)
}

pub fn translate_coords(
    out: &mut Vec<u8>,
    src_window: u32,
    dst_window: u32,
    src_x: i16,
    src_y: i16,
    big_requests: bool,
) -> Result<(), EncodeError> {
    let mut req = RequestBuilder::new(out, 40, 0);
    req.word(src_window);
    req.word(dst_window);
    req.pair_i16(src_x, src_y);
    req.finish(big_requests)
}

pub fn set_input_focus(
    out: &mut Vec<u8>,
    revert_to: u8,
    focus: u32,
    time: u32,
    big_requests: bool,
) -> Result<(), EncodeError> {
    if revert_to > 2 {
        return Err(EncodeError::InvalidValue {
            field: "revert_to",
            value: u64::from(revert_to),
        });
    }
    let mut req = RequestBuilder::new(out, 42, revert_to);
    req.word(focus);
    req.word(time);
    req.finish(big_requests)
}

pub fn get_input_focus(out: &mut Vec<u8>, big_requests: bool) -> Result<(), EncodeError> {
    RequestBuilder::new(out, 43, 0).finish(big_requests)
}


// ---- Stage 4 input requests -------------------------------------------

fn check_keycode_range(
    field: &'static str,
    first_keycode: u8,
    count: u8,
) -> Result<(), EncodeError> {
    if first_keycode == 0 {
        return Err(EncodeError::InvalidValue {
            field,
            value: 0,
        });
    }
    if u16::from(first_keycode) + u16::from(count) > 256 {
        return Err(EncodeError::InvalidValue {
            field,
            value: u64::from(first_keycode),
        });
    }
    Ok(())
}

fn check_grab_mode(field: &'static str, mode: u8) -> Result<(), EncodeError> {
    if mode > 1 {
        return Err(EncodeError::InvalidValue {
            field,
            value: u64::from(mode),
        });
    }
    Ok(())
}

pub fn get_keyboard_mapping(
    out: &mut Vec<u8>,
    first_keycode: u8,
    count: u8,
    big_requests: bool,
) -> Result<(), EncodeError> {
    if count == 0 {
        return Err(EncodeError::InvalidValue {
            field: "count",
            value: 0,
        });
    }
    check_keycode_range("first_keycode", first_keycode, count)?;
    let mut req = RequestBuilder::new(out, 101, 0);
    req.bytes_padded(&[first_keycode, count, 0, 0]);
    req.finish(big_requests)
}

pub fn change_keyboard_mapping(
    out: &mut Vec<u8>,
    first_keycode: u8,
    keysyms_per_keycode: u8,
    keysyms: &[u32],
    big_requests: bool,
) -> Result<(), EncodeError> {
    if keysyms_per_keycode == 0 {
        return Err(EncodeError::InvalidValue {
            field: "keysyms_per_keycode",
            value: 0,
        });
    }
    if keysyms.is_empty() || keysyms.len() % usize::from(keysyms_per_keycode) != 0 {
        let expected = keysyms_per_keycode as usize;
        return Err(EncodeError::ValueCountMismatch {
            field: "keysyms",
            expected,
            actual: keysyms.len(),
        });
    }
    let count = keysyms.len() / usize::from(keysyms_per_keycode);
    if count > usize::from(u8::MAX) {
        return Err(EncodeError::FieldTooLong {
            field: "keysyms",
            length: keysyms.len(),
            max: usize::from(u8::MAX) * usize::from(keysyms_per_keycode),
        });
    }
    check_keycode_range("first_keycode", first_keycode, count as u8)?;
    let mut req = RequestBuilder::new(out, 100, count as u8);
    req.bytes_padded(&[first_keycode, keysyms_per_keycode, 0, 0]);
    for keysym in keysyms {
        req.word(*keysym);
    }
    req.finish(big_requests)
}

pub fn get_modifier_mapping(out: &mut Vec<u8>, big_requests: bool) -> Result<(), EncodeError> {
    RequestBuilder::new(out, 119, 0).finish(big_requests)
}

pub fn set_modifier_mapping(
    out: &mut Vec<u8>,
    keycodes_per_modifier: u8,
    keycodes: &[u8],
    big_requests: bool,
) -> Result<(), EncodeError> {
    if keycodes_per_modifier == 0 {
        return Err(EncodeError::InvalidValue {
            field: "keycodes_per_modifier",
            value: 0,
        });
    }
    let expected = usize::from(keycodes_per_modifier) * 8;
    if keycodes.len() != expected {
        return Err(EncodeError::ValueCountMismatch {
            field: "keycodes",
            expected,
            actual: keycodes.len(),
        });
    }
    let mut req = RequestBuilder::new(out, 118, keycodes_per_modifier);
    req.bytes_padded(keycodes);
    req.finish(big_requests)
}

pub fn grab_keyboard(
    out: &mut Vec<u8>,
    owner_events: bool,
    grab_window: u32,
    time: u32,
    pointer_mode: u8,
    keyboard_mode: u8,
    big_requests: bool,
) -> Result<(), EncodeError> {
    check_grab_mode("pointer_mode", pointer_mode)?;
    check_grab_mode("keyboard_mode", keyboard_mode)?;
    let mut req = RequestBuilder::new(out, 31, u8::from(owner_events));
    req.word(grab_window);
    req.word(time);
    req.bytes_padded(&[pointer_mode, keyboard_mode, 0, 0]);
    req.finish(big_requests)
}

pub fn ungrab_keyboard(
    out: &mut Vec<u8>,
    time: u32,
    big_requests: bool,
) -> Result<(), EncodeError> {
    let mut req = RequestBuilder::new(out, 32, 0);
    req.word(time);
    req.finish(big_requests)
}

pub fn grab_pointer(
    out: &mut Vec<u8>,
    owner_events: bool,
    grab_window: u32,
    event_mask: u32,
    pointer_mode: u8,
    keyboard_mode: u8,
    confine_to: u32,
    cursor: u32,
    time: u32,
    big_requests: bool,
) -> Result<(), EncodeError> {
    if event_mask & !u32::from(POINTER_GRAB_EVENT_MASK) != 0 {
        return Err(EncodeError::InvalidValue {
            field: "event_mask",
            value: u64::from(event_mask),
        });
    }
    check_grab_mode("pointer_mode", pointer_mode)?;
    check_grab_mode("keyboard_mode", keyboard_mode)?;
    let mut req = RequestBuilder::new(out, 26, u8::from(owner_events));
    req.word(grab_window);
    req.bytes_padded(&[
        event_mask as u8,
        (event_mask >> 8) as u8,
        pointer_mode,
        keyboard_mode,
    ]);
    req.word(confine_to);
    req.word(cursor);
    req.word(time);
    req.finish(big_requests)
}

pub fn ungrab_pointer(
    out: &mut Vec<u8>,
    time: u32,
    big_requests: bool,
) -> Result<(), EncodeError> {
    let mut req = RequestBuilder::new(out, 27, 0);
    req.word(time);
    req.finish(big_requests)
}

fn check_gc_values(mask: u32, values: &[u32]) -> Result<(), EncodeError> {
    check_value_mask("value_mask", mask, GC_VALUE_MASK_ALLOWED)?;
    check_value_count(mask, values)?;
    let mut index = 0usize;
    for bit in 0..23u32 {
        if mask & (1u32 << bit) == 0 {
            continue;
        }
        let value = values[index];
        index += 1;
        match bit {
            0 => check_u32_max("function", value, 15)?,
            4 => check_u32_max("line_width", value, u32::from(u16::MAX))?,
            5 => check_u32_max("line_style", value, 2)?,
            6 => check_u32_max("cap_style", value, 3)?,
            7 => check_u32_max("join_style", value, 2)?,
            8 => check_u32_max("fill_style", value, 3)?,
            9 => check_u32_max("fill_rule", value, 1)?,
            12 => check_u32_max("tile_stipple_x_origin", value, u32::from(u16::MAX))?,
            13 => check_u32_max("tile_stipple_y_origin", value, u32::from(u16::MAX))?,
            15 => check_u32_max("subwindow_mode", value, 1)?,
            16 => check_u32_bool("graphics_exposures", value)?,
            17 => check_u32_max("clip_x_origin", value, u32::from(u16::MAX))?,
            18 => check_u32_max("clip_y_origin", value, u32::from(u16::MAX))?,
            20 => check_u32_max("dash_offset", value, u32::from(u16::MAX))?,
            21 => check_u32_max("dash_list", value, 255)?,
            22 => check_u32_max("arc_mode", value, 1)?,
            _ => {}
        }
    }
    Ok(())
}

pub fn create_gc(
    out: &mut Vec<u8>,
    cid: u32,
    drawable: u32,
    value_mask: u32,
    values: &[u32],
    big_requests: bool,
) -> Result<(), EncodeError> {
    check_gc_values(value_mask, values)?;
    let mut req = RequestBuilder::new(out, 55, 0);
    req.word(cid);
    req.word(drawable);
    req.word(value_mask);
    for value in values {
        req.word(*value);
    }
    req.finish(big_requests)
}

pub fn change_gc(
    out: &mut Vec<u8>,
    gc: u32,
    value_mask: u32,
    values: &[u32],
    big_requests: bool,
) -> Result<(), EncodeError> {
    check_gc_values(value_mask, values)?;
    let mut req = RequestBuilder::new(out, 56, 0);
    req.word(gc);
    req.word(value_mask);
    for value in values {
        req.word(*value);
    }
    req.finish(big_requests)
}

pub fn copy_gc(
    out: &mut Vec<u8>,
    src_gc: u32,
    dst_gc: u32,
    value_mask: u32,
    big_requests: bool,
) -> Result<(), EncodeError> {
    check_value_mask("value_mask", value_mask, GC_VALUE_MASK_ALLOWED)?;
    let mut req = RequestBuilder::new(out, 57, 0);
    req.word(src_gc);
    req.word(dst_gc);
    req.word(value_mask);
    req.finish(big_requests)
}

pub fn free_gc(out: &mut Vec<u8>, gc: u32, big_requests: bool) -> Result<(), EncodeError> {
    let mut req = RequestBuilder::new(out, 60, 0);
    req.word(gc);
    req.finish(big_requests)
}

pub fn create_pixmap(
    out: &mut Vec<u8>,
    pid: u32,
    drawable: u32,
    depth: u8,
    width: u16,
    height: u16,
    big_requests: bool,
) -> Result<(), EncodeError> {
    if depth == 0 {
        return Err(EncodeError::InvalidValue {
            field: "depth",
            value: 0,
        });
    }
    if width == 0 {
        return Err(EncodeError::InvalidValue {
            field: "width",
            value: 0,
        });
    }
    if height == 0 {
        return Err(EncodeError::InvalidValue {
            field: "height",
            value: 0,
        });
    }
    let mut req = RequestBuilder::new(out, 53, depth);
    req.word(pid);
    req.word(drawable);
    req.pair_u16(width, height);
    req.finish(big_requests)
}

pub fn free_pixmap(out: &mut Vec<u8>, pid: u32, big_requests: bool) -> Result<(), EncodeError> {
    let mut req = RequestBuilder::new(out, 54, 0);
    req.word(pid);
    req.finish(big_requests)
}

pub fn put_image(
    out: &mut Vec<u8>,
    drawable: u32,
    gc: u32,
    format: u8,
    depth: u8,
    width: u16,
    height: u16,
    dst_x: i16,
    dst_y: i16,
    left_pad: u8,
    data: &[u8],
    big_requests: bool,
) -> Result<(), EncodeError> {
    if format > 2 {
        return Err(EncodeError::InvalidFormat { format });
    }
    if width == 0 {
        return Err(EncodeError::InvalidValue {
            field: "width",
            value: 0,
        });
    }
    if height == 0 {
        return Err(EncodeError::InvalidValue {
            field: "height",
            value: 0,
        });
    }
    if depth == 0 || (format == 0 && depth != 1) {
        return Err(EncodeError::InvalidValue {
            field: "depth",
            value: u64::from(depth),
        });
    }
    if format == 2 && left_pad != 0 {
        return Err(EncodeError::InvalidValue {
            field: "left_pad",
            value: u64::from(left_pad),
        });
    }
    if left_pad > 31 {
        return Err(EncodeError::InvalidValue {
            field: "left_pad",
            value: u64::from(left_pad),
        });
    }
    if data.is_empty() {
        return Err(EncodeError::InvalidDataLength {
            format,
            length: 0,
        });
    }
    let mut req = RequestBuilder::new(out, 72, format);
    req.word(drawable);
    req.word(gc);
    req.pair_u16(width, height);
    req.pair_i16(dst_x, dst_y);
    req.bytes_padded(&[left_pad, depth, 0, 0]);
    req.bytes_padded(data);
    req.finish(big_requests)
}

pub fn get_image(
    out: &mut Vec<u8>,
    drawable: u32,
    format: u8,
    x: i16,
    y: i16,
    width: u16,
    height: u16,
    plane_mask: u32,
    big_requests: bool,
) -> Result<(), EncodeError> {
    if format != 1 && format != 2 {
        return Err(EncodeError::InvalidFormat { format });
    }
    if width == 0 {
        return Err(EncodeError::InvalidValue {
            field: "width",
            value: 0,
        });
    }
    if height == 0 {
        return Err(EncodeError::InvalidValue {
            field: "height",
            value: 0,
        });
    }
    let mut req = RequestBuilder::new(out, 73, format);
    req.word(drawable);
    req.pair_i16(x, y);
    req.pair_u16(width, height);
    req.word(plane_mask);
    req.finish(big_requests)
}

pub fn clear_area(
    out: &mut Vec<u8>,
    exposures: bool,
    window: u32,
    x: i16,
    y: i16,
    width: u16,
    height: u16,
    big_requests: bool,
) -> Result<(), EncodeError> {
    let mut req = RequestBuilder::new(out, 61, u8::from(exposures));
    req.word(window);
    req.pair_i16(x, y);
    req.pair_u16(width, height);
    req.finish(big_requests)
}

pub fn copy_area(
    out: &mut Vec<u8>,
    src_drawable: u32,
    dst_drawable: u32,
    gc: u32,
    src_x: i16,
    src_y: i16,
    dst_x: i16,
    dst_y: i16,
    width: u16,
    height: u16,
    big_requests: bool,
) -> Result<(), EncodeError> {
    if width == 0 || height == 0 {
        return Err(EncodeError::InvalidValue {
            field: "width/height",
            value: 0,
        });
    }
    let mut req = RequestBuilder::new(out, 62, 0);
    req.word(src_drawable);
    req.word(dst_drawable);
    req.word(gc);
    req.pair_i16(src_x, src_y);
    req.pair_i16(dst_x, dst_y);
    req.pair_u16(width, height);
    req.finish(big_requests)
}

pub fn copy_plane(
    out: &mut Vec<u8>,
    src_drawable: u32,
    dst_drawable: u32,
    gc: u32,
    src_x: i16,
    src_y: i16,
    dst_x: i16,
    dst_y: i16,
    width: u16,
    height: u16,
    bit_plane: u32,
    big_requests: bool,
) -> Result<(), EncodeError> {
    if width == 0 || height == 0 {
        return Err(EncodeError::InvalidValue {
            field: "width/height",
            value: 0,
        });
    }
    if bit_plane == 0 || bit_plane & (bit_plane - 1) != 0 {
        return Err(EncodeError::InvalidValue {
            field: "bit_plane",
            value: u64::from(bit_plane),
        });
    }
    let mut req = RequestBuilder::new(out, 63, 0);
    req.word(src_drawable);
    req.word(dst_drawable);
    req.word(gc);
    req.pair_i16(src_x, src_y);
    req.pair_i16(dst_x, dst_y);
    req.pair_u16(width, height);
    req.word(bit_plane);
    req.finish(big_requests)
}

fn check_coord_mode(coord_mode: u8) -> Result<(), EncodeError> {
    if coord_mode > 1 {
        return Err(EncodeError::InvalidValue {
            field: "coord_mode",
            value: u64::from(coord_mode),
        });
    }
    Ok(())
}

fn encode_points(req: &mut RequestBuilder<'_>, points: &[Point]) {
    for point in points {
        req.pair_i16(point.x, point.y);
    }
}

fn encode_rectangles(req: &mut RequestBuilder<'_>, rectangles: &[Rectangle]) {
    for rectangle in rectangles {
        req.pair_i16(rectangle.x, rectangle.y);
        req.pair_u16(rectangle.width, rectangle.height);
    }
}

fn encode_arcs(req: &mut RequestBuilder<'_>, arcs: &[Arc]) {
    for arc in arcs {
        req.pair_i16(arc.x, arc.y);
        req.pair_u16(arc.width, arc.height);
        req.pair_i16(arc.angle1, arc.angle2);
    }
}

pub fn poly_point(
    out: &mut Vec<u8>,
    drawable: u32,
    gc: u32,
    coord_mode: u8,
    points: &[Point],
    big_requests: bool,
) -> Result<(), EncodeError> {
    check_coord_mode(coord_mode)?;
    if points.is_empty() {
        return Err(EncodeError::InvalidValue {
            field: "points",
            value: 0,
        });
    }
    let mut req = RequestBuilder::new(out, 64, coord_mode);
    req.word(drawable);
    req.word(gc);
    encode_points(&mut req, points);
    req.finish(big_requests)
}

pub fn poly_line(
    out: &mut Vec<u8>,
    drawable: u32,
    gc: u32,
    coord_mode: u8,
    points: &[Point],
    big_requests: bool,
) -> Result<(), EncodeError> {
    check_coord_mode(coord_mode)?;
    if points.is_empty() {
        return Err(EncodeError::InvalidValue {
            field: "points",
            value: 0,
        });
    }
    let mut req = RequestBuilder::new(out, 65, coord_mode);
    req.word(drawable);
    req.word(gc);
    encode_points(&mut req, points);
    req.finish(big_requests)
}

pub fn poly_segment(
    out: &mut Vec<u8>,
    drawable: u32,
    gc: u32,
    segments: &[Segment],
    big_requests: bool,
) -> Result<(), EncodeError> {
    if segments.is_empty() {
        return Err(EncodeError::InvalidValue {
            field: "segments",
            value: 0,
        });
    }
    let mut req = RequestBuilder::new(out, 66, 0);
    req.word(drawable);
    req.word(gc);
    for segment in segments {
        req.pair_i16(segment.x1, segment.y1);
        req.pair_i16(segment.x2, segment.y2);
    }
    req.finish(big_requests)
}

pub fn poly_rectangle(
    out: &mut Vec<u8>,
    drawable: u32,
    gc: u32,
    rectangles: &[Rectangle],
    big_requests: bool,
) -> Result<(), EncodeError> {
    if rectangles.is_empty() {
        return Err(EncodeError::InvalidValue {
            field: "rectangles",
            value: 0,
        });
    }
    let mut req = RequestBuilder::new(out, 67, 0);
    req.word(drawable);
    req.word(gc);
    encode_rectangles(&mut req, rectangles);
    req.finish(big_requests)
}

pub fn poly_arc(
    out: &mut Vec<u8>,
    drawable: u32,
    gc: u32,
    arcs: &[Arc],
    big_requests: bool,
) -> Result<(), EncodeError> {
    if arcs.is_empty() {
        return Err(EncodeError::InvalidValue {
            field: "arcs",
            value: 0,
        });
    }
    let mut req = RequestBuilder::new(out, 68, 0);
    req.word(drawable);
    req.word(gc);
    encode_arcs(&mut req, arcs);
    req.finish(big_requests)
}

pub fn fill_poly(
    out: &mut Vec<u8>,
    drawable: u32,
    gc: u32,
    shape: u8,
    coord_mode: u8,
    points: &[Point],
    big_requests: bool,
) -> Result<(), EncodeError> {
    check_u32_max("shape", u32::from(shape), 2)?;
    check_coord_mode(coord_mode)?;
    if points.is_empty() {
        return Err(EncodeError::InvalidValue {
            field: "points",
            value: 0,
        });
    }
    let mut req = RequestBuilder::new(out, 69, 0);
    req.word(drawable);
    req.word(gc);
    req.bytes_padded(&[shape, coord_mode, 0, 0]);
    encode_points(&mut req, points);
    req.finish(big_requests)
}

pub fn poly_fill_rectangle(
    out: &mut Vec<u8>,
    drawable: u32,
    gc: u32,
    rectangles: &[Rectangle],
    big_requests: bool,
) -> Result<(), EncodeError> {
    if rectangles.is_empty() {
        return Err(EncodeError::InvalidValue {
            field: "rectangles",
            value: 0,
        });
    }
    let mut req = RequestBuilder::new(out, 70, 0);
    req.word(drawable);
    req.word(gc);
    encode_rectangles(&mut req, rectangles);
    req.finish(big_requests)
}

pub fn poly_fill_arc(
    out: &mut Vec<u8>,
    drawable: u32,
    gc: u32,
    arcs: &[Arc],
    big_requests: bool,
) -> Result<(), EncodeError> {
    if arcs.is_empty() {
        return Err(EncodeError::InvalidValue {
            field: "arcs",
            value: 0,
        });
    }
    let mut req = RequestBuilder::new(out, 71, 0);
    req.word(drawable);
    req.word(gc);
    encode_arcs(&mut req, arcs);
    req.finish(big_requests)
}

pub fn image_text8(
    out: &mut Vec<u8>,
    drawable: u32,
    gc: u32,
    x: i16,
    y: i16,
    text: &[u8],
    big_requests: bool,
) -> Result<(), EncodeError> {
    if text.is_empty() || text.len() > 255 {
        return Err(EncodeError::FieldTooLong {
            field: "text",
            length: text.len(),
            max: 255,
        });
    }
    let mut req = RequestBuilder::new(out, 76, text.len() as u8);
    req.word(drawable);
    req.word(gc);
    req.pair_i16(x, y);
    req.bytes_padded(text);
    req.finish(big_requests)
}

pub fn image_text16(
    out: &mut Vec<u8>,
    drawable: u32,
    gc: u32,
    x: i16,
    y: i16,
    text: &[u16],
    big_requests: bool,
) -> Result<(), EncodeError> {
    if text.is_empty() || text.len() > 255 {
        return Err(EncodeError::FieldTooLong {
            field: "text",
            length: text.len(),
            max: 255,
        });
    }
    let mut bytes = Vec::with_capacity(text.len() * 2);
    for ch in text {
        bytes.extend_from_slice(&ch.to_be_bytes());
    }
    let mut req = RequestBuilder::new(out, 77, text.len() as u8);
    req.word(drawable);
    req.word(gc);
    req.pair_i16(x, y);
    req.bytes_padded(&bytes);
    req.finish(big_requests)
}

pub fn open_font(
    out: &mut Vec<u8>,
    fid: u32,
    name: &[u8],
    big_requests: bool,
) -> Result<(), EncodeError> {
    if name.is_empty() {
        return Err(EncodeError::InvalidValue {
            field: "name",
            value: 0,
        });
    }
    check_u16_len("name", name.len())?;
    let mut req = RequestBuilder::new(out, 45, 0);
    req.word(fid);
    req.pair_u16(name.len() as u16, 0);
    req.bytes_padded(name);
    req.finish(big_requests)
}

pub fn close_font(out: &mut Vec<u8>, font: u32, big_requests: bool) -> Result<(), EncodeError> {
    let mut req = RequestBuilder::new(out, 46, 0);
    req.word(font);
    req.finish(big_requests)
}

pub fn query_font(out: &mut Vec<u8>, font: u32, big_requests: bool) -> Result<(), EncodeError> {
    let mut req = RequestBuilder::new(out, 47, 0);
    req.word(font);
    req.finish(big_requests)
}

pub fn alloc_color(
    out: &mut Vec<u8>,
    cmap: u32,
    red: u16,
    green: u16,
    blue: u16,
    big_requests: bool,
) -> Result<(), EncodeError> {
    let mut req = RequestBuilder::new(out, 84, 0);
    req.word(cmap);
    req.pair_u16(red, green);
    req.pair_u16(blue, 0);
    req.finish(big_requests)
}

fn encode_named_color(
    out: &mut Vec<u8>,
    opcode: u8,
    cmap: u32,
    name: &[u8],
    big_requests: bool,
) -> Result<(), EncodeError> {
    if name.is_empty() {
        return Err(EncodeError::InvalidValue {
            field: "name",
            value: 0,
        });
    }
    check_u16_len("name", name.len())?;
    let mut req = RequestBuilder::new(out, opcode, 0);
    req.word(cmap);
    req.pair_u16(name.len() as u16, 0);
    req.bytes_padded(name);
    req.finish(big_requests)
}

pub fn alloc_named_color(
    out: &mut Vec<u8>,
    cmap: u32,
    name: &[u8],
    big_requests: bool,
) -> Result<(), EncodeError> {
    encode_named_color(out, 85, cmap, name, big_requests)
}

pub fn free_colors(
    out: &mut Vec<u8>,
    cmap: u32,
    plane_mask: u32,
    pixels: &[u32],
    big_requests: bool,
) -> Result<(), EncodeError> {
    if pixels.is_empty() {
        return Err(EncodeError::InvalidValue {
            field: "pixels",
            value: 0,
        });
    }
    let mut req = RequestBuilder::new(out, 88, 0);
    req.word(cmap);
    req.word(plane_mask);
    for pixel in pixels {
        req.word(*pixel);
    }
    req.finish(big_requests)
}

pub fn query_colors(
    out: &mut Vec<u8>,
    cmap: u32,
    pixels: &[u32],
    big_requests: bool,
) -> Result<(), EncodeError> {
    if pixels.is_empty() {
        return Err(EncodeError::InvalidValue {
            field: "pixels",
            value: 0,
        });
    }
    let mut req = RequestBuilder::new(out, 91, 0);
    req.word(cmap);
    for pixel in pixels {
        req.word(*pixel);
    }
    req.finish(big_requests)
}

pub fn lookup_color(
    out: &mut Vec<u8>,
    cmap: u32,
    name: &[u8],
    big_requests: bool,
) -> Result<(), EncodeError> {
    encode_named_color(out, 92, cmap, name, big_requests)
}

fn check_extension_opcode(opcode: u8) -> Result<(), EncodeError> {
    if opcode < 128 {
        return Err(EncodeError::InvalidValue {
            field: "extension_opcode",
            value: u64::from(opcode),
        });
    }
    Ok(())
}

fn check_shape_op(op: u8) -> Result<(), EncodeError> {
    check_u32_max("shape_op", u32::from(op), 4)
}

fn check_shape_kind(kind: u8) -> Result<(), EncodeError> {
    check_u32_max("shape_kind", u32::from(kind), 2)
}

pub fn shape_query_version(
    out: &mut Vec<u8>,
    opcode: u8,
    big_requests: bool,
) -> Result<(), EncodeError> {
    check_extension_opcode(opcode)?;
    RequestBuilder::new(out, opcode, 0).finish(big_requests)
}

pub fn shape_rectangles(
    out: &mut Vec<u8>,
    opcode: u8,
    op: u8,
    dest_kind: u8,
    ordering: u8,
    dest: u32,
    x_off: i16,
    y_off: i16,
    rectangles: &[Rectangle],
    big_requests: bool,
) -> Result<(), EncodeError> {
    check_extension_opcode(opcode)?;
    check_shape_op(op)?;
    check_shape_kind(dest_kind)?;
    check_u32_max("ordering", u32::from(ordering), 3)?;
    let mut req = RequestBuilder::new(out, opcode, 1);
    req.bytes_padded(&[op, dest_kind, ordering, 0]);
    req.word(dest);
    req.pair_i16(x_off, y_off);
    encode_rectangles(&mut req, rectangles);
    req.finish(big_requests)
}

pub fn shape_mask(
    out: &mut Vec<u8>,
    opcode: u8,
    op: u8,
    dest_kind: u8,
    dest: u32,
    x_off: i16,
    y_off: i16,
    src: u32,
    big_requests: bool,
) -> Result<(), EncodeError> {
    check_extension_opcode(opcode)?;
    check_shape_op(op)?;
    check_shape_kind(dest_kind)?;
    let mut req = RequestBuilder::new(out, opcode, 2);
    req.bytes_padded(&[op, dest_kind, 0, 0]);
    req.word(dest);
    req.pair_i16(x_off, y_off);
    req.word(src);
    req.finish(big_requests)
}

pub fn shape_combine(
    out: &mut Vec<u8>,
    opcode: u8,
    op: u8,
    dest_kind: u8,
    src_kind: u8,
    dest: u32,
    x_off: i16,
    y_off: i16,
    src: u32,
    big_requests: bool,
) -> Result<(), EncodeError> {
    check_extension_opcode(opcode)?;
    check_shape_op(op)?;
    check_shape_kind(dest_kind)?;
    check_shape_kind(src_kind)?;
    let mut req = RequestBuilder::new(out, opcode, 3);
    req.bytes_padded(&[op, dest_kind, src_kind, 0]);
    req.word(dest);
    req.pair_i16(x_off, y_off);
    req.word(src);
    req.finish(big_requests)
}

pub fn shape_offset(
    out: &mut Vec<u8>,
    opcode: u8,
    dest_kind: u8,
    dest: u32,
    x_off: i16,
    y_off: i16,
    big_requests: bool,
) -> Result<(), EncodeError> {
    check_extension_opcode(opcode)?;
    check_shape_kind(dest_kind)?;
    let mut req = RequestBuilder::new(out, opcode, 4);
    req.bytes_padded(&[dest_kind, 0, 0, 0]);
    req.word(dest);
    req.pair_i16(x_off, y_off);
    req.finish(big_requests)
}

pub fn shape_query_extents(
    out: &mut Vec<u8>,
    opcode: u8,
    window: u32,
    big_requests: bool,
) -> Result<(), EncodeError> {
    check_extension_opcode(opcode)?;
    let mut req = RequestBuilder::new(out, opcode, 5);
    req.word(window);
    req.finish(big_requests)
}

pub fn shape_select_input(
    out: &mut Vec<u8>,
    opcode: u8,
    window: u32,
    enable: bool,
    big_requests: bool,
) -> Result<(), EncodeError> {
    check_extension_opcode(opcode)?;
    let mut req = RequestBuilder::new(out, opcode, 6);
    req.word(window);
    req.bytes_padded(&[u8::from(enable), 0, 0, 0]);
    req.finish(big_requests)
}

pub fn shape_input_selected(
    out: &mut Vec<u8>,
    opcode: u8,
    window: u32,
    big_requests: bool,
) -> Result<(), EncodeError> {
    check_extension_opcode(opcode)?;
    let mut req = RequestBuilder::new(out, opcode, 7);
    req.word(window);
    req.finish(big_requests)
}

pub fn shape_get_rectangles(
    out: &mut Vec<u8>,
    opcode: u8,
    window: u32,
    kind: u8,
    big_requests: bool,
) -> Result<(), EncodeError> {
    check_extension_opcode(opcode)?;
    check_shape_kind(kind)?;
    let mut req = RequestBuilder::new(out, opcode, 8);
    req.word(window);
    req.bytes_padded(&[kind, 0, 0, 0]);
    req.finish(big_requests)
}

pub fn change_save_set(
    out: &mut Vec<u8>,
    mode: u8,
    window: u32,
    big_requests: bool,
) -> Result<(), EncodeError> {
    if mode > 1 {
        return Err(EncodeError::InvalidValue { field: "mode", value: u64::from(mode) });
    }
    let mut req = RequestBuilder::new(out, 6, mode);
    req.word(window);
    req.finish(big_requests)
}

pub fn grab_button(
    out: &mut Vec<u8>,
    owner_events: bool,
    grab_window: u32,
    event_mask: u16,
    pointer_mode: u8,
    keyboard_mode: u8,
    confine_to: u32,
    cursor: u32,
    button: u8,
    modifiers: u16,
    big_requests: bool,
) -> Result<(), EncodeError> {
    if pointer_mode > 1 || keyboard_mode > 1 {
        return Err(EncodeError::InvalidValue { field: "grab_mode", value: u64::from(pointer_mode) });
    }
    let mut req = RequestBuilder::new(out, 28, u8::from(owner_events));
    req.word(grab_window);
    req.pair_u16(event_mask, u16::from(pointer_mode) | (u16::from(keyboard_mode) << 8));
    req.word(confine_to);
    req.word(cursor);
    req.word(u32::from(button) | (u32::from(modifiers) << 16));
    req.finish(big_requests)
}

pub fn ungrab_button(
    out: &mut Vec<u8>,
    button: u8,
    grab_window: u32,
    modifiers: u16,
    big_requests: bool,
) -> Result<(), EncodeError> {
    let mut req = RequestBuilder::new(out, 29, button);
    req.word(grab_window);
    req.pair_u16(modifiers, 0);
    req.finish(big_requests)
}

pub fn grab_key(
    out: &mut Vec<u8>,
    owner_events: bool,
    grab_window: u32,
    modifiers: u16,
    key: u8,
    pointer_mode: u8,
    keyboard_mode: u8,
    big_requests: bool,
) -> Result<(), EncodeError> {
    if pointer_mode > 1 || keyboard_mode > 1 {
        return Err(EncodeError::InvalidValue { field: "grab_mode", value: u64::from(pointer_mode) });
    }
    let mut req = RequestBuilder::new(out, 33, u8::from(owner_events));
    req.word(grab_window);
    req.pair_u16(modifiers, u16::from(key) | (u16::from(pointer_mode) << 8));
    req.word(u32::from(keyboard_mode));
    req.finish(big_requests)
}

pub fn ungrab_key(
    out: &mut Vec<u8>,
    key: u8,
    grab_window: u32,
    modifiers: u16,
    big_requests: bool,
) -> Result<(), EncodeError> {
    let mut req = RequestBuilder::new(out, 34, key);
    req.word(grab_window);
    req.pair_u16(modifiers, 0);
    req.finish(big_requests)
}

pub fn allow_events(
    out: &mut Vec<u8>,
    mode: u8,
    time: u32,
    big_requests: bool,
) -> Result<(), EncodeError> {
    if mode > 5 {
        return Err(EncodeError::InvalidValue { field: "mode", value: u64::from(mode) });
    }
    let mut req = RequestBuilder::new(out, 35, mode);
    req.word(time);
    req.finish(big_requests)
}

pub fn create_glyph_cursor(
    out: &mut Vec<u8>,
    cursor: u32,
    source_font: u32,
    mask_font: u32,
    source_char: u16,
    mask_char: u16,
    fore_red: u16,
    fore_green: u16,
    fore_blue: u16,
    back_red: u16,
    back_green: u16,
    back_blue: u16,
    big_requests: bool,
) -> Result<(), EncodeError> {
    let mut req = RequestBuilder::new(out, 94, 0);
    req.word(cursor);
    req.word(source_font);
    req.word(mask_font);
    req.pair_u16(source_char, mask_char);
    req.pair_u16(fore_red, fore_green);
    req.pair_u16(fore_blue, back_red);
    req.pair_u16(back_green, back_blue);
    req.finish(big_requests)
}

pub fn free_cursor(out: &mut Vec<u8>, cursor: u32, big_requests: bool) -> Result<(), EncodeError> {
    let mut req = RequestBuilder::new(out, 95, 0);
    req.word(cursor);
    req.finish(big_requests)
}
