//! Bounded, ordered asynchronous event queue with explicit coalescing.

use std::collections::VecDeque;
use std::fmt;

use crate::error::DecodeError;
use crate::protocol::event::{decode_event, Event};

pub const EVENT_TYPE_MOTION_NOTIFY: u8 = 6;
pub const EVENT_TYPE_EXPOSE: u8 = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventQueueConfig {
    pub max_events: usize,
    pub max_bytes: usize,
    /// Coalesce only adjacent MotionNotify packets with the same event window,
    /// child window, state, same-screen flag, hint detail, and synthetic-event
    /// flag (latest coordinates win).
    pub coalesce_motion: bool,
    /// Coalesce only adjacent Expose packets for the same window where the
    /// first event's count says another Expose follows.
    pub coalesce_expose: bool,
}

impl Default for EventQueueConfig {
    fn default() -> Self {
        Self {
            max_events: 256,
            max_bytes: 4 * 1024 * 1024,
            coalesce_motion: false,
            coalesce_expose: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventQueueError {
    Decode(DecodeError),
    QueueFull { max_events: usize, max_bytes: usize },
    InvalidConfig,
}

impl fmt::Display for EventQueueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Decode(err) => write!(f, "invalid event packet: {err}"),
            Self::QueueFull { max_events, max_bytes } => write!(
                f,
                "event queue is full (limits: {max_events} events, {max_bytes} bytes)"
            ),
            Self::InvalidConfig => f.write_str("event queue limits must be non-zero"),
        }
    }
}

impl std::error::Error for EventQueueError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Decode(err) => Some(err),
            Self::QueueFull { .. } | Self::InvalidConfig => None,
        }
    }
}

impl From<DecodeError> for EventQueueError {
    fn from(err: DecodeError) -> Self {
        Self::Decode(err)
    }
}

/// Owned, already validated X11 event packet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedEvent {
    raw: Vec<u8>,
}

impl QueuedEvent {
    pub fn raw(&self) -> &[u8] {
        &self.raw
    }

    pub fn into_raw(self) -> Vec<u8> {
        self.raw
    }

    pub fn decode(&self) -> Result<Event<'_>, DecodeError> {
        decode_event(&self.raw)
    }

    pub fn event_type(&self) -> u8 {
        self.raw[0] & 0x7f
    }

    pub fn sequence(&self) -> u16 {
        if self.event_type() == 33 {
            0
        } else {
            u16::from_le_bytes([self.raw[2], self.raw[3]])
        }
    }
}

pub struct EventQueue {
    events: VecDeque<QueuedEvent>,
    bytes: usize,
    config: EventQueueConfig,
    coalesced_motion: u64,
    coalesced_expose: u64,
}

impl fmt::Debug for EventQueue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EventQueue")
            .field("len", &self.events.len())
            .field("bytes", &self.bytes)
            .field("config", &self.config)
            .field("coalesced_motion", &self.coalesced_motion)
            .field("coalesced_expose", &self.coalesced_expose)
            .finish()
    }
}

