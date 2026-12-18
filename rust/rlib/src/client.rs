//! High-level resource, window, event, and property client built on `Connection`.

use std::collections::HashMap;
use std::fmt;
use std::os::fd::{BorrowedFd, RawFd};
use std::time::Duration;

use crate::connection::display::{Display, DisplayError};
use crate::connection::setup::SetupInfo;
use crate::connection::{Connection, ConnectionError, ConnectionOptions};
use crate::error::{DecodeError, EncodeError, ServerError};
use crate::events::{EventQueue, EventQueueConfig, EventQueueError, QueuedEvent};
use crate::graphics::GraphicsError;
use crate::input::{
    input_event_update, FocusTarget, GrabMode, GrabOwnership, GrabOwnershipState, InputError,
    InputState, Keycode, KeyboardMapping, Keysym, ModifierMapping, RevertTo,
    POINTER_SELECTION_EVENT_MASK,
};
use crate::protocol::event::decode_event;
use crate::protocol::reply::{
    decode_get_atom_name_reply, decode_get_geometry_reply, decode_get_input_focus_reply,
    decode_get_keyboard_mapping_reply, decode_get_modifier_mapping_reply,
    decode_get_property_reply, decode_get_selection_owner_reply, decode_get_window_attributes_reply, decode_grab_keyboard_reply,
    decode_grab_pointer_reply, decode_intern_atom_reply, decode_query_pointer_reply,
    decode_query_tree_reply, decode_set_modifier_mapping_reply, decode_translate_coords_reply,
    GetGeometryReply, GetInputFocusReply, GetPropertyReply, GetWindowAttributesReply,
    GrabReply, GrabStatus, MappingStatus, PropertyFormat, QueryPointerReply, QueryTreeReply,
    SetModifierMappingReply, TranslateCoordsReply,
};
use crate::protocol::request;
use crate::resource::{ResourceError, ResourceId, ResourceKind, ResourceManager};

const MAX_ATOM_CACHE_ENTRIES: usize = 1024;
const PROPERTY_CHUNK_WORDS: u32 = 65_536;

#[derive(Debug)]
pub enum ClientError {
    Display(DisplayError),
    Connection(ConnectionError),
    Resource(ResourceError),
    Encode(EncodeError),
    Decode(DecodeError),
    EventQueue(EventQueueError),
    InvalidScreen { requested: usize, available: usize },
    SequenceMismatch { expected: u16, actual: u16 },
    PropertyTooLarge { limit: usize },
    PropertyInconsistent { reason: &'static str },
    Input(InputError),
    Graphics(GraphicsError),
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Display(err) => write!(f, "display error: {err}"),
            Self::Connection(err) => write!(f, "connection error: {err}"),
            Self::Resource(err) => write!(f, "resource error: {err}"),
            Self::Encode(err) => write!(f, "encode error: {err}"),
            Self::Decode(err) => write!(f, "decode error: {err}"),
            Self::EventQueue(err) => write!(f, "event queue error: {err}"),
            Self::InvalidScreen { requested, available } => {
                write!(f, "screen {requested} requested, only {available} available")
            }
            Self::SequenceMismatch { expected, actual } => {
                write!(f, "reply sequence {actual} did not match request {expected}")
            }
            Self::PropertyTooLarge { limit } => {
                write!(f, "property exceeds configured limit of {limit} bytes")
            }
            Self::PropertyInconsistent { reason } => {
                write!(f, "inconsistent property reply: {reason}")
            }
            Self::Input(err) => write!(f, "input error: {err}"),
            Self::Graphics(err) => write!(f, "graphics error: {err}"),
        }
    }
}

impl std::error::Error for ClientError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Display(err) => Some(err),
            Self::Connection(err) => Some(err),
            Self::Resource(err) => Some(err),
            Self::Encode(err) => Some(err),
            Self::Decode(err) => Some(err),
            Self::EventQueue(err) => Some(err),
            Self::Input(err) => Some(err),
            Self::Graphics(err) => Some(err),
            _ => None,
        }
    }
}

impl From<DisplayError> for ClientError {
    fn from(err: DisplayError) -> Self { Self::Display(err) }
}
impl From<ConnectionError> for ClientError {
    fn from(err: ConnectionError) -> Self { Self::Connection(err) }
}
impl From<ResourceError> for ClientError {
    fn from(err: ResourceError) -> Self { Self::Resource(err) }
}
impl From<EncodeError> for ClientError {
    fn from(err: EncodeError) -> Self { Self::Encode(err) }
}
impl From<DecodeError> for ClientError {
    fn from(err: DecodeError) -> Self { Self::Decode(err) }
}
impl From<EventQueueError> for ClientError {
    fn from(err: EventQueueError) -> Self { Self::EventQueue(err) }
}
impl From<InputError> for ClientError {
    fn from(err: InputError) -> Self { Self::Input(err) }
}
impl From<GraphicsError> for ClientError {
    fn from(err: GraphicsError) -> Self { Self::Graphics(err) }
}

mod graphics;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Window {
    handle: ResourceId,
}

