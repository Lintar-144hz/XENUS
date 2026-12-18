//! Bounded cache pressure registry (Rust port of `src/cache.c`).
//!
//! This is not a key/value cache: modules that own expensively cached data
//! (file-manager listing, security scan table, ...) register a release
//! callback and publish how many bytes they currently hold.  Under memory
//! pressure the engine calls those callbacks so the owners drop their data.
//!
//! Contract preserved from the C implementation:
//! * fixed `SLOTS` table, no allocation anywhere on the hot path;
//! * a slot keeps its identity (generation) across `set`/`trim`;
//! * `trim` snapshots eligible slots first, clears their accounting, then
//!   invokes callbacks, so a callback that unregisters/re-registers another
//!   cache cannot make the current pass call a stale or new callback;
//! * `xenus_cache_bytes()` saturates at `SIZE_MAX`;
//! * `tick` is rate limited to one enforcement pass per `CHECK_MS`.
//!
//! Deliberate differences from the C version (all fail-safe):
//! * name validation inspects at most `NAME_MAX` bytes, so a missing NUL
//!   terminator can never walk arbitrary memory (`strlen` did);
//! * `MemAvailable` is parsed allocation-free through the shared
//!   `system::read_meminfo` parser instead of `fopen`+`fgets`+`sscanf`;
//! * when `MemAvailable` is unavailable the engine keeps the caches instead
//!   of falling back to `sysinfo(2)` free-RAM (which over-reports pressure
//!   and would thrash).  Linux exposes `MemAvailable` since 3.14.
//!
//! Re-entrancy: release callbacks are expected to call back into this engine
//! (`xenus_cache_set`, `xenus_cache_unregister`, ...), exactly as the C
//! implementation allowed.  Every access therefore goes through a raw
//! pointer to the single global engine and borrows are scoped so that no
//! reference is alive while a callback runs.

use core::ffi::{c_char, c_int};
use core::ptr;

use crate::system;
use crate::util;

pub const SLOTS: usize = 8;
pub const NAME_MAX: usize = 24;
pub const BUDGET_BYTES: usize = 2 * 1024 * 1024;
pub const CHECK_MS: u64 = 10_000;
pub const LOW_KB: u64 = 64 * 1024;

/// C `void (*release)(void)`.
type Release = extern "C" fn();

#[derive(Clone, Copy)]
struct Slot {
    used: bool,
    releasable: bool,
    generation: u64,
    name_len: u8,
    name: [u8; NAME_MAX],
    bytes: usize,
    release: Option<Release>,
}

const EMPTY_SLOT: Slot = Slot {
    used: false,
    releasable: false,
    generation: 0,
    name_len: 0,
    name: [0; NAME_MAX],
    bytes: 0,
    release: None,
};

struct Cache {
    slots: [Slot; SLOTS],
    next_generation: u64,
    last_check_ms: u64,
}

impl Cache {
    const fn new() -> Self {
        Self {
            slots: [EMPTY_SLOT; SLOTS],
            next_generation: 0,
            last_check_ms: 0,
        }
    }
}

// XENUS is single-threaded by architecture; the C implementation used plain
// file-scope statics and callers contractually call from the event loop.
static mut CACHE: Cache = Cache::new();

/// Raw handle to the engine.
///
/// SAFETY: the engine is a single global, no thread ever touches it
/// concurrently (XENUS runs one `poll()` loop), so a raw pointer is used to
/// keep callbacks able to re-enter without overlapping `&mut` borrows.
#[inline]
fn cache() -> *mut Cache {
    // SAFETY: taking the address of the global does not read or write it, and
    // the engine is single-threaded.
    unsafe { ptr::addr_of_mut!(CACHE) }
}

/// SAFETY: `c` must come from `cache()` and `name` must be a bounded slice of
/// bytes the caller is allowed to read for the duration of the call.
unsafe fn find(c: *const Cache, name: &[u8]) -> Option<usize> {
    let slots = &(*c).slots;
    for (i, slot) in slots.iter().enumerate() {
        if slot.used && slot.name_len as usize == name.len() && slot.name[..name.len()] == *name {
            return Some(i);
        }
    }
    None
}

/// SAFETY: `c` must come from `cache()`.
unsafe fn total_bytes(c: *const Cache) -> usize {
    let slots = &(*c).slots;
    let mut total = 0usize;
    for slot in slots.iter() {
        if slot.used {
            total = total.saturating_add(slot.bytes);
        }
    }
    total
}

