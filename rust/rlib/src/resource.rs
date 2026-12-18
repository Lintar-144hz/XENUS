//! Client-side XID allocation and generational resource ownership.
//!
//! Every handle carries the identity of the connection that issued it.  A
//! handle from another connection is rejected before any map lookup or wire
//! operation, even when both connections use the same XID range.

use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::connection::SetupInfo;

static NEXT_CONNECTION_ID: AtomicU64 = AtomicU64::new(1);

/// Process-local identity for one X11 connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ConnectionId(u64);

impl ConnectionId {
    pub fn new() -> Self {
        let value = NEXT_CONNECTION_ID.fetch_add(1, Ordering::Relaxed);
        Self(if value == 0 { 1 } else { value })
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

impl Default for ConnectionId {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResourceKind {
    Window,
    Pixmap,
    Cursor,
    Font,
    GraphicsContext,
    Colormap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceOwnership {
    Owned,
    Borrowed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ResourceId {
    raw: u32,
    generation: u32,
    connection: ConnectionId,
}

impl ResourceId {
    pub const fn raw(self) -> u32 {
        self.raw
    }

    pub const fn generation(self) -> u32 {
        self.generation
    }

    pub const fn connection_id(self) -> ConnectionId {
        self.connection
    }

    /// Borrowed XIDs use generation zero; owned resources start at one.
    pub const fn is_borrowed(self) -> bool {
        self.generation == 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResourceError {
    InvalidSetup { reason: &'static str },
    Exhausted { capacity: u64 },
    StaleHandle { raw: u32 },
    WrongKind { raw: u32, expected: ResourceKind, actual: ResourceKind },
    WrongGeneration { raw: u32 },
    WrongConnection { expected: ConnectionId, actual: ConnectionId },
    InvalidBorrowed { raw: u32 },
    AlreadyOwned { raw: u32 },
    BorrowedResource { raw: u32 },
    OwnedResource { raw: u32 },
}

impl fmt::Display for ResourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSetup { reason } => write!(f, "invalid resource setup: {reason}"),
            Self::Exhausted { capacity } => {
                write!(f, "XID space exhausted after {capacity} resources")
            }
            Self::StaleHandle { raw } => {
                write!(f, "resource handle 0x{raw:08x} is stale or unknown")
            }
            Self::WrongKind { raw, expected, actual } => write!(
                f,
                "resource 0x{raw:08x} has kind {actual:?}, expected {expected:?}"
            ),
            Self::WrongGeneration { raw } => {
                write!(f, "resource 0x{raw:08x} has been reallocated")
            }
            Self::WrongConnection { expected, actual } => write!(
                f,
                "resource belongs to connection {}, not connection {}",
                actual.get(),
                expected.get()
            ),
            Self::InvalidBorrowed { raw } => {
                write!(f, "borrowed XID 0x{raw:08x} is invalid")
            }
            Self::AlreadyOwned { raw } => {
                write!(f, "resource 0x{raw:08x} is already owned by this connection")
            }
            Self::BorrowedResource { raw } => write!(
                f,
                "resource 0x{raw:08x} is borrowed and must not be freed by this connection"
            ),
            Self::OwnedResource { raw } => write!(
                f,
                "resource 0x{raw:08x} is owned by this connection; use the owned release path"
            ),
        }
    }
}

impl std::error::Error for ResourceError {}

#[derive(Debug)]
struct LiveResource {
    id: ResourceId,
    kind: ResourceKind,
}

/// Allocates and validates client-owned X11 resource IDs.
pub struct ResourceManager {
    connection: ConnectionId,
    base: u32,
    mask: u32,
    capacity: u64,
    next_offset: u64,
    next_generation: u32,
    live: HashMap<u32, LiveResource>,
    borrowed: HashMap<u32, ResourceKind>,
    free: VecDeque<u32>,
}

impl fmt::Debug for ResourceManager {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ResourceManager")
            .field("connection", &self.connection)
            .field("base", &self.base)
            .field("mask", &self.mask)
            .field("live", &self.live.len())
            .field("free", &self.free.len())
            .field("next_offset", &self.next_offset)
            .finish()
    }
}

impl ResourceManager {
    pub fn from_setup(setup: &SetupInfo) -> Result<Self, ResourceError> {
        Self::new(setup.resource_id_base, setup.resource_id_mask)
    }

    pub fn from_setup_with_connection(
        setup: &SetupInfo,
        connection: ConnectionId,
    ) -> Result<Self, ResourceError> {
        Self::new_with_connection(
            setup.resource_id_base,
            setup.resource_id_mask,
            connection,
        )
    }

    pub fn new(base: u32, mask: u32) -> Result<Self, ResourceError> {
        Self::new_with_connection(base, mask, ConnectionId::new())
    }

    pub fn new_with_connection(
        base: u32,
        mask: u32,
        connection: ConnectionId,
    ) -> Result<Self, ResourceError> {
        if mask == 0 || mask & mask.wrapping_add(1) != 0 {
            return Err(ResourceError::InvalidSetup {
                reason: "resource-id-mask must be a non-zero contiguous low-bit mask",
            });
        }
        if base & mask != 0 {
            return Err(ResourceError::InvalidSetup {
                reason: "resource-id-base overlaps resource-id-mask",
            });
        }
        Ok(Self {
            connection,
            base,
            mask,
            capacity: u64::from(mask) + 1,
            next_offset: 0,
            next_generation: 1,
            live: HashMap::new(),
            borrowed: HashMap::new(),
            free: VecDeque::new(),
        })
    }

    pub fn connection_id(&self) -> ConnectionId {
        self.connection
    }

    pub fn capacity(&self) -> u64 {
        self.capacity
    }

    pub fn len(&self) -> usize {
        self.live.len()
    }

    pub fn borrowed_len(&self) -> usize {
        self.borrowed.len()
    }

    pub fn is_empty(&self) -> bool {
        self.live.is_empty() && self.borrowed.is_empty()
    }

    pub fn allocate(&mut self, kind: ResourceKind) -> Result<ResourceId, ResourceError> {
        if self.live.len() as u64 >= self.capacity {
            return Err(ResourceError::Exhausted {
                capacity: self.capacity,
            });
        }
        let raw = if let Some(raw) = self.free.pop_front() {
            raw
        } else {
            let mut attempts = 0u64;
            loop {
                if attempts >= self.capacity {
                    return Err(ResourceError::Exhausted {
                        capacity: self.capacity,
                    });
                }
                let offset = self.next_offset;
                self.next_offset += 1;
                if self.next_offset >= self.capacity {
                    self.next_offset = 0;
                }
                let candidate = self.base | offset as u32;
                attempts += 1;
                if !self.live.contains_key(&candidate)
                    && !self.borrowed.contains_key(&candidate)
                {
                    break candidate;
                }
            }
        };
        let generation = self.next_generation;
        self.next_generation = self.next_generation.wrapping_add(1).max(1);
        let id = ResourceId {
            raw,
            generation,
            connection: self.connection,
        };
        self.live.insert(raw, LiveResource { id, kind });
        Ok(id)
    }

    fn check_connection(&self, id: ResourceId) -> Result<(), ResourceError> {
        if id.connection != self.connection {
            return Err(ResourceError::WrongConnection {
                expected: self.connection,
                actual: id.connection,
            });
        }
        Ok(())
    }

    pub fn validate(&self, id: ResourceId, expected: ResourceKind) -> Result<(), ResourceError> {
        self.check_connection(id)?;
        if let Some(live) = self.live.get(&id.raw) {
            if live.id.generation != id.generation {
                return Err(ResourceError::WrongGeneration { raw: id.raw });
            }
            if live.kind != expected {
                return Err(ResourceError::WrongKind {
                    raw: id.raw,
                    expected,
                    actual: live.kind,
                });
            }
            return Ok(());
        }
        if id.is_borrowed() {
            if let Some(actual) = self.borrowed.get(&id.raw) {
                if *actual != expected {
                    return Err(ResourceError::WrongKind {
                        raw: id.raw,
                        expected,
                        actual: *actual,
                    });
                }
                return Ok(());
            }
        }
        Err(ResourceError::StaleHandle { raw: id.raw })
    }

    pub fn kind(&self, id: ResourceId) -> Option<ResourceKind> {
        if id.connection != self.connection {
            return None;
        }
        if let Some(live) = self.live.get(&id.raw) {
            return (live.id.generation == id.generation).then_some(live.kind);
        }
        if id.is_borrowed() {
            return self.borrowed.get(&id.raw).copied();
        }
        None
    }

    pub fn ownership(&self, id: ResourceId) -> Option<ResourceOwnership> {
        if id.connection != self.connection {
            return None;
        }
        if self
            .live
            .get(&id.raw)
            .is_some_and(|live| live.id.generation == id.generation)
        {
            return Some(ResourceOwnership::Owned);
        }
        (id.is_borrowed() && self.borrowed.contains_key(&id.raw))
            .then_some(ResourceOwnership::Borrowed)
    }

    /// Register a foreign XID for operations on this connection without
    /// transferring ownership.  Borrowed XIDs are never put on the free list.
    pub fn borrow(
        &mut self,
        raw: u32,
        kind: ResourceKind,
    ) -> Result<ResourceId, ResourceError> {
        if raw == 0 {
            return Err(ResourceError::InvalidBorrowed { raw });
        }
        if self.live.contains_key(&raw) {
            return Err(ResourceError::AlreadyOwned { raw });
        }
        if let Some(actual) = self.borrowed.get(&raw) {
            if *actual != kind {
                return Err(ResourceError::WrongKind {
                    raw,
                    expected: kind,
                    actual: *actual,
                });
            }
        } else {
            // Keep the local allocator from handing out an XID that is now
            // registered as borrowed, even if it was previously released.
            self.free.retain(|free_raw| *free_raw != raw);
            self.borrowed.insert(raw, kind);
        }
        Ok(ResourceId {
            raw,
            generation: 0,
            connection: self.connection,
        })
    }

    pub fn release_borrowed(&mut self, id: ResourceId) -> Result<ResourceKind, ResourceError> {
        self.check_connection(id)?;
        if !id.is_borrowed() {
            return Err(ResourceError::OwnedResource { raw: id.raw });
        }
        let kind = self
            .borrowed
            .remove(&id.raw)
            .ok_or(ResourceError::StaleHandle { raw: id.raw })?;
        Ok(kind)
    }

    pub fn release(&mut self, id: ResourceId) -> Result<ResourceKind, ResourceError> {
        self.check_connection(id)?;
        if id.is_borrowed() {
            return Err(ResourceError::BorrowedResource { raw: id.raw });
        }
        let live = self
            .live
            .get(&id.raw)
            .ok_or(ResourceError::StaleHandle { raw: id.raw })?;
        if live.id.generation != id.generation {
            return Err(ResourceError::WrongGeneration { raw: id.raw });
        }
        let removed = self.live.remove(&id.raw).expect("entry checked above");
        self.free.push_back(id.raw);
        Ok(removed.kind)
    }

    /// Invalidate every owned and borrowed handle, e.g. when the connection
    /// closes.  Foreign resources are only forgotten; no XID is freed.
    pub fn invalidate_all(&mut self) -> usize {
        let count = self.live.len() + self.borrowed.len();
        self.live.clear();
        self.borrowed.clear();
        self.free.clear();
        count
    }

    pub fn raw_base(&self) -> u32 {
        self.base
    }

    pub fn raw_mask(&self) -> u32 {
        self.mask
    }
}