impl Window {
    pub fn raw(self) -> u32 { self.handle.raw() }
    pub fn handle(self) -> ResourceId { self.handle }
    /// True when the XID was registered as a foreign/borrowed resource.
    pub fn is_borrowed(self) -> bool { self.handle.is_borrowed() }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WindowAttributes {
    pub background_pixmap: Option<u32>,
    pub background_pixel: Option<u32>,
    pub border_pixmap: Option<u32>,
    pub border_pixel: Option<u32>,
    pub bit_gravity: Option<u8>,
    pub win_gravity: Option<u8>,
    pub backing_store: Option<u8>,
    pub backing_planes: Option<u32>,
    pub backing_pixel: Option<u32>,
    pub override_redirect: Option<bool>,
    pub save_under: Option<bool>,
    pub event_mask: Option<u32>,
    pub do_not_propagate_mask: Option<u32>,
    pub colormap: Option<u32>,
    pub cursor: Option<u32>,
}

impl WindowAttributes {
    fn encode(&self) -> (u32, Vec<u32>) {
        let mut mask = 0u32;
        let mut values = Vec::new();
        macro_rules! push {
            ($bit:expr, $field:expr) => {
                if let Some(value) = $field {
                    mask |= 1u32 << $bit;
                    values.push(value);
                }
            };
        }
        push!(0, self.background_pixmap);
        push!(1, self.background_pixel);
        push!(2, self.border_pixmap);
        push!(3, self.border_pixel);
        push!(4, self.bit_gravity.map(u32::from));
        push!(5, self.win_gravity.map(u32::from));
        push!(6, self.backing_store.map(u32::from));
        push!(7, self.backing_planes);
        push!(8, self.backing_pixel);
        push!(9, self.override_redirect.map(u32::from));
        push!(10, self.save_under.map(u32::from));
        push!(11, self.event_mask);
        push!(12, self.do_not_propagate_mask);
        push!(13, self.colormap);
        push!(14, self.cursor);
        (mask, values)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateWindowSpec {
    pub depth: u8,
    pub x: i16,
    pub y: i16,
    pub width: u16,
    pub height: u16,
    pub border_width: u16,
    pub class: u16,
    pub visual: u32,
    pub attributes: WindowAttributes,
}

impl Default for CreateWindowSpec {
    fn default() -> Self {
        Self {
            depth: 0,
            x: 0,
            y: 0,
            width: 1,
            height: 1,
            border_width: 0,
            class: 1,
            visual: 0,
            attributes: WindowAttributes::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WindowConfig {
    pub x: Option<i16>,
    pub y: Option<i16>,
    pub width: Option<u16>,
    pub height: Option<u16>,
    pub border_width: Option<u16>,
    pub sibling: Option<u32>,
    pub stack_mode: Option<u8>,
}

impl WindowConfig {
    fn encode(&self) -> (u32, Vec<u32>) {
        let mut mask = 0u32;
        let mut values = Vec::new();
        macro_rules! push {
            ($bit:expr, $field:expr) => {
                if let Some(value) = $field {
                    mask |= 1u32 << $bit;
                    values.push(value);
                }
            };
        }
        push!(0, self.x.map(|v| u32::from(v as u16)));
        push!(1, self.y.map(|v| u32::from(v as u16)));
        push!(2, self.width.map(u32::from));
        push!(3, self.height.map(u32::from));
        push!(4, self.border_width.map(u32::from));
        push!(5, self.sibling);
        push!(6, self.stack_mode.map(u32::from));
        (mask, values)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum PropertyMode {
    Replace = 0,
    Prepend = 1,
    Append = 2,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyValue {
    pub property_type: u32,
    pub format: PropertyFormat,
    pub bytes_after: u32,
    pub data: Vec<u8>,
}

impl PropertyValue {
    pub fn is_empty(&self) -> bool {
        self.format == PropertyFormat::None
    }

    pub fn as_u16(&self) -> Option<Vec<u16>> {
        if self.format != PropertyFormat::Words || self.data.len() % 2 != 0 {
            return None;
        }
        Some(
            self.data
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect(),
        )
    }

    pub fn as_u32(&self) -> Option<Vec<u32>> {
        if self.format != PropertyFormat::Longs || self.data.len() % 4 != 0 {
            return None;
        }
        Some(
            self.data
                .chunks_exact(4)
                .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                .collect(),
        )
    }
}

pub struct Client {
    connection: Connection,
    resources: ResourceManager,
    events: EventQueue,
    atoms: HashMap<Vec<u8>, u32>,
    screen: usize,
    root: u32,
    deferred_event: Option<Vec<u8>>,
    input: InputState,
    window_depths: HashMap<u32, u8>,
    shape: graphics::ShapeState,
    extensions: crate::extensions::ExtensionRegistry,
}

impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Client")
            .field("screen", &self.screen)
            .field("root", &self.root)
            .field("resources", &self.resources)
            .field("events", &self.events)
            .finish()
    }
}

impl Client {
    pub fn connect(display: &Display) -> Result<Self, ClientError> {
        let connection = Connection::connect(display)?;
        Self::from_connection(connection, usize::from(display.screen))
    }

    pub fn connect_with_options(
        display: &Display,
        options: ConnectionOptions,
    ) -> Result<Self, ClientError> {
        let connection = Connection::connect_with_options(display, options)?;
        Self::from_connection(connection, usize::from(display.screen))
    }

    pub fn connect_default() -> Result<Self, ClientError> {
        let display = Display::from_env()?;
        Self::connect(&display)
    }

    pub fn from_connection(connection: Connection, screen: usize) -> Result<Self, ClientError> {
        Self::from_connection_with_events(connection, screen, EventQueueConfig::default())
    }

    pub fn from_connection_with_events(
        connection: Connection,
        screen: usize,
        event_config: EventQueueConfig,
    ) -> Result<Self, ClientError> {
        let available = connection.setup().screens.len();
        if screen >= available {
            return Err(ClientError::InvalidScreen {
                requested: screen,
                available,
            });
        }
        let root = connection.setup().screens[screen].root;
        let connection_id = connection.id();
        let resources =
            ResourceManager::from_setup_with_connection(connection.setup(), connection_id)?;
        let events = EventQueue::new(event_config)?;
        Ok(Self {
            connection,
            resources,
            events,
            atoms: HashMap::new(),
            screen,
            root,
            deferred_event: None,
            input: InputState::new(),
            window_depths: HashMap::new(),
            shape: graphics::ShapeState::default(),
            extensions: crate::extensions::ExtensionRegistry::default(),
        })
    }

    pub fn root(&self) -> u32 { self.root }
    pub fn screen(&self) -> usize { self.screen }
    pub fn setup(&self) -> &SetupInfo { self.connection.setup() }
    pub fn connection_id(&self) -> crate::resource::ConnectionId {
        self.resources.connection_id()
    }
    /// Borrowed readiness descriptor owned by this client.  Do not close it.
    pub fn connection_fd(&self) -> RawFd {
        self.connection.fd()
    }
    pub fn fd(&self) -> RawFd {
        self.connection.fd()
    }
    pub fn as_fd(&self) -> BorrowedFd<'_> {
        self.connection.as_fd()
    }
    /// Lifetime-checked borrowed descriptor for Rust poll loops; it cannot be
    /// closed through the borrowed handle and expires with `&self`.
    pub fn connection_as_fd(&self) -> BorrowedFd<'_> {
        self.connection.as_fd()
    }
    pub fn set_read_timeout(&mut self, timeout: Option<Duration>) -> Result<(), ClientError> {
        self.connection.set_read_timeout(timeout).map_err(ClientError::Connection)
    }
    pub fn set_write_timeout(&mut self, timeout: Option<Duration>) -> Result<(), ClientError> {
        self.connection
            .set_write_timeout(timeout)
            .map_err(ClientError::Connection)
    }
    /// Invalidate every owned and borrowed resource handle locally without
    /// closing the underlying connection.  Used on connection close paths.
    pub fn invalidate_resources(&mut self) -> usize {
        self.resources.invalidate_all()
    }
    /// Consume the client and explicitly invalidate all owned/borrowed handles
    /// before the connection is closed.  Dropping a client also closes the
    /// connection; no handle is valid after either operation.
    pub fn close(mut self) {
        self.invalidate_resources();
        self.connection.close();
    }
    /// Alias for `close` matching the connection lifecycle terminology.
    pub fn disconnect(self) {
        self.close();
    }
    pub fn resources(&self) -> &ResourceManager { &self.resources }
    pub fn event_queue(&self) -> &EventQueue { &self.events }
    pub fn event_queue_mut(&mut self) -> &mut EventQueue { &mut self.events }
    pub fn max_request_length(&self) -> u32 { self.connection.max_request_length() }
    pub fn input_state(&self) -> &InputState { &self.input }
    pub fn keysym_for(&self, keycode: Keycode, modifiers: u16) -> Option<Keysym> {
        self.input
            .keyboard_mapping()?
            .keysym_for_modifiers(keycode, modifiers)
    }

    fn request_no_reply<F>(&mut self, encode: F) -> Result<u16, ClientError>
    where
        F: FnOnce(&mut Vec<u8>, bool) -> Result<(), EncodeError>,
    {
        let big = self.connection.big_requests_enabled();
        let mut request = Vec::with_capacity(32);
        encode(&mut request, big)?;
        Ok(self.connection.send_request(&request)?)
    }

    fn request_reply<F>(&mut self, encode: F) -> Result<(u16, Vec<u8>), ClientError>
    where
        F: FnOnce(&mut Vec<u8>, bool) -> Result<(), EncodeError>,
    {
        let big = self.connection.big_requests_enabled();
        let mut request = Vec::with_capacity(32);
        encode(&mut request, big)?;
        let sequence = self.connection.queue_request(&request)?;
        self.connection.flush()?;
        let reply = self.connection.wait_for_reply(sequence)?;
        let actual = if reply.len() >= 4 {
            u16::from_le_bytes([reply[2], reply[3]])
        } else {
            0
        };
        if actual != sequence {
            return Err(ClientError::SequenceMismatch {
                expected: sequence,
                actual,
            });
        }
        Ok((sequence, reply))
    }

    fn validate_window(&self, window: Window) -> Result<u32, ClientError> {
        self.resources.validate(window.handle, ResourceKind::Window)?;
        Ok(window.raw())
    }

    // ---- Window API -----------------------------------------------------

    /// Register an existing foreign XID for use through this client without
    /// taking ownership.  It is never freed by `destroy_window` or cleanup.
    pub fn borrow_window(&mut self, raw: u32) -> Result<Window, ClientError> {
        let handle = self.resources.borrow(raw, ResourceKind::Window)?;
        Ok(Window { handle })
    }

    /// Forget a borrowed window handle.  No request is sent and the server
    /// resource remains owned by its creator.
    pub fn forget_window(&mut self, window: Window) -> Result<(), ClientError> {
        self.resources.release_borrowed(window.handle)?;
        self.window_depths.remove(&window.raw());
        Ok(())
    }

    pub fn create_window(&mut self, parent: u32, spec: &CreateWindowSpec) -> Result<Window, ClientError> {
        let handle = self.resources.allocate(ResourceKind::Window)?;
        let raw = handle.raw();
        let (value_mask, values) = spec.attributes.encode();
        let created_depth = if spec.depth != 0 {
            Some(spec.depth)
        } else if spec.class == 2 {
            Some(0)
        } else if parent == self.root {
            Some(self.setup().screens[self.screen].root_depth)
        } else {
            self.window_depths.get(&parent).copied()
        };
        let create = request::CreateWindow {
            depth: spec.depth,
            window: raw,
            parent,
            x: spec.x,
            y: spec.y,
            width: spec.width,
            height: spec.height,
            border_width: spec.border_width,
            class: spec.class,
            visual: spec.visual,
            value_mask,
            values: &values,
        };
        let result = self.request_no_reply(|buf, big| request::create_window(buf, create, big));
        match result {
            Ok(_) => {
                if let Some(depth) = created_depth {
                    self.window_depths.insert(raw, depth);
                }
                Ok(Window { handle })
            }
            Err(ClientError::Encode(err)) => {
                let _ = self.resources.release(handle);
                Err(ClientError::Encode(err))
            }
            Err(err) => Err(err),
        }
    }

    pub fn destroy_window(&mut self, window: Window) -> Result<u16, ClientError> {
        let raw = self.validate_window(window)?;
        if window.is_borrowed() {
            return Err(ClientError::Resource(ResourceError::BorrowedResource {
                raw: window.raw(),
            }));
        }
        let sequence = self.request_no_reply(|buf, big| request::destroy_window(buf, raw, big))?;
        self.resources.release(window.handle)?;
        self.window_depths.remove(&raw);
        Ok(sequence)
    }

    pub fn map_window(&mut self, window: Window) -> Result<u16, ClientError> {
        let raw = self.validate_window(window)?;
        self.request_no_reply(|buf, big| request::map_window(buf, raw, big))
    }

    pub fn unmap_window(&mut self, window: Window) -> Result<u16, ClientError> {
        let raw = self.validate_window(window)?;
        self.request_no_reply(|buf, big| request::unmap_window(buf, raw, big))
    }

    /// Raise a mapped window to the top of its sibling stack.
    pub fn raise_window(&mut self, window: Window) -> Result<u16, ClientError> {
        self.configure_window(
            window,
            &WindowConfig {
                stack_mode: Some(0), // Above
                ..WindowConfig::default()
            },
        )
    }

    pub fn configure_window(&mut self, window: Window, config: &WindowConfig) -> Result<u16, ClientError> {
        let raw = self.validate_window(window)?;
        let (mask, values) = config.encode();
        self.request_no_reply(|buf, big| request::configure_window(buf, raw, mask, &values, big))
    }

    pub fn change_window_attributes(
        &mut self,
        window: Window,
        attributes: &WindowAttributes,
    ) -> Result<u16, ClientError> {
        let raw = self.validate_window(window)?;
        let (mask, values) = attributes.encode();
        self.request_no_reply(|buf, big| {
            request::change_window_attributes(buf, raw, mask, &values, big)
        })
    }

    pub fn get_window_attributes(&mut self, window: Window) -> Result<GetWindowAttributesReply, ClientError> {
        let raw = self.validate_window(window)?;
        let (sequence, reply) = self.request_reply(|buf, big| {
            request::get_window_attributes(buf, raw, big)
        })?;
        let decoded = decode_get_window_attributes_reply(&reply)?;
        check_sequence(decoded.sequence, sequence)?;
        Ok(decoded)
    }

    pub fn get_geometry(&mut self, window: Window) -> Result<GetGeometryReply, ClientError> {
        let raw = self.validate_window(window)?;
        let (sequence, reply) = self.request_reply(|buf, big| request::get_geometry(buf, raw, big))?;
        let decoded = decode_get_geometry_reply(&reply)?;
        check_sequence(decoded.sequence, sequence)?;
        Ok(decoded)
    }

    pub fn query_tree(&mut self, window: Window) -> Result<QueryTreeReply, ClientError> {
        let raw = self.validate_window(window)?;
        let (sequence, reply) = self.request_reply(|buf, big| request::query_tree(buf, raw, big))?;
        let decoded = decode_query_tree_reply(&reply)?;
        check_sequence(decoded.sequence, sequence)?;
        Ok(decoded)
    }

    // ---- Atom and property API -----------------------------------------

    pub fn intern_atom(&mut self, name: &[u8]) -> Result<u32, ClientError> {
        self.intern_atom_impl(name, false)
    }

    pub fn find_atom(&mut self, name: &[u8]) -> Result<Option<u32>, ClientError> {
        let atom = self.intern_atom_impl(name, true)?;
        Ok(if atom == 0 { None } else { Some(atom) })
    }

    fn intern_atom_impl(&mut self, name: &[u8], only_if_exists: bool) -> Result<u32, ClientError> {
        if let Some(atom) = self.atoms.get(name) {
            return Ok(*atom);
        }
        let (sequence, reply) = self.request_reply(|buf, big| {
            request::intern_atom(buf, name, only_if_exists, big)
        })?;
        let decoded = decode_intern_atom_reply(&reply)?;
        check_sequence(decoded.sequence, sequence)?;
        if decoded.atom != 0 && self.atoms.len() < MAX_ATOM_CACHE_ENTRIES {
            self.atoms.insert(name.to_vec(), decoded.atom);
        }
        Ok(decoded.atom)
    }

    pub fn get_atom_name(&mut self, atom: u32) -> Result<Vec<u8>, ClientError> {
        let (sequence, reply) =
            self.request_reply(|buf, big| request::get_atom_name(buf, atom, big))?;
        let decoded = decode_get_atom_name_reply(&reply)?;
        check_sequence(decoded.sequence, sequence)?;
        Ok(decoded.name.to_vec())
    }

    pub fn change_property(
        &mut self,
        window: Window,
        property: u32,
        property_type: u32,
        format: u8,
        data: &[u8],
        mode: PropertyMode,
    ) -> Result<u16, ClientError> {
        let raw = self.validate_window(window)?;
        self.request_no_reply(|buf, big| {
            request::change_property(
                buf,
                raw,
                property,
                property_type,
                mode as u8,
                format,
                data,
                big,
            )
        })
    }

    pub fn change_property_u16(
        &mut self,
        window: Window,
        property: u32,
        property_type: u32,
        values: &[u16],
        mode: PropertyMode,
    ) -> Result<u16, ClientError> {
        let mut bytes = Vec::with_capacity(values.len() * 2);
        for value in values {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        self.change_property(window, property, property_type, 16, &bytes, mode)
    }

    pub fn change_property_u32(
        &mut self,
        window: Window,
        property: u32,
        property_type: u32,
        values: &[u32],
        mode: PropertyMode,
    ) -> Result<u16, ClientError> {
        let mut bytes = Vec::with_capacity(values.len() * 4);
        for value in values {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        self.change_property(window, property, property_type, 32, &bytes, mode)
    }

    pub fn delete_property(&mut self, window: Window, property: u32) -> Result<u16, ClientError> {
        let raw = self.validate_window(window)?;
        self.request_no_reply(|buf, big| request::delete_property(buf, raw, property, big))
    }

    pub fn get_property(
        &mut self,
        window: Window,
        property: u32,
        property_type: u32,
        long_offset: u32,
        long_length: u32,
        delete: bool,
    ) -> Result<PropertyValue, ClientError> {
        let raw = self.validate_window(window)?;
        let (sequence, reply) = self.request_reply(|buf, big| {
            request::get_property(
                buf,
                raw,
                property,
                property_type,
                long_offset,
                long_length,
                delete,
                big,
            )
        })?;
        let decoded: GetPropertyReply<'_> = decode_get_property_reply(&reply)?;
        check_sequence(decoded.sequence, sequence)?;
        Ok(PropertyValue {
            property_type: decoded.property_type,
            format: decoded.format,
            bytes_after: decoded.bytes_after,
            data: decoded.data.to_vec(),
        })
    }

    /// Fetch an entire property using bounded 256 KiB chunks. Fails explicitly
    /// if the property would exceed `max_bytes`.
    pub fn get_property_all(
        &mut self,
        window: Window,
        property: u32,
        property_type: u32,
        max_bytes: usize,
    ) -> Result<PropertyValue, ClientError> {
        let mut offset = 0u32;
        let mut data = Vec::new();
        let mut expected_type = property_type;
        let mut format = PropertyFormat::None;
        loop {
            let remaining = max_bytes.saturating_sub(data.len());
            if remaining == 0 {
                return Err(ClientError::PropertyTooLarge { limit: max_bytes });
            }
            let units = ((remaining / 4).max(1) as u32).min(PROPERTY_CHUNK_WORDS);
            let reply = self.get_property(window, property, expected_type, offset, units, false)?;
            if offset == 0 {
                format = reply.format;
                if format == PropertyFormat::None {
                    return Ok(PropertyValue {
                        property_type: reply.property_type,
                        format,
                        bytes_after: 0,
                        data,
                    });
                }
                if expected_type == 0 {
                    expected_type = reply.property_type;
                }
            } else if reply.format != format || reply.property_type != expected_type {
                return Err(ClientError::PropertyInconsistent {
                    reason: "property type or format changed between chunks",
                });
            }
            if data.len().checked_add(reply.data.len()).map_or(true, |len| len > max_bytes) {
                return Err(ClientError::PropertyTooLarge { limit: max_bytes });
            }
            data.extend_from_slice(&reply.data);
            if reply.bytes_after == 0 {
                return Ok(PropertyValue {
                    property_type: expected_type,
                    format,
                    bytes_after: 0,
                    data,
                });
            }
            if reply.data.is_empty() || reply.data.len() % 4 != 0 {
                return Err(ClientError::PropertyInconsistent {
                    reason: "non-final property chunk is empty or not word-aligned",
                });
            }
            let words = (reply.data.len() / 4) as u32;
            offset = offset.checked_add(words).ok_or(ClientError::PropertyInconsistent {
                reason: "property offset overflow",
            })?;
        }
    }

    // ---- Stage 4 input API ---------------------------------------------

    fn validate_keycode_range(&self, first: Keycode, count: u8) -> Result<(), ClientError> {
        if count == 0 {
            return Err(ClientError::Encode(EncodeError::InvalidValue {
                field: "count",
                value: 0,
            }));
        }
        let setup = self.setup();
        let last = u16::from(first.0) + u16::from(count) - 1;
        if first.0 < setup.min_keycode || last > u16::from(setup.max_keycode) {
            return Err(ClientError::Input(InputError::KeycodeOutOfRange {
                keycode: first.0,
            }));
        }
        Ok(())
    }

    fn validate_modifier_keycodes(&self, keycodes: &[u8]) -> Result<(), ClientError> {
        let setup = self.setup();
        for &keycode in keycodes {
            if keycode != 0
                && (keycode < setup.min_keycode || keycode > setup.max_keycode)
            {
                return Err(ClientError::Input(InputError::KeycodeOutOfRange {
                    keycode,
                }));
            }
        }
        Ok(())
    }

    pub fn get_keyboard_mapping(
        &mut self,
        first_keycode: Keycode,
        count: u8,
    ) -> Result<KeyboardMapping, ClientError> {
        self.validate_keycode_range(first_keycode, count)?;
        let (sequence, reply) = self.request_reply(|buf, big| {
            request::get_keyboard_mapping(buf, first_keycode.raw(), count, big)
        })?;
        let decoded = decode_get_keyboard_mapping_reply(&reply)?;
        check_sequence(decoded.sequence, sequence)?;
        let expected_bytes =
            usize::from(count) * usize::from(decoded.keysyms_per_keycode) * 4;
        if decoded.keysyms.len() != expected_bytes {
            return Err(ClientError::Input(InputError::MappingReplyMismatch {
                expected: expected_bytes,
                actual: decoded.keysyms.len(),
            }));
        }
        let keysyms = decoded
            .keysyms
            .chunks_exact(4)
            .map(|c| Keysym(u32::from_le_bytes([c[0], c[1], c[2], c[3]])))
            .collect();
        let mapping = KeyboardMapping::from_parts(
            first_keycode,
            decoded.keysyms_per_keycode,
            keysyms,
        )?;
        self.input.set_keyboard_mapping(mapping.clone());
        Ok(mapping)
    }

    pub fn change_keyboard_mapping(
        &mut self,
        first_keycode: Keycode,
        keysyms_per_keycode: u8,
        keysyms: &[Keysym],
    ) -> Result<u16, ClientError> {
        if keysyms_per_keycode == 0 {
            return Err(ClientError::Encode(EncodeError::InvalidValue {
                field: "keysyms_per_keycode",
                value: 0,
            }));
        }
        let per = usize::from(keysyms_per_keycode);
        if keysyms.is_empty() || keysyms.len() % per != 0 {
            return Err(ClientError::Encode(EncodeError::ValueCountMismatch {
                field: "keysyms",
                expected: per,
                actual: keysyms.len(),
            }));
        }
        let count = keysyms.len() / per;
        if count > usize::from(u8::MAX) {
            return Err(ClientError::Encode(EncodeError::FieldTooLong {
                field: "keysyms",
                length: keysyms.len(),
                max: usize::from(u8::MAX) * per,
            }));
        }
        self.validate_keycode_range(first_keycode, count as u8)?;
        let raw_keysyms: Vec<u32> = keysyms.iter().map(|keysym| keysym.raw()).collect();
        let sequence = self.request_no_reply(|buf, big| {
            request::change_keyboard_mapping(
                buf,
                first_keycode.raw(),
                keysyms_per_keycode,
                &raw_keysyms,
                big,
            )
        })?;
        self.input.invalidate_keyboard_mapping();
        Ok(sequence)
    }

    pub fn get_modifier_mapping(&mut self) -> Result<ModifierMapping, ClientError> {
        let (sequence, reply) = self.request_reply(request::get_modifier_mapping)?;
        let decoded = decode_get_modifier_mapping_reply(&reply)?;
        check_sequence(decoded.sequence, sequence)?;
        let keycodes_per_modifier = decoded.keycodes.len() / 8;
        if keycodes_per_modifier > usize::from(u8::MAX) {
            return Err(ClientError::Input(InputError::InvalidMapping {
                reason: "modifier mapping keycode count overflow",
            }));
        }
        self.validate_modifier_keycodes(decoded.keycodes)?;
        let mapping =
            ModifierMapping::from_keycodes(keycodes_per_modifier as u8, decoded.keycodes.to_vec())?;
        self.input.set_modifier_mapping(mapping.clone());
        Ok(mapping)
    }

    pub fn set_modifier_mapping(
        &mut self,
        keycodes_per_modifier: u8,
        keycodes: &[u8],
    ) -> Result<SetModifierMappingReply, ClientError> {
        if keycodes_per_modifier != 0
            && keycodes.len() == usize::from(keycodes_per_modifier) * 8
        {
            self.validate_modifier_keycodes(keycodes)?;
        }
        let (sequence, reply) = self.request_reply(|buf, big| {
            request::set_modifier_mapping(buf, keycodes_per_modifier, keycodes, big)
        })?;
        let decoded = decode_set_modifier_mapping_reply(&reply)?;
        check_sequence(decoded.sequence, sequence)?;
        if decoded.status == MappingStatus::Success {
            let mapping =
                ModifierMapping::from_keycodes(keycodes_per_modifier, keycodes.to_vec())?;
            self.input.set_modifier_mapping(mapping);
        }
        Ok(decoded)
    }

    pub fn query_pointer(&mut self, window: Window) -> Result<QueryPointerReply, ClientError> {
        let raw = self.validate_window(window)?;
        let (sequence, reply) =
            self.request_reply(|buf, big| request::query_pointer(buf, raw, big))?;
        let decoded = decode_query_pointer_reply(&reply)?;
        check_sequence(decoded.sequence, sequence)?;
        self.input.apply_pointer_state(decoded.mask);
        Ok(decoded)
    }

    pub fn translate_coordinates(
        &mut self,
        src_window: Window,
        dst_window: Window,
        src_x: i16,
        src_y: i16,
    ) -> Result<TranslateCoordsReply, ClientError> {
        let src = self.validate_window(src_window)?;
        let dst = self.validate_window(dst_window)?;
        let (sequence, reply) = self.request_reply(|buf, big| {
            request::translate_coords(buf, src, dst, src_x, src_y, big)
        })?;
        let decoded = decode_translate_coords_reply(&reply)?;
        check_sequence(decoded.sequence, sequence)?;
        Ok(decoded)
    }

    pub fn select_pointer_events(
        &mut self,
        window: Window,
        event_mask: u32,
    ) -> Result<u16, ClientError> {
        if event_mask & !POINTER_SELECTION_EVENT_MASK != 0 {
            return Err(ClientError::Encode(EncodeError::InvalidValue {
                field: "pointer_mask",
                value: u64::from(event_mask),
            }));
        }
        let raw = self.validate_window(window)?;
        self.request_no_reply(|buf, big| {
            request::change_window_attributes(buf, raw, 1 << 11, &[event_mask], big)
        })
    }

    pub fn set_input_focus(
        &mut self,
        focus: FocusTarget,
        revert_to: RevertTo,
        time: u32,
    ) -> Result<u16, ClientError> {
        if let FocusTarget::Window(window) = focus {
            if window <= 1 {
                return Err(ClientError::Input(InputError::InvalidFocusTarget {
                    value: window,
                }));
            }
        }
        let sequence = self.request_no_reply(|buf, big| {
            request::set_input_focus(buf, revert_to as u8, focus.raw(), time, big)
        })?;
        self.input.apply_set_focus(focus, revert_to);
        Ok(sequence)
    }

    pub fn get_input_focus(&mut self) -> Result<GetInputFocusReply, ClientError> {
        let (sequence, reply) =
            self.request_reply(|buf, big| request::get_input_focus(buf, big))?;
        let decoded = decode_get_input_focus_reply(&reply)?;
        check_sequence(decoded.sequence, sequence)?;
        self.input.apply_get_focus(&decoded);
        Ok(decoded)
    }

    pub fn grab_keyboard(
        &mut self,
        window: Window,
        owner_events: bool,
        pointer_mode: GrabMode,
        keyboard_mode: GrabMode,
        time: u32,
    ) -> Result<GrabReply, ClientError> {
        let raw = self.validate_window(window)?;
        let (sequence, reply) = match self.request_reply(|buf, big| {
            request::grab_keyboard(
                buf,
                owner_events,
                raw,
                time,
                pointer_mode as u8,
                keyboard_mode as u8,
                big,
            )
        }) {
            Ok(result) => result,
            Err(err) => {
                self.handle_grab_request_error(GrabKind::Keyboard, &err);
                return Err(err);
            }
        };
        let decoded = match decode_grab_keyboard_reply(&reply) {
            Ok(decoded) => decoded,
            Err(err) => {
                self.input
                    .set_keyboard_grab_state(GrabOwnershipState::Uncertain);
                return Err(ClientError::Decode(err));
            }
        };
        if let Err(err) = check_sequence(decoded.sequence, sequence) {
            self.input
                .set_keyboard_grab_state(GrabOwnershipState::Uncertain);
            return Err(err);
        }
        if decoded.status == GrabStatus::Success {
            self.input.set_keyboard_grab(Some(GrabOwnership {
                window: raw,
                owner_events,
                pointer_mode,
                keyboard_mode,
                time,
                sequence,
            }));
        }
        Ok(decoded)
    }

    pub fn ungrab_keyboard(&mut self, time: u32) -> Result<u16, ClientError> {
        let prior = self.input.keyboard_grab_state();
        match self.request_no_reply(|buf, big| request::ungrab_keyboard(buf, time, big)) {
            Ok(sequence) => {
                let next = match prior {
                    GrabOwnershipState::Owned(grab)
                        if !ungrab_time_releases(grab.time, time) =>
                    {
                        GrabOwnershipState::Owned(grab)
                    }
                    GrabOwnershipState::Uncertain if time != 0 => GrabOwnershipState::Uncertain,
                    GrabOwnershipState::None
                    | GrabOwnershipState::Owned(_)
                    | GrabOwnershipState::Uncertain => GrabOwnershipState::None,
                };
                self.input.set_keyboard_grab_state(next);
                Ok(sequence)
            }
            Err(err) => {
                if marks_grab_state_uncertain(&err)
                    && !matches!(prior, GrabOwnershipState::None)
                {
                    self.input
                        .set_keyboard_grab_state(GrabOwnershipState::Uncertain);
                }
                Err(err)
            }
        }
    }

    pub fn grab_pointer(
        &mut self,
        window: Window,
        owner_events: bool,
        event_mask: u32,
        pointer_mode: GrabMode,
        keyboard_mode: GrabMode,
        confine_to: Option<Window>,
        cursor: u32,
        time: u32,
    ) -> Result<GrabReply, ClientError> {
        let raw = self.validate_window(window)?;
        let confine_raw = match confine_to {
            Some(window) => self.validate_window(window)?,
            None => 0,
        };
        let (sequence, reply) = match self.request_reply(|buf, big| {
            request::grab_pointer(
                buf,
                owner_events,
                raw,
                event_mask,
                pointer_mode as u8,
                keyboard_mode as u8,
                confine_raw,
                cursor,
                time,
                big,
            )
        }) {
            Ok(result) => result,
            Err(err) => {
                self.handle_grab_request_error(GrabKind::Pointer, &err);
                return Err(err);
            }
        };
        let decoded = match decode_grab_pointer_reply(&reply) {
            Ok(decoded) => decoded,
            Err(err) => {
                self.input
                    .set_pointer_grab_state(GrabOwnershipState::Uncertain);
                return Err(ClientError::Decode(err));
            }
        };
        if let Err(err) = check_sequence(decoded.sequence, sequence) {
            self.input
                .set_pointer_grab_state(GrabOwnershipState::Uncertain);
            return Err(err);
        }
        if decoded.status == GrabStatus::Success {
            self.input.set_pointer_grab(Some(GrabOwnership {
                window: raw,
                owner_events,
                pointer_mode,
                keyboard_mode,
                time,
                sequence,
            }));
        }
        Ok(decoded)
    }

    pub fn ungrab_pointer(&mut self, time: u32) -> Result<u16, ClientError> {
        let prior = self.input.pointer_grab_state();
        match self.request_no_reply(|buf, big| request::ungrab_pointer(buf, time, big)) {
            Ok(sequence) => {
                let next = match prior {
                    GrabOwnershipState::Owned(grab)
                        if !ungrab_time_releases(grab.time, time) =>
                    {
                        GrabOwnershipState::Owned(grab)
                    }
                    GrabOwnershipState::Uncertain if time != 0 => GrabOwnershipState::Uncertain,
                    GrabOwnershipState::None
                    | GrabOwnershipState::Owned(_)
                    | GrabOwnershipState::Uncertain => GrabOwnershipState::None,
                };
                self.input.set_pointer_grab_state(next);
                Ok(sequence)
            }
            Err(err) => {
                if marks_grab_state_uncertain(&err)
                    && !matches!(prior, GrabOwnershipState::None)
                {
                    self.input
                        .set_pointer_grab_state(GrabOwnershipState::Uncertain);
                }
                Err(err)
            }
        }
    }

    fn handle_grab_request_error(&mut self, kind: GrabKind, err: &ClientError) {
        if marks_grab_state_uncertain(err) {
            match kind {
                GrabKind::Keyboard => self
                    .input
                    .set_keyboard_grab_state(GrabOwnershipState::Uncertain),
                GrabKind::Pointer => self
                    .input
                    .set_pointer_grab_state(GrabOwnershipState::Uncertain),
            }
        }
    }

    /// Explicitly release any active or uncertain keyboard and pointer grabs.
    pub fn release_grabs(&mut self, time: u32) -> Result<(), ClientError> {
        let mut first_error = None;
        if !matches!(
            self.input.keyboard_grab_state(),
            GrabOwnershipState::None
        ) {
            if let Err(err) = self.ungrab_keyboard(time) {
                first_error = Some(err);
            }
        }
        if !matches!(
            self.input.pointer_grab_state(),
            GrabOwnershipState::None
        ) {
            if let Err(err) = self.ungrab_pointer(time) {
                if first_error.is_none() {
                    first_error = Some(err);
                }
            }
        }
        match first_error {
            Some(err) => Err(err),
            None => Ok(()),
        }
    }

    // ---- Events and asynchronous errors -------------------------------

    fn queue_connection_raw(&mut self, raw: Vec<u8>) -> Result<(), ClientError> {
        let update = decode_event(&raw)
            .ok()
            .and_then(|event| input_event_update(&event));
        match self.events.push_raw_recoverable(raw) {
            Ok(()) => {
                if let Some(update) = update {
                    self.input.apply_update(update);
                }
                Ok(())
            }
            Err((EventQueueError::QueueFull { max_events, max_bytes }, raw)) => {
                self.deferred_event = Some(raw);
                Err(ClientError::EventQueue(EventQueueError::QueueFull {
                    max_events,
                    max_bytes,
                }))
            }
            Err((err, _raw)) => Err(ClientError::EventQueue(err)),
        }
    }

    // ---- Stage 1-8 adapter primitives ----------------------------------

    pub fn reparent_window(
        &mut self,
        window: Window,
        parent: Window,
        x: i16,
        y: i16,
    ) -> Result<u16, ClientError> {
        let raw = self.validate_window(window)?;
        let parent_raw = self.validate_window(parent)?;
        self.request_no_reply(|buf, big| {
            request::reparent_window(buf, raw, parent_raw, x, y, big)
        })
    }

    pub fn select_input(&mut self, window: Window, event_mask: u32) -> Result<u16, ClientError> {
        let raw = self.validate_window(window)?;
        self.request_no_reply(|buf, big| {
            request::change_window_attributes(buf, raw, 1 << 11, &[event_mask], big)
        })
    }

    pub fn set_selection_owner(
        &mut self,
        owner: Option<Window>,
        selection: u32,
        time: u32,
    ) -> Result<u16, ClientError> {
        let owner_raw = match owner {
            Some(window) => self.validate_window(window)?,
            None => 0,
        };
        self.request_no_reply(|buf, big| {
            request::set_selection_owner(buf, owner_raw, selection, time, big)
        })
    }

    pub fn get_selection_owner(&mut self, selection: u32) -> Result<u32, ClientError> {
        let (sequence, reply) =
            self.request_reply(|buf, big| request::get_selection_owner(buf, selection, big))?;
        let decoded = decode_get_selection_owner_reply(&reply)?;
        check_sequence(decoded.sequence, sequence)?;
        Ok(decoded.owner)
    }

    pub fn convert_selection(
        &mut self,
        requestor: Window,
        selection: u32,
        target: u32,
        property: u32,
        time: u32,
    ) -> Result<u16, ClientError> {
        let raw = self.validate_window(requestor)?;
        self.request_no_reply(|buf, big| {
            request::convert_selection(buf, raw, selection, target, property, time, big)
        })
    }

    pub fn send_event(
        &mut self,
        destination: Window,
        propagate: bool,
        event_mask: u32,
        event: &[u8; 32],
    ) -> Result<u16, ClientError> {
        let raw = self.validate_window(destination)?;
        self.request_no_reply(|buf, big| {
            request::send_event(buf, propagate, raw, event_mask, event, big)
        })
    }

    pub fn save_set_change(&mut self, window: Window, insert: bool) -> Result<u16, ClientError> {
        let raw = self.validate_window(window)?;
        let mode = if insert { 0 } else { 1 };
        self.request_no_reply(|buf, big| request::change_save_set(buf, mode, raw, big))
    }

    pub fn grab_key(
        &mut self,
        window: Window,
        key: u8,
        modifiers: u16,
        owner_events: bool,
        pointer_mode: u8,
        keyboard_mode: u8,
    ) -> Result<u16, ClientError> {
        let raw = self.validate_window(window)?;
        self.request_no_reply(|buf, big| {
            request::grab_key(
                buf, owner_events, raw, modifiers, key, pointer_mode, keyboard_mode, big,
            )
        })
    }

    pub fn ungrab_key(&mut self, window: Window, key: u8, modifiers: u16) -> Result<u16, ClientError> {
        let raw = self.validate_window(window)?;
        self.request_no_reply(|buf, big| request::ungrab_key(buf, key, raw, modifiers, big))
    }

    pub fn grab_button(
        &mut self,
        window: Window,
        button: u8,
        modifiers: u16,
        event_mask: u16,
        owner_events: bool,
        pointer_mode: u8,
        keyboard_mode: u8,
        confine_to: u32,
        cursor: u32,
    ) -> Result<u16, ClientError> {
        let raw = self.validate_window(window)?;
        self.request_no_reply(|buf, big| {
            request::grab_button(
                buf, owner_events, raw, event_mask, pointer_mode, keyboard_mode,
                confine_to, cursor, button, modifiers, big,
            )
        })
    }

    pub fn ungrab_button(
        &mut self,
        window: Window,
        button: u8,
        modifiers: u16,
    ) -> Result<u16, ClientError> {
        let raw = self.validate_window(window)?;
        self.request_no_reply(|buf, big| {
            request::ungrab_button(buf, button, raw, modifiers, big)
        })
    }

    pub fn allow_events(&mut self, mode: u8, time: u32) -> Result<u16, ClientError> {
        self.request_no_reply(|buf, big| request::allow_events(buf, mode, time, big))
    }

    pub fn create_font_cursor(&mut self, shape: u16) -> Result<ResourceId, ClientError> {
        let handle = self.resources.allocate(ResourceKind::Cursor)?;
        let raw = handle.raw();
        let font = self.open_font(b"cursor")?;
        let font_raw = font.handle().raw();
        let result = self.request_no_reply(|buf, big| {
            request::create_glyph_cursor(
                buf, raw, font_raw, font_raw, shape, shape.saturating_add(1),
                0xffff, 0xffff, 0xffff, 0, 0, 0, big,
            )
        });
        let _ = self.close_font(font);
        match result {
            Ok(_) => Ok(handle),
            Err(ClientError::Encode(err)) => {
                let _ = self.resources.release(handle);
                Err(ClientError::Encode(err))
            }
            Err(err) => Err(err),
        }
    }

    pub fn free_cursor(&mut self, cursor: ResourceId) -> Result<u16, ClientError> {
        self.resources.validate(cursor, ResourceKind::Cursor)?;
        let raw = cursor.raw();
        let sequence =
            self.request_no_reply(|buf, big| request::free_cursor(buf, raw, big))?;
        self.resources.release(cursor)?;
        Ok(sequence)
    }

    pub fn poll_event(&mut self) -> Result<Option<QueuedEvent>, ClientError> {
        if let Some(event) = self.events.pop() {
            return Ok(Some(event));
        }
        if let Some(raw) = self.deferred_event.take() {
            self.queue_connection_raw(raw)?;
            return Ok(self.events.pop());
        }
        if let Some(raw) = self.connection.take_event() {
            self.queue_connection_raw(raw)?;
            return Ok(self.events.pop());
        }
        match self.connection.poll_event()? {
            Some(raw) => {
                self.queue_connection_raw(raw)?;
                Ok(self.events.pop())
            }
            None => Ok(None),
        }
    }

    pub fn wait_event(&mut self) -> Result<QueuedEvent, ClientError> {
        if let Some(event) = self.events.pop() {
            return Ok(event);
        }
        if let Some(raw) = self.deferred_event.take() {
            self.queue_connection_raw(raw)?;
            if let Some(event) = self.events.pop() {
                return Ok(event);
            }
        }
        loop {
            let raw = match self.connection.poll_event()? {
                Some(raw) => raw,
                None => self.connection.wait_event()?,
            };
            self.queue_connection_raw(raw)?;
            if let Some(event) = self.events.pop() {
                return Ok(event);
            }
        }
    }

    pub fn take_error(&mut self) -> Option<ServerError> {
        self.connection.take_error()
    }

    pub fn pending_errors(&self) -> usize {
        self.connection.pending_errors()
    }

    /// Flush queued fire-and-forget requests to the server.
    pub fn flush(&mut self) -> Result<(), ClientError> {
        Ok(self.connection.flush()?)
    }

    /// Round-trip synchronization barrier using `GetInputFocus`.
    pub fn sync(&mut self) -> Result<u16, ClientError> {
        let (sequence, reply) =
            self.request_reply(|buf, big| crate::protocol::request::get_input_focus(buf, big))?;
        let decoded = decode_get_input_focus_reply(&reply)?;
        check_sequence(decoded.sequence, sequence)?;
        Ok(sequence)
    }

    pub fn dispatch_events<P, H>(&mut self, predicate: P, handler: H) -> Result<usize, ClientError>
    where
        P: FnMut(&crate::protocol::event::Event<'_>) -> bool,
        H: FnMut(&crate::protocol::event::Event<'_>),
    {
        Ok(self.events.dispatch_matching(predicate, handler)?)
    }
}

#[derive(Debug, Clone, Copy)]
enum GrabKind {
    Keyboard,
    Pointer,
}

/// Mirror the server's release-time rule for a known nonzero grab time.
/// `CurrentTime` (0) always takes effect; nonzero times compare modulo 2^32.
fn ungrab_time_releases(grab_time: u32, time: u32) -> bool {
    grab_time == 0 || time == 0 || time.wrapping_sub(grab_time) < 0x8000_0000
}

/// True when an error occurred after a request may already have been sent.
/// A matching server error is a known rejection and is not ambiguous.
fn marks_grab_state_uncertain(err: &ClientError) -> bool {
    match err {
        ClientError::Decode(_) | ClientError::SequenceMismatch { .. } => true,
        ClientError::Connection(connection) => matches!(
            connection,
            ConnectionError::Io(_)
                | ConnectionError::Timeout { .. }
                | ConnectionError::Closed { .. }
                | ConnectionError::WriteZero
                | ConnectionError::Protocol { .. }
                | ConnectionError::Decode(_)
                | ConnectionError::ServerPacketTooLarge { .. }
                | ConnectionError::QueueLimitExceeded
        ),
        _ => false,
    }
}

fn check_sequence(actual: u16, expected: u16) -> Result<(), ClientError> {
    if actual != expected {
        Err(ClientError::SequenceMismatch { expected, actual })
    } else {
        Ok(())
    }
}