/// SAFETY: `c` must come from `cache()`.
unsafe fn register(c: *mut Cache, name: &[u8], release: Option<Release>) -> c_int {
    if let Some(i) = find(c, name) {
        (*c).slots[i].release = release;
        return 0;
    }
    let mut free = None;
    {
        let slots = &(*c).slots;
        for (i, slot) in slots.iter().enumerate() {
            if !slot.used {
                free = Some(i);
                break;
            }
        }
    }
    let i = match free {
        Some(i) => i,
        None => return -1,
    };
    let next = (*c).next_generation.wrapping_add(1);
    // Generation 0 is reserved for empty slots (memset in the C version).
    let next = if next == 0 { next.wrapping_add(1) } else { next };
    (*c).next_generation = next;
    let slot = &mut (*c).slots[i];
    slot.used = true;
    slot.releasable = false;
    slot.generation = next;
    slot.name_len = name.len() as u8;
    slot.name[..name.len()].copy_from_slice(name);
    slot.bytes = 0;
    slot.release = release;
    0
}

/// SAFETY: `c` must come from `cache()`.
unsafe fn set(c: *mut Cache, name: &[u8], bytes: usize, releasable: bool) {
    if let Some(i) = find(c, name) {
        let slot = &mut (*c).slots[i];
        slot.bytes = bytes;
        slot.releasable = releasable;
    }
}

/// SAFETY: `c` must come from `cache()`.
unsafe fn unregister(c: *mut Cache, name: &[u8]) {
    if let Some(i) = find(c, name) {
        (*c).slots[i] = EMPTY_SLOT;
    }
}

/// SAFETY: `c` must come from `cache()`.  Callbacks may re-enter the engine
/// and may unregister any slot, including their own.
unsafe fn trim(c: *mut Cache) -> c_int {
    let mut pending = [0usize; SLOTS];
    let mut generations = [0u64; SLOTS];
    let mut callbacks = [None::<Release>; SLOTS];
    let mut count = 0usize;
    let mut released = 0;

    // Snapshot eligible slots before any callback runs.  The borrow of the
    // engine ends here, so callbacks below are free to mutate it.
    {
        let cache = &mut *c;
        for i in 0..SLOTS {
            let slot = &cache.slots[i];
            if !slot.used || !slot.releasable || slot.bytes == 0 {
                continue;
            }
            let cb = match slot.release {
                Some(cb) => cb,
                None => continue,
            };
            pending[count] = i;
            generations[count] = slot.generation;
            callbacks[count] = Some(cb);
            count += 1;

            let slot = &mut cache.slots[i];
            slot.bytes = 0;
            slot.releasable = false;
        }
    }

    for n in 0..count {
        let i = pending[n];
        // Skip entries removed, replaced or re-registered by a callback.
        let (valid, cb) = {
            let slot = &(*c).slots[i];
            (
                slot.used && slot.generation == generations[n] && slot.release == callbacks[n],
                callbacks[n],
            )
        };
        if !valid {
            continue;
        }
        if let Some(cb) = cb {
            cb();
            released += 1;
        }
    }
    released
}

/// SAFETY: `c` must come from `cache()`.
unsafe fn enforce(c: *mut Cache) -> c_int {
    if total_bytes(c) > BUDGET_BYTES {
        return trim(c);
    }
    let available = system::mem_available_kb();
    if available != 0 && available < LOW_KB {
        return trim(c);
    }
    0
}

/// SAFETY: `c` must come from `cache()`.
unsafe fn tick(c: *mut Cache) {
    let now = util::now_ms();
    let last = (*c).last_check_ms;
    if last != 0 && now >= last && now - last < CHECK_MS {
        return;
    }
    (*c).last_check_ms = now;
    enforce(c);
}

/// Bounded, NUL-terminated name access.  Rejects NULL, empty and names of
/// `NAME_MAX` bytes or more without reading past the terminator.
///
/// SAFETY: `p` is either NULL or a valid C string for at least the bytes
/// inspected here; at most `NAME_MAX` bytes are read.
unsafe fn name<'a>(p: *const c_char) -> Option<&'a [u8]> {
    if p.is_null() {
        return None;
    }
    let bytes = p as *const u8;
    for n in 0..NAME_MAX {
        if *bytes.add(n) == 0 {
            if n == 0 {
                return None;
            }
            return Some(core::slice::from_raw_parts(bytes, n));
        }
    }
    None
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cache_register(
    name_: *const c_char,
    release: Option<Release>,
) -> c_int {
    match name(name_) {
        Some(n) => register(cache(), n, release),
        None => -1,
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cache_set(name_: *const c_char, bytes: usize, releasable: c_int) {
    if let Some(n) = name(name_) {
        set(cache(), n, bytes, releasable != 0);
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cache_unregister(name_: *const c_char) {
    if let Some(n) = name(name_) {
        unregister(cache(), n);
    }
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cache_bytes() -> usize {
    total_bytes(cache())
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cache_trim() -> c_int {
    trim(cache())
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cache_enforce() -> c_int {
    enforce(cache())
}

#[no_mangle]
pub unsafe extern "C" fn xenus_cache_tick() {
    tick(cache())
}
