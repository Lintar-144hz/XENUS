//! X11 reply packet decoding.

use crate::error::{DecodeError, PacketKind};
use crate::graphics::{
    Rectangle, Rgb, ShapeExtentsReply, ShapeOrdering, ShapeRectanglesReply, ShapeVersion,
};
use crate::protocol::wire::Reader;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackingStore {
    NotUseful,
    WhenMapped,
    Always,
    Unknown(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowClass {
    CopyFromParent,
    InputOutput,
    InputOnly,
    Unknown(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapState {
    Unmapped,
    Unviewable,
    Viewable,
    Unknown(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropertyFormat {
    None,
    Bytes,
    Words,
    Longs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueryExtensionReply {
    pub sequence: u16,
    pub present: bool,
    pub major_opcode: u8,
    pub first_event: u8,
    pub first_error: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InternAtomReply {
    pub sequence: u16,
    pub atom: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GetAtomNameReply<'a> {
    pub sequence: u16,
    pub name: &'a [u8],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GetGeometryReply {
    pub sequence: u16,
    pub depth: u8,
    pub root: u32,
    pub x: i16,
    pub y: i16,
    pub width: u16,
    pub height: u16,
    pub border_width: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryTreeReply {
    pub sequence: u16,
    pub root: u32,
    pub parent: u32,
    pub children: Vec<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GetWindowAttributesReply {
    pub sequence: u16,
    pub backing_store: BackingStore,
    pub visual: u32,
    pub class: WindowClass,
    pub bit_gravity: u8,
    pub win_gravity: u8,
    pub backing_planes: u32,
    pub backing_pixel: u32,
    pub save_under: bool,
    pub map_installed: bool,
    pub map_state: MapState,
    pub override_redirect: bool,
    pub colormap: u32,
    pub all_event_masks: u32,
    pub your_event_mask: u32,
    pub do_not_propagate_mask: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GetPropertyReply<'a> {
    pub sequence: u16,
    pub property_type: u32,
    pub format: PropertyFormat,
    pub bytes_after: u32,
    pub data: &'a [u8],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GetSelectionOwnerReply {
    pub sequence: u16,
    pub owner: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueryPointerReply {
    pub sequence: u16,
    pub same_screen: bool,
    pub root: u32,
    pub child: u32,
    pub root_x: i16,
    pub root_y: i16,
    pub win_x: i16,
    pub win_y: i16,
    pub mask: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TranslateCoordsReply {
    pub sequence: u16,
    pub same_screen: bool,
    pub child: u32,
    pub dst_x: i16,
    pub dst_y: i16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GetInputFocusReply {
    pub sequence: u16,
    pub revert_to: u8,
    pub focus: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GetModifierMappingReply<'a> {
    pub sequence: u16,
    pub keycodes: &'a [u8],
}


#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GetKeyboardMappingReply<'a> {
    pub sequence: u16,
    pub keysyms_per_keycode: u8,
    pub keysyms: &'a [u8],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrabStatus {
    Success,
    AlreadyGrabbed,
    InvalidTime,
    NotViewable,
    Frozen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GrabReply {
    pub sequence: u16,
    pub status: GrabStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MappingStatus {
    Success,
    Busy,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetModifierMappingReply {
    pub sequence: u16,
    pub status: MappingStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BigRequestsEnableReply {
    pub sequence: u16,
    pub maximum_request_length: u32,
}

fn begin_reply(packet: &[u8]) -> Result<(u8, u16, u32, Reader<'_>), DecodeError> {
    if packet.len() < 32 {
        return Err(DecodeError::Truncated {
            packet: PacketKind::Reply,
            needed: 32,
            available: packet.len(),
        });
    }
    if packet[0] != 1 {
        return Err(DecodeError::InvalidPacketType {
            packet: PacketKind::Reply,
            value: packet[0],
        });
    }
    let mut r = Reader::new(packet, PacketKind::Reply);
    let _ = r.u8()?;
    let data = r.u8()?;
    let sequence = r.u16()?;
    let length_words = r.u32()?;
    let extra = usize::try_from(length_words)
        .ok()
        .and_then(|words| words.checked_mul(4))
        .ok_or(DecodeError::LengthOverflow {
            packet: PacketKind::Reply,
        })?;
    let expected = 32usize
        .checked_add(extra)
        .ok_or(DecodeError::LengthOverflow {
            packet: PacketKind::Reply,
        })?;
    if packet.len() != expected {
        return Err(DecodeError::InvalidLength {
            packet: PacketKind::Reply,
            expected,
            actual: packet.len(),
        });
    }
    Ok((data, sequence, length_words, r))
}

fn expect_words(
    packet: &[u8],
    actual_words: u32,
    expected_words: usize,
) -> Result<(), DecodeError> {
    let expected = expected_words
        .checked_mul(4)
        .and_then(|bytes| bytes.checked_add(32))
        .ok_or(DecodeError::LengthOverflow {
            packet: PacketKind::Reply,
        })?;
    if usize::try_from(actual_words).ok() != Some(expected_words) {
        return Err(DecodeError::InvalidLength {
            packet: PacketKind::Reply,
            expected,
            actual: packet.len(),
        });
    }
    Ok(())
}

fn bool_from_u8(field: &'static str, value: u8) -> Result<bool, DecodeError> {
    match value {
        0 => Ok(false),
        1 => Ok(true),
        other => Err(DecodeError::InvalidValue {
            field,
            value: u64::from(other),
        }),
    }
}

fn fixed_begin(
    packet: &[u8],
    expected_words: u32,
) -> Result<(u8, u16, Reader<'_>), DecodeError> {
    let (data, sequence, length_words, r) = begin_reply(packet)?;
    expect_words(packet, length_words, expected_words as usize)?;
    Ok((data, sequence, r))
}

pub fn decode_big_requests_enable_reply(
    packet: &[u8],
) -> Result<BigRequestsEnableReply, DecodeError> {
    let (_data, sequence, mut r) = fixed_begin(packet, 0)?;
    let maximum_request_length = r.u32()?;
    if maximum_request_length < crate::protocol::request::BIG_REQUEST_HEADER_WORDS {
        return Err(DecodeError::InvalidValue {
            field: "maximum_request_length",
            value: u64::from(maximum_request_length),
        });
    }
    Ok(BigRequestsEnableReply {
        sequence,
        maximum_request_length,
    })
}

pub fn decode_query_extension_reply(packet: &[u8]) -> Result<QueryExtensionReply, DecodeError> {
    let (_data, sequence, mut r) = fixed_begin(packet, 0)?;
    let present = bool_from_u8("present", r.u8()?)?;
    let major_opcode = r.u8()?;
    let first_event = r.u8()?;
    let first_error = r.u8()?;
    Ok(QueryExtensionReply {
        sequence,
        present,
        major_opcode,
        first_event,
        first_error,
    })
}

pub fn decode_intern_atom_reply(packet: &[u8]) -> Result<InternAtomReply, DecodeError> {
    let (_data, sequence, mut r) = fixed_begin(packet, 0)?;
    let atom = r.u32()?;
    Ok(InternAtomReply { sequence, atom })
}

pub fn decode_get_atom_name_reply(packet: &[u8]) -> Result<GetAtomNameReply<'_>, DecodeError> {
    let (_data, sequence, length_words, mut r) = begin_reply(packet)?;
    let name_len = usize::from(r.u16()?);
    r.skip(2)?;
    let required_words = name_len
        .checked_add(3)
        .ok_or(DecodeError::LengthOverflow {
            packet: PacketKind::Reply,
        })?
        / 4;
    expect_words(packet, length_words, required_words)?;
    let end = 32usize
        .checked_add(name_len)
        .ok_or(DecodeError::LengthOverflow {
            packet: PacketKind::Reply,
        })?;
    let name = packet
        .get(32..end)
        .ok_or(DecodeError::InvalidLength {
            packet: PacketKind::Reply,
            expected: end,
            actual: packet.len(),
        })?;
    Ok(GetAtomNameReply { sequence, name })
}

pub fn decode_get_geometry_reply(packet: &[u8]) -> Result<GetGeometryReply, DecodeError> {
    let (depth, sequence, mut r) = fixed_begin(packet, 0)?;
    let root = r.u32()?;
    let x = r.i16()?;
    let y = r.i16()?;
    let width = r.u16()?;
    let height = r.u16()?;
    let border_width = r.u16()?;
    Ok(GetGeometryReply {
        sequence,
        depth,
        root,
        x,
        y,
        width,
        height,
        border_width,
    })
}

pub fn decode_query_tree_reply(packet: &[u8]) -> Result<QueryTreeReply, DecodeError> {
    let (_data, sequence, length_words, mut r) = begin_reply(packet)?;
    let root = r.u32()?;
    let parent = r.u32()?;
    let nchildren = usize::from(r.u16()?);
    r.skip(14)?;
    expect_words(packet, length_words, nchildren)?;
    let mut children = Vec::with_capacity(nchildren);
    for chunk in packet[32..].chunks_exact(4) {
        children.push(u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
    }
    Ok(QueryTreeReply {
        sequence,
        root,
        parent,
        children,
    })
}

pub fn decode_get_window_attributes_reply(
    packet: &[u8],
) -> Result<GetWindowAttributesReply, DecodeError> {
    let (backing_store, sequence, mut r) = fixed_begin(packet, 3)?;
    let backing_store = match backing_store {
        0 => BackingStore::NotUseful,
        1 => BackingStore::WhenMapped,
        2 => BackingStore::Always,
        other => {
            return Err(DecodeError::InvalidValue {
                field: "backing_store",
                value: u64::from(other),
            });
        }
    };
    let visual = r.u32()?;
    let class = match r.u16()? {
        0 => WindowClass::CopyFromParent,
        1 => WindowClass::InputOutput,
        2 => WindowClass::InputOnly,
        other => WindowClass::Unknown(other),
    };
    let bit_gravity = r.u8()?;
    if bit_gravity > 10 {
        return Err(DecodeError::InvalidValue {
            field: "bit_gravity",
            value: u64::from(bit_gravity),
        });
    }
    let win_gravity = r.u8()?;
    if win_gravity > 10 {
        return Err(DecodeError::InvalidValue {
            field: "win_gravity",
            value: u64::from(win_gravity),
        });
    }
    let backing_planes = r.u32()?;
    let backing_pixel = r.u32()?;
    let save_under = r.bool_u8("save_under")?;
    let map_installed = r.bool_u8("map_installed")?;
    let map_state = match r.u8()? {
        0 => MapState::Unmapped,
        1 => MapState::Unviewable,
        2 => MapState::Viewable,
        other => {
            return Err(DecodeError::InvalidValue {
                field: "map_state",
                value: u64::from(other),
            });
        }
    };
    let override_redirect = r.bool_u8("override_redirect")?;
    let colormap = r.u32()?;
    let all_event_masks = r.u32()?;
    let your_event_mask = r.u32()?;
    let do_not_propagate_mask = r.u16()?;
    Ok(GetWindowAttributesReply {
        sequence,
        backing_store,
        visual,
        class,
        bit_gravity,
        win_gravity,
        backing_planes,
        backing_pixel,
        save_under,
        map_installed,
        map_state,
        override_redirect,
        colormap,
        all_event_masks,
        your_event_mask,
        do_not_propagate_mask,
    })
}

pub fn decode_get_property_reply(packet: &[u8]) -> Result<GetPropertyReply<'_>, DecodeError> {
    let (format_byte, sequence, length_words, mut r) = begin_reply(packet)?;
    let (format, unit) = match format_byte {
        0 => (PropertyFormat::None, 0usize),
        8 => (PropertyFormat::Bytes, 1usize),
        16 => (PropertyFormat::Words, 2usize),
        32 => (PropertyFormat::Longs, 4usize),
        other => {
            return Err(DecodeError::InvalidValue {
                field: "format",
                value: u64::from(other),
            });
        }
    };
    let property_type = r.u32()?;
    let bytes_after = r.u32()?;
    let value_len = r.u32()?;
    r.skip(12)?;
    if format == PropertyFormat::None {
        if property_type != 0 {
            return Err(DecodeError::InvalidValue {
                field: "property_type",
                value: u64::from(property_type),
            });
        }
        if bytes_after != 0 {
            return Err(DecodeError::InvalidValue {
                field: "bytes_after",
                value: u64::from(bytes_after),
            });
        }
        if value_len != 0 {
            return Err(DecodeError::InvalidValue {
                field: "value_length",
                value: u64::from(value_len),
            });
        }
    }
    let value_bytes = usize::try_from(value_len)
        .ok()
        .and_then(|items| items.checked_mul(unit))
        .ok_or(DecodeError::LengthOverflow {
            packet: PacketKind::Reply,
        })?;
    let required_words = value_bytes
        .checked_add(3)
        .ok_or(DecodeError::LengthOverflow {
            packet: PacketKind::Reply,
        })?
        / 4;
    expect_words(packet, length_words, required_words)?;
    let end = 32usize
        .checked_add(value_bytes)
        .ok_or(DecodeError::LengthOverflow {
            packet: PacketKind::Reply,
        })?;
    let data = packet.get(32..end).ok_or(DecodeError::InvalidLength {
        packet: PacketKind::Reply,
        expected: end,
        actual: packet.len(),
    })?;
    Ok(GetPropertyReply {
        sequence,
        property_type,
        format,
        bytes_after,
        data,
    })
}

pub fn decode_get_selection_owner_reply(
    packet: &[u8],
) -> Result<GetSelectionOwnerReply, DecodeError> {
    let (_data, sequence, mut r) = fixed_begin(packet, 0)?;
    let owner = r.u32()?;
    Ok(GetSelectionOwnerReply { sequence, owner })
}

pub fn decode_query_pointer_reply(packet: &[u8]) -> Result<QueryPointerReply, DecodeError> {
    let (same_screen, sequence, mut r) = fixed_begin(packet, 0)?;
    let same_screen = bool_from_u8("same_screen", same_screen)?;
    let root = r.u32()?;
    let child = r.u32()?;
    let root_x = r.i16()?;
    let root_y = r.i16()?;
    let win_x = r.i16()?;
    let win_y = r.i16()?;
    let mask = r.u16()?;
    if mask & !0x1fff != 0 {
        return Err(DecodeError::InvalidValue {
            field: "mask",
            value: u64::from(mask),
        });
    }
    Ok(QueryPointerReply {
        sequence,
        same_screen,
        root,
        child,
        root_x,
        root_y,
        win_x,
        win_y,
        mask,
    })
}

pub fn decode_translate_coords_reply(
    packet: &[u8],
) -> Result<TranslateCoordsReply, DecodeError> {
    let (same_screen, sequence, mut r) = fixed_begin(packet, 0)?;
    let same_screen = bool_from_u8("same_screen", same_screen)?;
    let child = r.u32()?;
    let dst_x = r.i16()?;
    let dst_y = r.i16()?;
    Ok(TranslateCoordsReply {
        sequence,
        same_screen,
        child,
        dst_x,
        dst_y,
    })
}

pub fn decode_get_input_focus_reply(packet: &[u8]) -> Result<GetInputFocusReply, DecodeError> {
    let (revert_to, sequence, mut r) = fixed_begin(packet, 0)?;
    if revert_to > 2 {
        return Err(DecodeError::InvalidValue {
            field: "revert_to",
            value: u64::from(revert_to),
        });
    }
    let focus = r.u32()?;
    Ok(GetInputFocusReply {
        sequence,
        revert_to,
        focus,
    })
}

pub fn decode_get_modifier_mapping_reply(
    packet: &[u8],
) -> Result<GetModifierMappingReply<'_>, DecodeError> {
    let (keycodes_per_modifier, sequence, length_words, _r) = begin_reply(packet)?;
    let keycode_bytes = usize::from(keycodes_per_modifier)
        .checked_mul(8)
        .ok_or(DecodeError::LengthOverflow {
            packet: PacketKind::Reply,
        })?;
    let required_words = keycode_bytes / 4;
    expect_words(packet, length_words, required_words)?;
    let end = 32usize
        .checked_add(keycode_bytes)
        .ok_or(DecodeError::LengthOverflow {
            packet: PacketKind::Reply,
        })?;
    let keycodes = packet
        .get(32..end)
        .ok_or(DecodeError::InvalidLength {
            packet: PacketKind::Reply,
            expected: end,
            actual: packet.len(),
        })?;
    Ok(GetModifierMappingReply { sequence, keycodes })
}


pub fn decode_get_keyboard_mapping_reply(
    packet: &[u8],
) -> Result<GetKeyboardMappingReply<'_>, DecodeError> {
    let (keysyms_per_keycode, sequence, length_words, _r) = begin_reply(packet)?;
    if keysyms_per_keycode == 0 {
        return Err(DecodeError::InvalidValue {
            field: "keysyms_per_keycode",
            value: 0,
        });
    }
    if length_words == 0 || length_words % u32::from(keysyms_per_keycode) != 0 {
        return Err(DecodeError::InvalidValue {
            field: "length_words",
            value: u64::from(length_words),
        });
    }
    // A GetKeyboardMapping request can ask for at most 255 keycodes, so a
    // well-formed reply cannot contain more than 255 keysyms-per-keycode rows.
    if length_words / u32::from(keysyms_per_keycode) > 255 {
        return Err(DecodeError::InvalidValue {
            field: "length_words",
            value: u64::from(length_words),
        });
    }
    Ok(GetKeyboardMappingReply {
        sequence,
        keysyms_per_keycode,
        keysyms: &packet[32..],
    })
}

fn decode_grab_reply(packet: &[u8]) -> Result<GrabReply, DecodeError> {
    let (status, sequence, _r) = fixed_begin(packet, 0)?;
    let status = match status {
        0 => GrabStatus::Success,
        1 => GrabStatus::AlreadyGrabbed,
        2 => GrabStatus::InvalidTime,
        3 => GrabStatus::NotViewable,
        4 => GrabStatus::Frozen,
        value => {
            return Err(DecodeError::InvalidValue {
                field: "status",
                value: u64::from(value),
            })
        }
    };
    Ok(GrabReply { sequence, status })
}

pub fn decode_grab_keyboard_reply(packet: &[u8]) -> Result<GrabReply, DecodeError> {
    decode_grab_reply(packet)
}

pub fn decode_grab_pointer_reply(packet: &[u8]) -> Result<GrabReply, DecodeError> {
    decode_grab_reply(packet)
}

pub fn decode_set_modifier_mapping_reply(
    packet: &[u8],
) -> Result<SetModifierMappingReply, DecodeError> {
    let (status, sequence, _r) = fixed_begin(packet, 0)?;
    let status = match status {
        0 => MappingStatus::Success,
        1 => MappingStatus::Busy,
        2 => MappingStatus::Failed,
        value => {
            return Err(DecodeError::InvalidValue {
                field: "status",
                value: u64::from(value),
            })
        }
    };
    Ok(SetModifierMappingReply { sequence, status })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AllocColorReply {
    pub sequence: u16,
    pub red: u16,
    pub green: u16,
    pub blue: u16,
    pub pixel: u32,
}

pub fn decode_alloc_color_reply(packet: &[u8]) -> Result<AllocColorReply, DecodeError> {
    let (_data, sequence, mut r) = fixed_begin(packet, 0)?;
    let red = r.u16()?;
    let green = r.u16()?;
    let blue = r.u16()?;
    r.skip(2)?;
    let pixel = r.u32()?;
    r.skip(12)?;
    Ok(AllocColorReply {
        sequence,
        red,
        green,
        blue,
        pixel,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AllocNamedColorReply {
    pub sequence: u16,
    pub pixel: u32,
    pub exact: Rgb,
    pub visual: Rgb,
}

pub fn decode_alloc_named_color_reply(
    packet: &[u8],
) -> Result<AllocNamedColorReply, DecodeError> {
    let (_data, sequence, mut r) = fixed_begin(packet, 0)?;
    let pixel = r.u32()?;
    let exact = Rgb {
        red: r.u16()?,
        green: r.u16()?,
        blue: r.u16()?,
    };
    let visual = Rgb {
        red: r.u16()?,
        green: r.u16()?,
        blue: r.u16()?,
    };
    r.skip(8)?;
    Ok(AllocNamedColorReply {
        sequence,
        pixel,
        exact,
        visual,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LookupColorReply {
    pub sequence: u16,
    pub exact: Rgb,
    pub visual: Rgb,
}

pub fn decode_lookup_color_reply(packet: &[u8]) -> Result<LookupColorReply, DecodeError> {
    let (_data, sequence, mut r) = fixed_begin(packet, 0)?;
    let exact = Rgb {
        red: r.u16()?,
        green: r.u16()?,
        blue: r.u16()?,
    };
    let visual = Rgb {
        red: r.u16()?,
        green: r.u16()?,
        blue: r.u16()?,
    };
    r.skip(12)?;
    Ok(LookupColorReply {
        sequence,
        exact,
        visual,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryColorsReply {
    pub sequence: u16,
    pub colors: Vec<Rgb>,
}

pub fn decode_query_colors_reply(packet: &[u8]) -> Result<QueryColorsReply, DecodeError> {
    let (_data, sequence, length_words, mut r) = begin_reply(packet)?;
    let n_colors = r.u16()?;
    r.skip(2 + 20)?;
    let expected_words = usize::from(n_colors)
        .checked_mul(2)
        .ok_or(DecodeError::LengthOverflow {
            packet: PacketKind::Reply,
        })?;
    expect_words(packet, length_words, expected_words)?;
    let mut colors = Vec::with_capacity(usize::from(n_colors));
    for _ in 0..n_colors {
        let red = r.u16()?;
        let green = r.u16()?;
        let blue = r.u16()?;
        r.skip(2)?;
        colors.push(Rgb { red, green, blue });
    }
    Ok(QueryColorsReply { sequence, colors })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GetImageReply<'a> {
    pub sequence: u16,
    pub depth: u8,
    pub visual: u32,
    pub data: &'a [u8],
}

pub fn decode_get_image_reply(packet: &[u8]) -> Result<GetImageReply<'_>, DecodeError> {
    let (depth, sequence, _length_words, mut r) = begin_reply(packet)?;
    if depth == 0 {
        return Err(DecodeError::InvalidValue {
            field: "depth",
            value: 0,
        });
    }
    let visual = r.u32()?;
    r.skip(20)?;
    Ok(GetImageReply {
        sequence,
        depth,
        visual,
        data: &packet[32..],
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CharInfo {
    pub left_side_bearing: i16,
    pub right_side_bearing: i16,
    pub character_width: i16,
    pub ascent: i16,
    pub descent: i16,
    pub attributes: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FontProp {
    pub name: u32,
    pub value: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontDrawDirection {
    LeftToRight,
    RightToLeft,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryFontReply {
    pub sequence: u16,
    pub min_bounds: CharInfo,
    pub max_bounds: CharInfo,
    pub min_char_or_byte2: u16,
    pub max_char_or_byte2: u16,
    pub default_char: u16,
    pub draw_direction: FontDrawDirection,
    pub min_byte1: u8,
    pub max_byte1: u8,
    pub all_chars_exist: bool,
    pub font_ascent: i16,
    pub font_descent: i16,
    pub properties: Vec<FontProp>,
    pub char_infos: Vec<CharInfo>,
}

fn decode_char_info(r: &mut Reader<'_>) -> Result<CharInfo, DecodeError> {
    Ok(CharInfo {
        left_side_bearing: r.i16()?,
        right_side_bearing: r.i16()?,
        character_width: r.i16()?,
        ascent: r.i16()?,
        descent: r.i16()?,
        attributes: r.u16()?,
    })
}

pub fn decode_query_font_reply(packet: &[u8]) -> Result<QueryFontReply, DecodeError> {
    let (_data, sequence, length_words, mut r) = begin_reply(packet)?;
    let min_bounds = decode_char_info(&mut r)?;
    r.skip(4)?;
    let max_bounds = decode_char_info(&mut r)?;
    r.skip(4)?;
    let min_char_or_byte2 = r.u16()?;
    let max_char_or_byte2 = r.u16()?;
    let default_char = r.u16()?;
    let n_font_props = r.u16()?;
    let draw_direction = match r.u8()? {
        0 => FontDrawDirection::LeftToRight,
        1 => FontDrawDirection::RightToLeft,
        value => {
            return Err(DecodeError::InvalidValue {
                field: "draw_direction",
                value: u64::from(value),
            })
        }
    };
    let min_byte1 = r.u8()?;
    let max_byte1 = r.u8()?;
    let all_chars_exist = r.bool_u8("all_chars_exist")?;
    let font_ascent = r.i16()?;
    let font_descent = r.i16()?;
    let n_char_infos = r.u32()?;
    let n_char_infos = usize::try_from(n_char_infos).map_err(|_| DecodeError::LengthOverflow {
        packet: PacketKind::Reply,
    })?;
    let props_words = usize::from(n_font_props)
        .checked_mul(2)
        .ok_or(DecodeError::LengthOverflow {
            packet: PacketKind::Reply,
        })?;
    let char_words = n_char_infos
        .checked_mul(3)
        .ok_or(DecodeError::LengthOverflow {
            packet: PacketKind::Reply,
        })?;
    let expected_words = 7usize
        .checked_add(props_words)
        .and_then(|words| words.checked_add(char_words))
        .ok_or(DecodeError::LengthOverflow {
            packet: PacketKind::Reply,
        })?;
    expect_words(packet, length_words, expected_words)?;
    let mut properties = Vec::with_capacity(usize::from(n_font_props));
    for _ in 0..n_font_props {
        properties.push(FontProp {
            name: r.u32()?,
            value: r.u32()?,
        });
    }
    let mut char_infos = Vec::with_capacity(n_char_infos.min(4096));
    for _ in 0..n_char_infos {
        char_infos.push(decode_char_info(&mut r)?);
    }
    Ok(QueryFontReply {
        sequence,
        min_bounds,
        max_bounds,
        min_char_or_byte2,
        max_char_or_byte2,
        default_char,
        draw_direction,
        min_byte1,
        max_byte1,
        all_chars_exist,
        font_ascent,
        font_descent,
        properties,
        char_infos,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct XkbUseExtensionReply {
    pub sequence: u16,
    pub supported: bool,
    pub server_major: u16,
    pub server_minor: u16,
}

pub fn decode_xkb_use_extension_reply(
    packet: &[u8],
) -> Result<XkbUseExtensionReply, DecodeError> {
    let (data, sequence, mut r) = fixed_begin(packet, 0)?;
    let supported = bool_from_u8("supported", data)?;
    let server_major = r.u16()?;
    let server_minor = r.u16()?;
    r.skip(20)?;
    if !supported && (server_major != 0 || server_minor != 0) {
        return Err(DecodeError::InvalidValue {
            field: "supported",
            value: 0,
        });
    }
    Ok(XkbUseExtensionReply {
        sequence,
        supported,
        server_major,
        server_minor,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShapeQueryVersionReply {
    pub sequence: u16,
    pub version: ShapeVersion,
}

pub fn decode_shape_query_version_reply(
    packet: &[u8],
) -> Result<ShapeQueryVersionReply, DecodeError> {
    let (_data, sequence, mut r) = fixed_begin(packet, 0)?;
    let major = r.u16()?;
    let minor = r.u16()?;
    r.skip(20)?;
    Ok(ShapeQueryVersionReply {
        sequence,
        version: ShapeVersion { major, minor },
    })
}

pub fn decode_shape_query_extents_reply(
    packet: &[u8],
) -> Result<ShapeExtentsReply, DecodeError> {
    let (_data, sequence, mut r) = fixed_begin(packet, 0)?;
    let bounding_shaped = r.bool_u8("bounding_shaped")?;
    let clip_shaped = r.bool_u8("clip_shaped")?;
    r.skip(2)?;
    let bounding = Rectangle {
        x: r.i16()?,
        y: r.i16()?,
        width: r.u16()?,
        height: r.u16()?,
    };
    let clip = Rectangle {
        x: r.i16()?,
        y: r.i16()?,
        width: r.u16()?,
        height: r.u16()?,
    };
    r.skip(4)?;
    Ok(ShapeExtentsReply {
        sequence,
        bounding_shaped,
        clip_shaped,
        bounding,
        clip,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShapeInputSelectedReply {
    pub sequence: u16,
    pub enabled: bool,
}

pub fn decode_shape_input_selected_reply(
    packet: &[u8],
) -> Result<ShapeInputSelectedReply, DecodeError> {
    let (enabled, sequence, _r) = fixed_begin(packet, 0)?;
    Ok(ShapeInputSelectedReply {
        sequence,
        enabled: bool_from_u8("enabled", enabled)?,
    })
}

pub fn decode_shape_get_rectangles_reply(
    packet: &[u8],
) -> Result<ShapeRectanglesReply, DecodeError> {
    let (ordering, sequence, length_words, mut r) = begin_reply(packet)?;
    let ordering = ShapeOrdering::from_raw(ordering).ok_or(DecodeError::InvalidValue {
        field: "ordering",
        value: u64::from(ordering),
    })?;
    let n_rects = r.u32()?;
    r.skip(20)?;
    let n_rects = usize::try_from(n_rects).map_err(|_| DecodeError::LengthOverflow {
        packet: PacketKind::Reply,
    })?;
    let expected_words = n_rects.checked_mul(2).ok_or(DecodeError::LengthOverflow {
        packet: PacketKind::Reply,
    })?;
    expect_words(packet, length_words, expected_words)?;
    let mut rectangles = Vec::with_capacity(n_rects.min(4096));
    for _ in 0..n_rects {
        rectangles.push(Rectangle {
            x: r.i16()?,
            y: r.i16()?,
            width: r.u16()?,
            height: r.u16()?,
        });
    }
    Ok(ShapeRectanglesReply {
        sequence,
        ordering,
        rectangles,
    })
}
