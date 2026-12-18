//! Native X11 keyboard, pointer, focus, and grab state.

use std::fmt;

use crate::protocol::event::{Event, FocusEvent, MappingRequest};
pub use crate::protocol::reply::{GrabReply, GrabStatus, MappingStatus, SetModifierMappingReply};
use crate::protocol::reply::GetInputFocusReply;

pub const SHIFT_MASK: u16 = 1 << 0;
pub const LOCK_MASK: u16 = 1 << 1;
pub const CONTROL_MASK: u16 = 1 << 2;
pub const MOD1_MASK: u16 = 1 << 3;
pub const MOD2_MASK: u16 = 1 << 4;
pub const MOD3_MASK: u16 = 1 << 5;
pub const MOD4_MASK: u16 = 1 << 6;
pub const MOD5_MASK: u16 = 1 << 7;

pub const BUTTON_1_MASK: u16 = 1 << 8;
pub const BUTTON_2_MASK: u16 = 1 << 9;
pub const BUTTON_3_MASK: u16 = 1 << 10;
pub const BUTTON_4_MASK: u16 = 1 << 11;
pub const BUTTON_5_MASK: u16 = 1 << 12;
pub const BUTTON1_MASK: u16 = BUTTON_1_MASK;
pub const BUTTON2_MASK: u16 = BUTTON_2_MASK;
pub const BUTTON3_MASK: u16 = BUTTON_3_MASK;
pub const BUTTON4_MASK: u16 = BUTTON_4_MASK;
pub const BUTTON5_MASK: u16 = BUTTON_5_MASK;

pub const KEY_PRESS_MASK: u32 = 1 << 0;
pub const KEY_RELEASE_MASK: u32 = 1 << 1;
pub const BUTTON_PRESS_MASK: u32 = 1 << 2;
pub const BUTTON_RELEASE_MASK: u32 = 1 << 3;
pub const ENTER_WINDOW_MASK: u32 = 1 << 4;
pub const LEAVE_WINDOW_MASK: u32 = 1 << 5;
pub const POINTER_MOTION_MASK: u32 = 1 << 6;
pub const POINTER_MOTION_HINT_MASK: u32 = 1 << 7;
pub const BUTTON_1_MOTION_MASK: u32 = 1 << 8;
pub const BUTTON_2_MOTION_MASK: u32 = 1 << 9;
pub const BUTTON_3_MOTION_MASK: u32 = 1 << 10;
pub const BUTTON_4_MOTION_MASK: u32 = 1 << 11;
pub const BUTTON_5_MOTION_MASK: u32 = 1 << 12;
pub const BUTTON_MOTION_MASK: u32 = 1 << 13;
/// Event mask bits accepted by pointer-event selection.
pub const POINTER_SELECTION_EVENT_MASK: u32 = 0x0000_3ffc;

pub const KEY_A: u32 = 0x61;
pub const KEY_A_UPPER: u32 = 0x41;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Keycode(pub u8);

impl Keycode {
    pub const fn new(raw: u8) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u8 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Keysym(pub u32);

impl Keysym {
    pub const fn new(raw: u32) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u32 {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputError {
    InvalidMapping { reason: &'static str },
    MappingReplyMismatch { expected: usize, actual: usize },
    KeycodeOutOfRange { keycode: u8 },
    InvalidFocusTarget { value: u32 },
}

impl fmt::Display for InputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidMapping { reason } => write!(f, "invalid input mapping: {reason}"),
            Self::MappingReplyMismatch { expected, actual } => write!(
                f,
                "input mapping reply length mismatch: expected {expected} bytes, got {actual}"
            ),
            Self::KeycodeOutOfRange { keycode } => {
                write!(f, "keycode {keycode} is outside the server keycode range")
            }
            Self::InvalidFocusTarget { value } => {
                write!(f, "invalid focus window {value}")
            }
        }
    }
}

impl std::error::Error for InputError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyboardMapping {
    first_keycode: Keycode,
    keysyms_per_keycode: u8,
    keysyms: Vec<Keysym>,
}

impl KeyboardMapping {
    pub fn from_parts(
        first_keycode: Keycode,
        keysyms_per_keycode: u8,
        keysyms: Vec<Keysym>,
    ) -> Result<Self, InputError> {
        if keysyms_per_keycode == 0 {
            return Err(InputError::InvalidMapping {
                reason: "keysyms_per_keycode is zero",
            });
        }
        if keysyms.is_empty() || keysyms.len() % usize::from(keysyms_per_keycode) != 0 {
            return Err(InputError::InvalidMapping {
                reason: "keysym count is not a positive multiple of keysyms_per_keycode",
            });
        }
        let keycodes = keysyms.len() / usize::from(keysyms_per_keycode);
        if first_keycode.0 == 0 || usize::from(first_keycode.0) + keycodes > 256 {
            return Err(InputError::InvalidMapping {
                reason: "keyboard mapping keycode range overflows 8-bit keycodes",
            });
        }
        Ok(Self {
            first_keycode,
            keysyms_per_keycode,
            keysyms,
        })
    }