impl EventQueue {
    pub fn new(config: EventQueueConfig) -> Result<Self, EventQueueError> {
        if config.max_events == 0 || config.max_bytes < 32 {
            return Err(EventQueueError::InvalidConfig);
        }
        Ok(Self {
            events: VecDeque::new(),
            bytes: 0,
            config,
            coalesced_motion: 0,
            coalesced_expose: 0,
        })
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn capacity(&self) -> usize {
        self.config.max_events
    }

    pub fn coalesced_motion(&self) -> u64 {
        self.coalesced_motion
    }

    pub fn coalesced_expose(&self) -> u64 {
        self.coalesced_expose
    }

    /// Validate and enqueue one packet, optionally coalescing with the most
    /// recently queued event only. Never discards an event silently.
    pub fn push_raw(&mut self, raw: Vec<u8>) -> Result<(), EventQueueError> {
        self.push_raw_recoverable(raw).map_err(|(err, _)| err)
    }

    /// Like [`EventQueue::push_raw`], but returns the packet unchanged on
    /// error so callers can retain it without cloning.
    pub fn push_raw_recoverable(&mut self, raw: Vec<u8>) -> Result<(), (EventQueueError, Vec<u8>)> {
        if let Err(err) = decode_event(&raw) {
            return Err((EventQueueError::Decode(err), raw));
        }

        if self.config.coalesce_motion
            && raw_event_type(&raw) == EVENT_TYPE_MOTION_NOTIFY
        {
            if let Some(back) = self.events.back_mut() {
                if back.event_type() == EVENT_TYPE_MOTION_NOTIFY
                    && motion_signature(back.raw()) == motion_signature(&raw)
                {
                    back.raw = raw;
                    self.coalesced_motion += 1;
                    return Ok(());
                }
            }
        }

        if self.config.coalesce_expose && raw_event_type(&raw) == EVENT_TYPE_EXPOSE {
            if let Some(back) = self.events.back_mut() {
                if let Some(merged) = merge_expose(&back.raw, &raw) {
                    back.raw = merged;
                    self.coalesced_expose += 1;
                    return Ok(());
                }
            }
        }

        let new_bytes = match self.bytes.checked_add(raw.len()) {
            Some(value) => value,
            None => {
                return Err((
                    EventQueueError::QueueFull {
                        max_events: self.config.max_events,
                        max_bytes: self.config.max_bytes,
                    },
                    raw,
                ))
            }
        };
        if self.events.len() >= self.config.max_events || new_bytes > self.config.max_bytes {
            return Err((
                EventQueueError::QueueFull {
                    max_events: self.config.max_events,
                    max_bytes: self.config.max_bytes,
                },
                raw,
            ));
        }
        self.bytes = new_bytes;
        self.events.push_back(QueuedEvent { raw });
        Ok(())
    }

    pub fn pop(&mut self) -> Option<QueuedEvent> {
        let event = self.events.pop_front()?;
        self.bytes -= event.raw.len();
        Some(event)
    }

    pub fn peek(&self) -> Option<&QueuedEvent> {
        self.events.front()
    }

    pub fn clear(&mut self) {
        self.events.clear();
        self.bytes = 0;
    }

    /// Dispatch and remove events matching `predicate` in original relative
    /// order. Non-matching events remain queued in their original order.
    /// On decode failure no events are removed.
    pub fn dispatch_matching<P, H>(&mut self, mut predicate: P, mut handler: H) -> Result<usize, DecodeError>
    where
        P: FnMut(&Event<'_>) -> bool,
        H: FnMut(&Event<'_>),
    {
        let mut matched = Vec::new();
        for (index, queued) in self.events.iter().enumerate() {
            let event = queued.decode()?;
            if predicate(&event) {
                handler(&event);
                matched.push(index);
            }
        }
        for index in matched.iter().rev() {
            if let Some(event) = self.events.remove(*index) {
                self.bytes -= event.raw.len();
            }
        }
        Ok(matched.len())
    }
}

fn raw_event_type(raw: &[u8]) -> u8 {
    raw[0] & 0x7f
}

fn motion_signature(raw: &[u8]) -> (u32, u32, u16, u8, u8, u8) {
    let window = u32::from_le_bytes([raw[12], raw[13], raw[14], raw[15]]);
    let child = u32::from_le_bytes([raw[16], raw[17], raw[18], raw[19]]);
    let state = u16::from_le_bytes([raw[28], raw[29]]);
    (window, child, state, raw[30], raw[1], raw[0] & 0x80)
}

fn merge_expose(back: &[u8], next: &[u8]) -> Option<Vec<u8>> {
    if raw_event_type(back) != EVENT_TYPE_EXPOSE || raw_event_type(next) != EVENT_TYPE_EXPOSE {
        return None;
    }
    // A synthetic SendEvent Expose is semantically distinct from server damage.
    if (back[0] & 0x80) != (next[0] & 0x80) {
        return None;
    }
    let back_window = u32::from_le_bytes([back[4], back[5], back[6], back[7]]);
    let next_window = u32::from_le_bytes([next[4], next[5], next[6], next[7]]);
    if back_window != next_window {
        return None;
    }
    let back_count = u16::from_le_bytes([back[16], back[17]]);
    let next_count = u16::from_le_bytes([next[16], next[17]]);
    if back_count == 0 {
        return None;
    }
    let bx = u16::from_le_bytes([back[8], back[9]]);
    let by = u16::from_le_bytes([back[10], back[11]]);
    let bw = u16::from_le_bytes([back[12], back[13]]);
    let bh = u16::from_le_bytes([back[14], back[15]]);
    let nx = u16::from_le_bytes([next[8], next[9]]);
    let ny = u16::from_le_bytes([next[10], next[11]]);
    let nw = u16::from_le_bytes([next[12], next[13]]);
    let nh = u16::from_le_bytes([next[14], next[15]]);
    let min_x = bx.min(nx);
    let min_y = by.min(ny);
    let max_x = (u32::from(bx) + u32::from(bw)).max(u32::from(nx) + u32::from(nw));
    let max_y = (u32::from(by) + u32::from(bh)).max(u32::from(ny) + u32::from(nh));
    let width = max_x - u32::from(min_x);
    let height = max_y - u32::from(min_y);
    if width > u32::from(u16::MAX) || height > u32::from(u16::MAX) {
        return None;
    }
    let width = width as u16;
    let height = height as u16;
    let mut merged = next.to_vec();
    merged[8..10].copy_from_slice(&min_x.to_le_bytes());
    merged[10..12].copy_from_slice(&min_y.to_le_bytes());
    merged[12..14].copy_from_slice(&width.to_le_bytes());
    merged[14..16].copy_from_slice(&height.to_le_bytes());
    merged[16..18].copy_from_slice(&next_count.to_le_bytes());
    Some(merged)
}
