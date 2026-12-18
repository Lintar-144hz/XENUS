//! Typed X11 wire event decoding.
//!
//! These types mirror the 32-byte wire layout (plus GenericEvent extra data),
//! not Xlib's C `XEvent` union.  A C adapter must convert explicitly.

use crate::error::{DecodeError, PacketKind};
use crate::protocol::wire::Reader;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotifyDetail {
    Ancestor,
    Virtual,
    Inferior,
    Nonlinear,
    NonlinearVirtual,
    Pointer,
    PointerRoot,
    None,
    Unknown(u8),
}

impl NotifyDetail {
    pub const fn raw(self) -> u8 {
        match self {
            Self::Ancestor => 0,
            Self::Virtual => 1,
            Self::Inferior => 2,
            Self::Nonlinear => 3,
            Self::NonlinearVirtual => 4,
            Self::Pointer => 5,
            Self::PointerRoot => 6,
            Self::None => 7,
            Self::Unknown(v) => v,
        }
    }
    fn from_u8(value: u8) -> Self {
        match value {
            0 => Self::Ancestor,
            1 => Self::Virtual,
            2 => Self::Inferior,
            3 => Self::Nonlinear,
            4 => Self::NonlinearVirtual,
            5 => Self::Pointer,
            6 => Self::PointerRoot,
            7 => Self::None,
            other => Self::Unknown(other),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotifyMode {
    Normal,
    Grab,
    Ungrab,
    WhileGrabbed,
    Unknown(u8),
}

impl NotifyMode {
    pub const fn raw(self) -> u8 {
        match self {
            Self::Normal => 0,
            Self::Grab => 1,
            Self::Ungrab => 2,
            Self::WhileGrabbed => 3,
            Self::Unknown(v) => v,
        }
    }
    fn from_u8(value: u8) -> Self {
        match value {
            0 => Self::Normal,
            1 => Self::Grab,
            2 => Self::Ungrab,
            3 => Self::WhileGrabbed,
            other => Self::Unknown(other),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisibilityState {
    Unobscured,
    PartiallyObscured,
    FullyObscured,
    Unknown(u8),
}

impl VisibilityState {
    pub const fn raw(self) -> u8 {
        match self {
            Self::Unobscured => 0,
            Self::PartiallyObscured => 1,
            Self::FullyObscured => 2,
            Self::Unknown(v) => v,
        }
    }
    fn from_u8(value: u8) -> Self {
        match value {
            0 => Self::Unobscured,
            1 => Self::PartiallyObscured,
            2 => Self::FullyObscured,
            other => Self::Unknown(other),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropertyState {
    NewValue,
    Deleted,
    Unknown(u8),
}

impl PropertyState {
    pub const fn raw(self) -> u8 {
        match self {
            Self::NewValue => 0,
            Self::Deleted => 1,
            Self::Unknown(v) => v,
        }
    }
    fn from_u8(value: u8) -> Self {
        match value {
            0 => Self::NewValue,
            1 => Self::Deleted,
            other => Self::Unknown(other),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColormapState {
    Uninstalled,
    Installed,
    Unknown(u8),
}

impl ColormapState {
    pub const fn raw(self) -> u8 {
        match self {
            Self::Uninstalled => 0,
            Self::Installed => 1,
            Self::Unknown(v) => v,
        }
    }
    fn from_u8(value: u8) -> Self {
        match value {
            0 => Self::Uninstalled,
            1 => Self::Installed,
            other => Self::Unknown(other),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MappingRequest {
    Modifier,
    Keyboard,
    Pointer,
    Unknown(u8),
}

impl MappingRequest {
    fn from_u8(value: u8) -> Self {
        match value {
            0 => Self::Modifier,
            1 => Self::Keyboard,
            2 => Self::Pointer,
            other => Self::Unknown(other),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CirculatePlace {
    Top,
    Bottom,
    Unknown(u8),
}

impl CirculatePlace {
    pub const fn raw(self) -> u8 {
        match self {
            Self::Top => 0,
            Self::Bottom => 1,
            Self::Unknown(v) => v,
        }
    }
    fn from_u8(value: u8) -> Self {
        match value {
            0 => Self::Top,
            1 => Self::Bottom,
            other => Self::Unknown(other),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StackMode {
    Above,
    Below,
    TopIf,
    BottomIf,
    Opposite,
    Unknown(u8),
}

impl StackMode {
    pub const fn raw(self) -> u8 {
        match self {
            Self::Above => 0,
            Self::Below => 1,
            Self::TopIf => 2,
            Self::BottomIf => 3,
            Self::Opposite => 4,
            Self::Unknown(v) => v,
        }
    }
    fn from_u8(value: u8) -> Self {
        match value {
            0 => Self::Above,
            1 => Self::Below,
            2 => Self::TopIf,
            3 => Self::BottomIf,
            4 => Self::Opposite,
            other => Self::Unknown(other),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyEvent {
    pub send_event: bool,
    pub detail: u8,
    pub sequence: u16,
    pub time: u32,
    pub root: u32,
    pub event: u32,
    pub child: u32,
    pub root_x: i16,
    pub root_y: i16,
    pub event_x: i16,
    pub event_y: i16,
    pub state: u16,
    pub same_screen: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ButtonEvent {
    pub send_event: bool,
    pub detail: u8,
    pub sequence: u16,
    pub time: u32,
    pub root: u32,
    pub event: u32,
    pub child: u32,
    pub root_x: i16,
    pub root_y: i16,
    pub event_x: i16,
    pub event_y: i16,
    pub state: u16,
    pub same_screen: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MotionEvent {
    pub send_event: bool,
    pub detail: u8,
    pub sequence: u16,
    pub time: u32,
    pub root: u32,
    pub event: u32,
    pub child: u32,
    pub root_x: i16,
    pub root_y: i16,
    pub event_x: i16,
    pub event_y: i16,
    pub state: u16,
    pub same_screen: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CrossingEvent {
    pub send_event: bool,
    pub detail: NotifyDetail,
    pub sequence: u16,
    pub time: u32,
    pub root: u32,
    pub event: u32,
    pub child: u32,
    pub root_x: i16,
    pub root_y: i16,
    pub event_x: i16,
    pub event_y: i16,
    pub state: u16,
    pub mode: NotifyMode,
    pub focus: bool,
    pub same_screen: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FocusEvent {
    pub send_event: bool,
    pub detail: NotifyDetail,
    pub sequence: u16,
    pub event: u32,
    pub mode: NotifyMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeymapEvent {
    pub send_event: bool,
    pub keys: [u8; 31],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExposeEvent {
    pub send_event: bool,
    pub sequence: u16,
    pub window: u32,
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
    pub count: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GraphicsExposeEvent {
    pub send_event: bool,
    pub sequence: u16,
    pub drawable: u32,
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
    pub minor_opcode: u16,
    pub count: u16,
    pub major_opcode: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoExposeEvent {
    pub send_event: bool,
    pub sequence: u16,
    pub drawable: u32,
    pub minor_opcode: u16,
    pub major_opcode: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisibilityEvent {
    pub send_event: bool,
    pub sequence: u16,
    pub window: u32,
    pub state: VisibilityState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CreateNotifyEvent {
    pub send_event: bool,
    pub sequence: u16,
    pub parent: u32,
    pub window: u32,
    pub x: i16,
    pub y: i16,
    pub width: u16,
    pub height: u16,
    pub border_width: u16,
    pub override_redirect: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DestroyNotifyEvent {
    pub send_event: bool,
    pub sequence: u16,
    pub event: u32,
    pub window: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnmapNotifyEvent {
    pub send_event: bool,
    pub sequence: u16,
    pub event: u32,
    pub window: u32,
    pub from_configure: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapNotifyEvent {
    pub send_event: bool,
    pub sequence: u16,
    pub event: u32,
    pub window: u32,
    pub override_redirect: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapRequestEvent {
    pub send_event: bool,
    pub sequence: u16,
    pub parent: u32,
    pub window: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReparentNotifyEvent {
    pub send_event: bool,
    pub sequence: u16,
    pub event: u32,
    pub window: u32,
    pub parent: u32,
    pub x: i16,
    pub y: i16,
    pub override_redirect: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfigureNotifyEvent {
    pub send_event: bool,
    pub sequence: u16,
    pub event: u32,
    pub window: u32,
    pub above_sibling: u32,
    pub x: i16,
    pub y: i16,
    pub width: u16,
    pub height: u16,
    pub border_width: u16,
    pub override_redirect: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfigureRequestEvent {
    pub send_event: bool,
    pub sequence: u16,
    pub parent: u32,
    pub window: u32,
    pub sibling: u32,
    pub x: i16,
    pub y: i16,
    pub width: u16,
    pub height: u16,
    pub border_width: u16,
    pub value_mask: u16,
    pub stack_mode: StackMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GravityNotifyEvent {
    pub send_event: bool,
    pub sequence: u16,
    pub event: u32,
    pub window: u32,
    pub x: i16,
    pub y: i16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResizeRequestEvent {
    pub send_event: bool,
    pub sequence: u16,
    pub window: u32,
    pub width: u16,
    pub height: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CirculateNotifyEvent {
    pub send_event: bool,
    pub sequence: u16,
    pub event: u32,
    pub window: u32,
    pub place: CirculatePlace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CirculateRequestEvent {
    pub send_event: bool,
    pub sequence: u16,
    pub parent: u32,
    pub window: u32,
    pub place: CirculatePlace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PropertyNotifyEvent {
    pub send_event: bool,
    pub sequence: u16,
    pub window: u32,
    pub atom: u32,
    pub time: u32,
    pub state: PropertyState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionClearEvent {
    pub send_event: bool,
    pub sequence: u16,
    pub time: u32,
    pub owner: u32,
    pub selection: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionRequestEvent {
    pub send_event: bool,
    pub sequence: u16,
    pub time: u32,
    pub owner: u32,
    pub requestor: u32,
    pub selection: u32,
    pub target: u32,
    pub property: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionNotifyEvent {
    pub send_event: bool,
    pub sequence: u16,
    pub time: u32,
    pub requestor: u32,
    pub selection: u32,
    pub target: u32,
    pub property: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColormapNotifyEvent {
    pub send_event: bool,
    pub sequence: u16,
    pub window: u32,
    pub colormap: u32,
    pub new: bool,
    pub state: ColormapState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientMessageData {
    Bytes([u8; 20]),
    Shorts([u16; 10]),
    Longs([u32; 5]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientMessageEvent {
    pub send_event: bool,
    pub sequence: u16,
    pub window: u32,
    pub message_type: u32,
    pub data: ClientMessageData,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MappingNotifyEvent {
    pub send_event: bool,
    pub sequence: u16,
    pub request: MappingRequest,
    pub first_keycode: u8,
    pub count: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GenericEvent<'a> {
    pub send_event: bool,
    pub extension: u8,
    pub sequence: u16,
    pub event_type: u16,
    /// Fixed 22-byte extension payload from wire offsets 10..32.
    pub fixed: &'a [u8],
    /// Additional payload words following the fixed 32-byte event header.
    pub data: &'a [u8],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event<'a> {
    KeyPress(KeyEvent),
    KeyRelease(KeyEvent),
    ButtonPress(ButtonEvent),
    ButtonRelease(ButtonEvent),
    MotionNotify(MotionEvent),
    EnterNotify(CrossingEvent),
    LeaveNotify(CrossingEvent),
    FocusIn(FocusEvent),
    FocusOut(FocusEvent),
    KeymapNotify(KeymapEvent),
    Expose(ExposeEvent),
    GraphicsExpose(GraphicsExposeEvent),
    NoExpose(NoExposeEvent),
    VisibilityNotify(VisibilityEvent),
    CreateNotify(CreateNotifyEvent),
    DestroyNotify(DestroyNotifyEvent),
    UnmapNotify(UnmapNotifyEvent),
    MapNotify(MapNotifyEvent),
    MapRequest(MapRequestEvent),
    ReparentNotify(ReparentNotifyEvent),
    ConfigureNotify(ConfigureNotifyEvent),
    ConfigureRequest(ConfigureRequestEvent),
    GravityNotify(GravityNotifyEvent),
    ResizeRequest(ResizeRequestEvent),
    CirculateNotify(CirculateNotifyEvent),
    CirculateRequest(CirculateRequestEvent),
    PropertyNotify(PropertyNotifyEvent),
    SelectionClear(SelectionClearEvent),
    SelectionRequest(SelectionRequestEvent),
    SelectionNotify(SelectionNotifyEvent),
    ColormapNotify(ColormapNotifyEvent),
    ClientMessage(ClientMessageEvent),
    MappingNotify(MappingNotifyEvent),
    Generic(GenericEvent<'a>),
    Unknown { code: u8, send_event: bool },
}

pub fn decode_event(packet: &[u8]) -> Result<Event<'_>, DecodeError> {
    if packet.is_empty() {
        return Err(DecodeError::Truncated {
            packet: PacketKind::Event,
            needed: 32,
            available: 0,
        });
    }
    let raw_type = packet[0];
    let event_type = raw_type & 0x7f;
    let send_event = raw_type & 0x80 != 0;
    if event_type <= 1 || (36..=63).contains(&event_type) {
        return Err(DecodeError::InvalidPacketType {
            packet: PacketKind::Event,
            value: raw_type,
        });
    }
    if event_type == 35 {
        return decode_generic(packet, send_event);
    }
    if packet.len() < 32 {
        return Err(DecodeError::Truncated {
            packet: PacketKind::Event,
            needed: 32,
            available: packet.len(),
        });
    }
    if packet.len() != 32 {
        return Err(DecodeError::InvalidLength {
            packet: PacketKind::Event,
            expected: 32,
            actual: packet.len(),
        });
    }

    let mut r = Reader::new(packet, PacketKind::Event);
    let _ = r.u8()?; // raw type
    match event_type {
        2 => Ok(Event::KeyPress(parse_key(&mut r, send_event)?)),
        3 => Ok(Event::KeyRelease(parse_key(&mut r, send_event)?)),
        4 => Ok(Event::ButtonPress(parse_button(&mut r, send_event)?)),
        5 => Ok(Event::ButtonRelease(parse_button(&mut r, send_event)?)),
        6 => Ok(Event::MotionNotify(parse_motion(&mut r, send_event)?)),
        7 => Ok(Event::EnterNotify(parse_crossing(&mut r, send_event)?)),
        8 => Ok(Event::LeaveNotify(parse_crossing(&mut r, send_event)?)),
        9 => Ok(Event::FocusIn(parse_focus(&mut r, send_event)?)),
        10 => Ok(Event::FocusOut(parse_focus(&mut r, send_event)?)),
        11 => {
            let mut keys = [0u8; 31];
            keys.copy_from_slice(r.take(31)?);
            Ok(Event::KeymapNotify(KeymapEvent { send_event, keys }))
        }
        12 => {
            r.skip(1)?;
            let sequence = r.u16()?;
            let window = r.u32()?;
            let x = r.u16()?;
            let y = r.u16()?;
            let width = r.u16()?;
            let height = r.u16()?;
            let count = r.u16()?;
            Ok(Event::Expose(ExposeEvent {
                send_event,
                sequence,
                window,
                x,
                y,
                width,
                height,
                count,
            }))
        }
        13 => {
            r.skip(1)?;
            let sequence = r.u16()?;
            let drawable = r.u32()?;
            let x = r.u16()?;
            let y = r.u16()?;
            let width = r.u16()?;
            let height = r.u16()?;
            let minor_opcode = r.u16()?;
            let count = r.u16()?;
            let major_opcode = r.u8()?;
            Ok(Event::GraphicsExpose(GraphicsExposeEvent {
                send_event,
                sequence,
                drawable,
                x,
                y,
                width,
                height,
                minor_opcode,
                count,
                major_opcode,
            }))
        }
        14 => {
            r.skip(1)?;
            let sequence = r.u16()?;
            let drawable = r.u32()?;
            let minor_opcode = r.u16()?;
            let major_opcode = r.u8()?;
            Ok(Event::NoExpose(NoExposeEvent {
                send_event,
                sequence,
                drawable,
                minor_opcode,
                major_opcode,
            }))
        }
        15 => {
            r.skip(1)?;
            let sequence = r.u16()?;
            let window = r.u32()?;
            let state = VisibilityState::from_u8(r.u8()?);
            Ok(Event::VisibilityNotify(VisibilityEvent {
                send_event,
                sequence,
                window,
                state,
            }))
        }
        16 => {
            r.skip(1)?;
            let sequence = r.u16()?;
            let parent = r.u32()?;
            let window = r.u32()?;
            let x = r.i16()?;
            let y = r.i16()?;
            let width = r.u16()?;
            let height = r.u16()?;
            let border_width = r.u16()?;
            let override_redirect = r.bool_u8("override_redirect")?;
            Ok(Event::CreateNotify(CreateNotifyEvent {
                send_event,
                sequence,
                parent,
                window,
                x,
                y,
                width,
                height,
                border_width,
                override_redirect,
            }))
        }
        17 => {
            r.skip(1)?;
            let sequence = r.u16()?;
            let event = r.u32()?;
            let window = r.u32()?;
            Ok(Event::DestroyNotify(DestroyNotifyEvent {
                send_event,
                sequence,
                event,
                window,
            }))
        }
        18 => {
            r.skip(1)?;
            let sequence = r.u16()?;
            let event = r.u32()?;
            let window = r.u32()?;
            let from_configure = r.bool_u8("from_configure")?;
            Ok(Event::UnmapNotify(UnmapNotifyEvent {
                send_event,
                sequence,
                event,
                window,
                from_configure,
            }))
        }
        19 => {
            r.skip(1)?;
            let sequence = r.u16()?;
            let event = r.u32()?;
            let window = r.u32()?;
            let override_redirect = r.bool_u8("override_redirect")?;
            Ok(Event::MapNotify(MapNotifyEvent {
                send_event,
                sequence,
                event,
                window,
                override_redirect,
            }))
        }
        20 => {
            r.skip(1)?;
            let sequence = r.u16()?;
            let parent = r.u32()?;
            let window = r.u32()?;
            Ok(Event::MapRequest(MapRequestEvent {
                send_event,
                sequence,
                parent,
                window,
            }))
        }
        21 => {
            r.skip(1)?;
            let sequence = r.u16()?;
            let event = r.u32()?;
            let window = r.u32()?;
            let parent = r.u32()?;
            let x = r.i16()?;
            let y = r.i16()?;
            let override_redirect = r.bool_u8("override_redirect")?;
            Ok(Event::ReparentNotify(ReparentNotifyEvent {
                send_event,
                sequence,
                event,
                window,
                parent,
                x,
                y,
                override_redirect,
            }))
        }
        22 => {
            r.skip(1)?;
            let sequence = r.u16()?;
            let event = r.u32()?;
            let window = r.u32()?;
            let above_sibling = r.u32()?;
            let x = r.i16()?;
            let y = r.i16()?;
            let width = r.u16()?;
            let height = r.u16()?;
            let border_width = r.u16()?;
            let override_redirect = r.bool_u8("override_redirect")?;
            Ok(Event::ConfigureNotify(ConfigureNotifyEvent {
                send_event,
                sequence,
                event,
                window,
                above_sibling,
                x,
                y,
                width,
                height,
                border_width,
                override_redirect,
            }))
        }
        23 => {
            let stack_mode = StackMode::from_u8(r.u8()?);
            let sequence = r.u16()?;
            let parent = r.u32()?;
            let window = r.u32()?;
            let sibling = r.u32()?;
            let x = r.i16()?;
            let y = r.i16()?;
            let width = r.u16()?;
            let height = r.u16()?;
            let border_width = r.u16()?;
            let value_mask = r.u16()?;
            Ok(Event::ConfigureRequest(ConfigureRequestEvent {
                send_event,
                sequence,
                parent,
                window,
                sibling,
                x,
                y,
                width,
                height,
                border_width,
                value_mask,
                stack_mode,
            }))
        }
        24 => {
            r.skip(1)?;
            let sequence = r.u16()?;
            let event = r.u32()?;
            let window = r.u32()?;
            let x = r.i16()?;
            let y = r.i16()?;
            Ok(Event::GravityNotify(GravityNotifyEvent {
                send_event,
                sequence,
                event,
                window,
                x,
                y,
            }))
        }
        25 => {
            r.skip(1)?;
            let sequence = r.u16()?;
            let window = r.u32()?;
            let width = r.u16()?;
            let height = r.u16()?;
            Ok(Event::ResizeRequest(ResizeRequestEvent {
                send_event,
                sequence,
                window,
                width,
                height,
            }))
        }
        26 => {
            r.skip(1)?;
            let sequence = r.u16()?;
            let event = r.u32()?;
            let window = r.u32()?;
            r.skip(4)?;
            let place = CirculatePlace::from_u8(r.u8()?);
            Ok(Event::CirculateNotify(CirculateNotifyEvent {
                send_event,
                sequence,
                event,
                window,
                place,
            }))
        }
        27 => {
            r.skip(1)?;
            let sequence = r.u16()?;
            let parent = r.u32()?;
            let window = r.u32()?;
            r.skip(4)?;
            let place = CirculatePlace::from_u8(r.u8()?);
            Ok(Event::CirculateRequest(CirculateRequestEvent {
                send_event,
                sequence,
                parent,
                window,
                place,
            }))
        }
        28 => {
            r.skip(1)?;
            let sequence = r.u16()?;
            let window = r.u32()?;
            let atom = r.u32()?;
            let time = r.u32()?;
            let state = PropertyState::from_u8(r.u8()?);
            Ok(Event::PropertyNotify(PropertyNotifyEvent {
                send_event,
                sequence,
                window,
                atom,
                time,
                state,
            }))
        }
        29 => {
            r.skip(1)?;
            let sequence = r.u16()?;
            let time = r.u32()?;
            let owner = r.u32()?;
            let selection = r.u32()?;
            Ok(Event::SelectionClear(SelectionClearEvent {
                send_event,
                sequence,
                time,
                owner,
                selection,
            }))
        }
        30 => {
            r.skip(1)?;
            let sequence = r.u16()?;
            let time = r.u32()?;
            let owner = r.u32()?;
            let requestor = r.u32()?;
            let selection = r.u32()?;
            let target = r.u32()?;
            let property = r.u32()?;
            Ok(Event::SelectionRequest(SelectionRequestEvent {
                send_event,
                sequence,
                time,
                owner,
                requestor,
                selection,
                target,
                property,
            }))
        }
        31 => {
            r.skip(1)?;
            let sequence = r.u16()?;
            let time = r.u32()?;
            let requestor = r.u32()?;
            let selection = r.u32()?;
            let target = r.u32()?;
            let property = r.u32()?;
            Ok(Event::SelectionNotify(SelectionNotifyEvent {
                send_event,
                sequence,
                time,
                requestor,
                selection,
                target,
                property,
            }))
        }
        32 => {
            r.skip(1)?;
            let sequence = r.u16()?;
            let window = r.u32()?;
            let colormap = r.u32()?;
            let new = r.bool_u8("new")?;
            let state = ColormapState::from_u8(r.u8()?);
            Ok(Event::ColormapNotify(ColormapNotifyEvent {
                send_event,
                sequence,
                window,
                colormap,
                new,
                state,
            }))
        }
        33 => {
            let format = r.u8()?;
            let sequence = r.u16()?;
            let window = r.u32()?;
            let message_type = r.u32()?;
            let raw = r.take(20)?;
            let data = match format {
                8 => {
                    let mut bytes = [0u8; 20];
                    bytes.copy_from_slice(raw);
                    ClientMessageData::Bytes(bytes)
                }
                16 => {
                    let mut shorts = [0u16; 10];
                    for (i, slot) in shorts.iter_mut().enumerate() {
                        *slot = u16::from_le_bytes([raw[i * 2], raw[i * 2 + 1]]);
                    }
                    ClientMessageData::Shorts(shorts)
                }
                32 => {
                    let mut longs = [0u32; 5];
                    for (i, slot) in longs.iter_mut().enumerate() {
                        *slot = u32::from_le_bytes([
                            raw[i * 4],
                            raw[i * 4 + 1],
                            raw[i * 4 + 2],
                            raw[i * 4 + 3],
                        ]);
                    }
                    ClientMessageData::Longs(longs)
                }
                other => {
                    return Err(DecodeError::InvalidValue {
                        field: "format",
                        value: u64::from(other),
                    });
                }
            };
            Ok(Event::ClientMessage(ClientMessageEvent {
                send_event,
                sequence,
                window,
                message_type,
                data,
            }))
        }
        34 => {
            let request = MappingRequest::from_u8(r.u8()?);
            let sequence = r.u16()?;
            let first_keycode = r.u8()?;
            let count = r.u8()?;
            Ok(Event::MappingNotify(MappingNotifyEvent {
                send_event,
                sequence,
                request,
                first_keycode,
                count,
            }))
        }
        _ => Ok(Event::Unknown {
            code: event_type,
            send_event,
        }),
    }
}

fn parse_key(r: &mut Reader<'_>, send_event: bool) -> Result<KeyEvent, DecodeError> {
    let detail = r.u8()?;
    let sequence = r.u16()?;
    let time = r.u32()?;
    let root = r.u32()?;
    let event = r.u32()?;
    let child = r.u32()?;
    let root_x = r.i16()?;
    let root_y = r.i16()?;
    let event_x = r.i16()?;
    let event_y = r.i16()?;
    let state = r.u16()?;
    let same_screen = r.bool_u8("same_screen")?;
    Ok(KeyEvent {
        send_event,
        detail,
        sequence,
        time,
        root,
        event,
        child,
        root_x,
        root_y,
        event_x,
        event_y,
        state,
        same_screen,
    })
}

fn parse_button(r: &mut Reader<'_>, send_event: bool) -> Result<ButtonEvent, DecodeError> {
    let detail = r.u8()?;
    let sequence = r.u16()?;
    let time = r.u32()?;
    let root = r.u32()?;
    let event = r.u32()?;
    let child = r.u32()?;
    let root_x = r.i16()?;
    let root_y = r.i16()?;
    let event_x = r.i16()?;
    let event_y = r.i16()?;
    let state = r.u16()?;
    let same_screen = r.bool_u8("same_screen")?;
    Ok(ButtonEvent {
        send_event,
        detail,
        sequence,
        time,
        root,
        event,
        child,
        root_x,
        root_y,
        event_x,
        event_y,
        state,
        same_screen,
    })
}

fn parse_motion(r: &mut Reader<'_>, send_event: bool) -> Result<MotionEvent, DecodeError> {
    let detail = r.u8()?;
    let sequence = r.u16()?;
    let time = r.u32()?;
    let root = r.u32()?;
    let event = r.u32()?;
    let child = r.u32()?;
    let root_x = r.i16()?;
    let root_y = r.i16()?;
    let event_x = r.i16()?;
    let event_y = r.i16()?;
    let state = r.u16()?;
    let same_screen = r.bool_u8("same_screen")?;
    Ok(MotionEvent {
        send_event,
        detail,
        sequence,
        time,
        root,
        event,
        child,
        root_x,
        root_y,
        event_x,
        event_y,
        state,
        same_screen,
    })
}

fn parse_crossing(r: &mut Reader<'_>, send_event: bool) -> Result<CrossingEvent, DecodeError> {
    let detail = NotifyDetail::from_u8(r.u8()?);
    let sequence = r.u16()?;
    let time = r.u32()?;
    let root = r.u32()?;
    let event = r.u32()?;
    let child = r.u32()?;
    let root_x = r.i16()?;
    let root_y = r.i16()?;
    let event_x = r.i16()?;
    let event_y = r.i16()?;
    let state = r.u16()?;
    let mode = NotifyMode::from_u8(r.u8()?);
    let flags = r.u8()?;
    if flags & !0x03 != 0 {
        return Err(DecodeError::InvalidValue {
            field: "flags",
            value: u64::from(flags),
        });
    }
    Ok(CrossingEvent {
        send_event,
        detail,
        sequence,
        time,
        root,
        event,
        child,
        root_x,
        root_y,
        event_x,
        event_y,
        state,
        mode,
        focus: flags & 0x01 != 0,
        same_screen: flags & 0x02 != 0,
    })
}

fn parse_focus(r: &mut Reader<'_>, send_event: bool) -> Result<FocusEvent, DecodeError> {
    let detail = NotifyDetail::from_u8(r.u8()?);
    let sequence = r.u16()?;
    let event = r.u32()?;
    let mode = NotifyMode::from_u8(r.u8()?);
    Ok(FocusEvent {
        send_event,
        detail,
        sequence,
        event,
        mode,
    })
}

fn decode_generic(packet: &[u8], send_event: bool) -> Result<Event<'_>, DecodeError> {
    if packet.len() < 8 {
        return Err(DecodeError::Truncated {
            packet: PacketKind::Event,
            needed: 8,
            available: packet.len(),
        });
    }
    if packet.len() < 32 {
        return Err(DecodeError::Truncated {
            packet: PacketKind::Event,
            needed: 32,
            available: packet.len(),
        });
    }
    let length = u32::from_le_bytes([packet[4], packet[5], packet[6], packet[7]]);
    let expected = usize::try_from(length)
        .ok()
        .and_then(|words| words.checked_mul(4))
        .and_then(|bytes| bytes.checked_add(32))
        .ok_or(DecodeError::LengthOverflow {
            packet: PacketKind::Event,
        })?;
    if packet.len() != expected {
        return Err(DecodeError::InvalidLength {
            packet: PacketKind::Event,
            expected,
            actual: packet.len(),
        });
    }
    let mut r = Reader::new(packet, PacketKind::Event);
    let _ = r.u8()?;
    let extension = r.u8()?;
    let sequence = r.u16()?;
    let _ = r.u32()?;
    let event_type = r.u16()?;
    let fixed = r.take(22)?;
    let data = r.take(packet.len() - 32)?;
    Ok(Event::Generic(GenericEvent {
        send_event,
        extension,
        sequence,
        event_type,
        fixed,
        data,
    }))
}