    pub fn first_keycode(&self) -> Keycode {
        self.first_keycode
    }

    pub fn keysyms_per_keycode(&self) -> u8 {
        self.keysyms_per_keycode
    }

    pub fn keycode_count(&self) -> usize {
        self.keysyms.len() / usize::from(self.keysyms_per_keycode)
    }

    pub fn keysyms(&self) -> &[Keysym] {
        &self.keysyms
    }

    pub fn keysyms_for(&self, keycode: Keycode) -> Option<&[Keysym]> {
        let first = usize::from(self.first_keycode.0);
        let index = usize::from(keycode.0).checked_sub(first)?;
        let count = self.keycode_count();
        if index >= count {
            return None;
        }
        let start = index * usize::from(self.keysyms_per_keycode);
        let end = start + usize::from(self.keysyms_per_keycode);
        self.keysyms.get(start..end)
    }

    /// Core single-group lookup: column 1 for Shift, otherwise column 0.
    /// Zero keysyms are reported as absent.
    pub fn keysym_for_modifiers(&self, keycode: Keycode, modifiers: u16) -> Option<Keysym> {
        let keysyms = self.keysyms_for(keycode)?;
        let column = usize::from(modifiers & SHIFT_MASK != 0 && keysyms.len() > 1);
        let keysym = *keysyms.get(column)?;
        if keysym.0 == 0 {
            None
        } else {
            Some(keysym)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modifier {
    Shift,
    Lock,
    Control,
    Mod1,
    Mod2,
    Mod3,
    Mod4,
    Mod5,
}

impl Modifier {
    pub const ALL: [Modifier; 8] = [
        Modifier::Shift,
        Modifier::Lock,
        Modifier::Control,
        Modifier::Mod1,
        Modifier::Mod2,
        Modifier::Mod3,
        Modifier::Mod4,
        Modifier::Mod5,
    ];

    pub const fn index(self) -> usize {
        match self {
            Modifier::Shift => 0,
            Modifier::Lock => 1,
            Modifier::Control => 2,
            Modifier::Mod1 => 3,
            Modifier::Mod2 => 4,
            Modifier::Mod3 => 5,
            Modifier::Mod4 => 6,
            Modifier::Mod5 => 7,
        }
    }

    pub const fn mask(self) -> u16 {
        1 << self.index()
    }

    pub const fn from_index(index: usize) -> Option<Modifier> {
        match index {
            0 => Some(Modifier::Shift),
            1 => Some(Modifier::Lock),
            2 => Some(Modifier::Control),
            3 => Some(Modifier::Mod1),
            4 => Some(Modifier::Mod2),
            5 => Some(Modifier::Mod3),
            6 => Some(Modifier::Mod4),
            7 => Some(Modifier::Mod5),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModifierMapping {
    keycodes_per_modifier: u8,
    keycodes: Vec<u8>,
}

impl ModifierMapping {
    pub fn from_keycodes(
        keycodes_per_modifier: u8,
        keycodes: Vec<u8>,
    ) -> Result<Self, InputError> {
        if keycodes_per_modifier == 0 {
            return Err(InputError::InvalidMapping {
                reason: "keycodes_per_modifier is zero",
            });
        }
        let expected = usize::from(keycodes_per_modifier) * 8;
        if keycodes.len() != expected {
            return Err(InputError::MappingReplyMismatch {
                expected,
                actual: keycodes.len(),
            });
        }
        Ok(Self {
            keycodes_per_modifier,
            keycodes,
        })
    }

    pub fn keycodes_per_modifier(&self) -> u8 {
        self.keycodes_per_modifier
    }

    pub fn keycodes(&self) -> &[u8] {
        &self.keycodes
    }

    pub fn keycodes_for(&self, modifier: Modifier) -> &[u8] {
        let per = usize::from(self.keycodes_per_modifier);
        let start = modifier.index() * per;
        &self.keycodes[start..start + per]
    }

    pub fn modifiers_for_keycode(&self, keycode: u8) -> u16 {
        if keycode == 0 {
            return 0;
        }
        let mut mask = 0u16;
        for modifier in Modifier::ALL {
            if self.keycodes_for(modifier).contains(&keycode) {
                mask |= modifier.mask();
            }
        }
        mask
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModifierState {
    state: u16,
    pressed_keys: [u64; 4],
}

impl Default for ModifierState {
    fn default() -> Self {
        Self::new()
    }
}

impl ModifierState {
    pub const fn new() -> Self {
        Self {
            state: 0,
            pressed_keys: [0; 4],
        }
    }

    pub fn state(&self) -> u16 {
        self.state
    }

    pub fn modifier_bits(&self) -> u8 {
        self.state as u8
    }

    pub fn button_bits(&self) -> u8 {
        (self.state >> 8) as u8
    }

    pub fn contains(&self, mask: u16) -> bool {
        self.state & mask == mask
    }

    pub fn is_key_pressed(&self, keycode: u8) -> bool {
        self.pressed_keys[usize::from(keycode / 64)] & (1u64 << (keycode % 64)) != 0
    }

    pub fn is_button_pressed(&self, button: u8) -> bool {
        (1..=5).contains(&button) && self.contains(BUTTON_1_MASK << (button - 1))
    }

    pub fn reset(&mut self) {
        self.state = 0;
        self.pressed_keys = [0; 4];
    }

    fn set_key_pressed(&mut self, keycode: u8, pressed: bool) {
        let word = usize::from(keycode / 64);
        let bit = 1u64 << (keycode % 64);
        if pressed {
            self.pressed_keys[word] |= bit;
        } else {
            self.pressed_keys[word] &= !bit;
        }
    }

    fn any_pressed_maps_to(&self, modifier: Modifier, mapping: &ModifierMapping) -> bool {
        let mask = modifier.mask();
        (0..=u8::MAX).any(|keycode| {
            keycode != 0
                && self.is_key_pressed(keycode)
                && mapping.modifiers_for_keycode(keycode) & mask != 0
        })
    }

    pub fn apply_key_event(
        &mut self,
        press: bool,
        keycode: u8,
        event_state: u16,
        mapping: &ModifierMapping,
    ) {
        self.set_key_pressed(keycode, press);
        let modifiers = mapping.modifiers_for_keycode(keycode);
        let mut next = event_state;
        for modifier in Modifier::ALL {
            let bit = modifier.mask();
            if modifiers & bit == 0 {
                continue;
            }
            if press {
                if modifier == Modifier::Lock {
                    next ^= LOCK_MASK;
                } else {
                    next |= bit;
                }
            } else if modifier != Modifier::Lock
                && !self.any_pressed_maps_to(modifier, mapping)
            {
                next &= !bit;
            }
        }
        self.state = next;
    }

    pub fn apply_key_event_without_mapping(&mut self, press: bool, keycode: u8, event_state: u16) {
        self.set_key_pressed(keycode, press);
        self.state = event_state;
    }

    pub fn apply_button_event(&mut self, press: bool, button: u8, event_state: u16) {
        let mut next = event_state;
        if (1..=5).contains(&button) {
            let bit = BUTTON_1_MASK << (button - 1);
            if press {
                next |= bit;
            } else {
                next &= !bit;
            }
        }
        self.state = next;
    }

    pub fn apply_pointer_state(&mut self, mask: u16) {
        self.state = mask;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusTarget {
    None,
    PointerRoot,
    Window(u32),
}

impl FocusTarget {
    pub const fn raw(self) -> u32 {
        match self {
            Self::None => 0,
            Self::PointerRoot => 1,
            Self::Window(window) => window,
        }
    }

    pub const fn from_raw(raw: u32) -> Self {
        match raw {
            0 => Self::None,
            1 => Self::PointerRoot,
            window => Self::Window(window),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum RevertTo {
    None = 0,
    PointerRoot = 1,
    Parent = 2,
}

impl RevertTo {
    pub const fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::None),
            1 => Some(Self::PointerRoot),
            2 => Some(Self::Parent),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum GrabMode {
    Sync = 0,
    Async = 1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GrabOwnership {
    pub window: u32,
    pub owner_events: bool,
    pub pointer_mode: GrabMode,
    pub keyboard_mode: GrabMode,
    pub time: u32,
    pub sequence: u16,
}

/// Locally tracked grab ownership.
///
/// `Uncertain` means a grab or ungrab request may have reached the server but
/// its outcome is unknown (for example after a timeout or connection failure).
/// In that state no ownership is claimed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrabOwnershipState {
    None,
    Owned(GrabOwnership),
    Uncertain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FocusState {
    focus: Option<FocusTarget>,
    revert_to: Option<RevertTo>,
    last_event: Option<FocusEvent>,
}

impl Default for FocusState {
    fn default() -> Self {
        Self::new()
    }
}

impl FocusState {
    pub const fn new() -> Self {
        Self {
            focus: None,
            revert_to: None,
            last_event: None,
        }
    }

    pub fn focus(&self) -> Option<FocusTarget> {
        self.focus
    }

    pub fn revert_to(&self) -> Option<RevertTo> {
        self.revert_to
    }

    pub fn last_event(&self) -> Option<FocusEvent> {
        self.last_event
    }

    pub fn apply_get(&mut self, reply: &GetInputFocusReply) {
        self.focus = Some(FocusTarget::from_raw(reply.focus));
        self.revert_to = RevertTo::from_u8(reply.revert_to);
    }

    pub fn apply_set(&mut self, focus: FocusTarget, revert_to: RevertTo) {
        self.focus = Some(focus);
        self.revert_to = Some(revert_to);
    }

    pub fn apply_event(&mut self, focus_in: bool, event: &FocusEvent) -> bool {
        self.last_event = Some(*event);
        if focus_in {
            self.focus = Some(FocusTarget::from_raw(event.event));
            true
        } else if matches!(self.focus, Some(FocusTarget::Window(window)) if window == event.event)
        {
            self.focus = None;
            true
        } else {
            false
        }
    }
}

pub(crate) enum InputEventUpdate {
    Key {
        press: bool,
        keycode: u8,
        state: u16,
    },
    Button {
        press: bool,
        button: u8,
        state: u16,
    },
    Motion {
        state: u16,
    },
    Focus {
        focus_in: bool,
        event: FocusEvent,
    },
    Mapping(MappingRequest),
}

pub(crate) fn input_event_update(event: &Event<'_>) -> Option<InputEventUpdate> {
    match event {
        Event::KeyPress(event) => Some(InputEventUpdate::Key {
            press: true,
            keycode: event.detail,
            state: event.state,
        }),
        Event::KeyRelease(event) => Some(InputEventUpdate::Key {
            press: false,
            keycode: event.detail,
            state: event.state,
        }),
        Event::ButtonPress(event) => Some(InputEventUpdate::Button {
            press: true,
            button: event.detail,
            state: event.state,
        }),
        Event::ButtonRelease(event) => Some(InputEventUpdate::Button {
            press: false,
            button: event.detail,
            state: event.state,
        }),
        Event::MotionNotify(event) => Some(InputEventUpdate::Motion {
            state: event.state,
        }),
        Event::FocusIn(event) => Some(InputEventUpdate::Focus {
            focus_in: true,
            event: *event,
        }),
        Event::FocusOut(event) => Some(InputEventUpdate::Focus {
            focus_in: false,
            event: *event,
        }),
        Event::MappingNotify(event) => Some(InputEventUpdate::Mapping(event.request)),
        _ => None,
    }
}

#[derive(Debug)]
pub struct InputState {
    keyboard_mapping: Option<KeyboardMapping>,
    modifier_mapping: Option<ModifierMapping>,
    modifiers: ModifierState,
    focus: FocusState,
    keyboard_grab: GrabOwnershipState,
    pointer_grab: GrabOwnershipState,
}

impl Default for InputState {
    fn default() -> Self {
        Self::new()
    }
}

impl InputState {
    pub const fn new() -> Self {
        Self {
            keyboard_mapping: None,
            modifier_mapping: None,
            modifiers: ModifierState::new(),
            focus: FocusState::new(),
            keyboard_grab: GrabOwnershipState::None,
            pointer_grab: GrabOwnershipState::None,
        }
    }

    pub fn keyboard_mapping(&self) -> Option<&KeyboardMapping> {
        self.keyboard_mapping.as_ref()
    }

    pub fn modifier_mapping(&self) -> Option<&ModifierMapping> {
        self.modifier_mapping.as_ref()
    }

    pub fn modifiers(&self) -> &ModifierState {
        &self.modifiers
    }

    pub fn focus(&self) -> &FocusState {
        &self.focus
    }

    pub fn keyboard_grab(&self) -> Option<&GrabOwnership> {
        match &self.keyboard_grab {
            GrabOwnershipState::Owned(owner) => Some(owner),
            _ => None,
        }
    }

    pub fn pointer_grab(&self) -> Option<&GrabOwnership> {
        match &self.pointer_grab {
            GrabOwnershipState::Owned(owner) => Some(owner),
            _ => None,
        }
    }

    pub fn keyboard_grab_state(&self) -> GrabOwnershipState {
        self.keyboard_grab
    }

    pub fn pointer_grab_state(&self) -> GrabOwnershipState {
        self.pointer_grab
    }

    pub(crate) fn set_keyboard_mapping(&mut self, mapping: KeyboardMapping) {
        self.keyboard_mapping = Some(mapping);
    }

    pub(crate) fn invalidate_keyboard_mapping(&mut self) {
        self.keyboard_mapping = None;
    }

    pub(crate) fn set_modifier_mapping(&mut self, mapping: ModifierMapping) {
        self.modifier_mapping = Some(mapping);
    }

    pub(crate) fn apply_get_focus(&mut self, reply: &GetInputFocusReply) {
        self.focus.apply_get(reply);
    }

    pub(crate) fn apply_set_focus(&mut self, focus: FocusTarget, revert_to: RevertTo) {
        self.focus.apply_set(focus, revert_to);
    }

    pub(crate) fn set_keyboard_grab(&mut self, owner: Option<GrabOwnership>) {
        self.keyboard_grab = match owner {
            Some(owner) => GrabOwnershipState::Owned(owner),
            None => GrabOwnershipState::None,
        };
    }

    pub(crate) fn set_pointer_grab(&mut self, owner: Option<GrabOwnership>) {
        self.pointer_grab = match owner {
            Some(owner) => GrabOwnershipState::Owned(owner),
            None => GrabOwnershipState::None,
        };
    }

    pub(crate) fn set_keyboard_grab_state(&mut self, state: GrabOwnershipState) {
        self.keyboard_grab = state;
    }

    pub(crate) fn set_pointer_grab_state(&mut self, state: GrabOwnershipState) {
        self.pointer_grab = state;
    }

    pub(crate) fn apply_pointer_state(&mut self, mask: u16) {
        self.modifiers.apply_pointer_state(mask);
    }

    pub(crate) fn apply_update(&mut self, update: InputEventUpdate) {
        match update {
            InputEventUpdate::Key {
                press,
                keycode,
                state,
            } => match &self.modifier_mapping {
                Some(mapping) => self.modifiers.apply_key_event(press, keycode, state, mapping),
                None => self.modifiers.apply_key_event_without_mapping(press, keycode, state),
            },
            InputEventUpdate::Button {
                press,
                button,
                state,
            } => self.modifiers.apply_button_event(press, button, state),
            InputEventUpdate::Motion { state } => self.modifiers.apply_pointer_state(state),
            InputEventUpdate::Focus { focus_in, event } => {
                self.focus.apply_event(focus_in, &event);
            }
            InputEventUpdate::Mapping(request) => match request {
                MappingRequest::Keyboard => self.keyboard_mapping = None,
                MappingRequest::Modifier => self.modifier_mapping = None,
                MappingRequest::Pointer | MappingRequest::Unknown(_) => {}
            },
        }
    }
}
