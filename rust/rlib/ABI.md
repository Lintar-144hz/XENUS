# XENUS Rlib C ABI (Stage 7)

`include/xenus_rlib.h` is the stable C interface over the safe `xenus-rlib` Rust
core. It speaks the native X11 protocol directly and has no libX11/XCB
dependency. The header is ABI version 1 (`XR_ABI_VERSION`).

## Boundary and safety

- The safe core in `rust/rlib/src/` remains `#![forbid(unsafe_code)]`.
- `rust/rlib/capi/` is the only crate with unsafe FFI code and compiles with
  `#![deny(unsafe_op_in_unsafe_fn)]`.
- Every `unsafe` block is limited to raw pointer/`CStr` conversion, returning
  heap pointers from `Box::into_raw`, reclaiming them in `xr_connection_close`,
  copying caller buffers, and writing output pointers. Each block carries a
  `SAFETY:` justification.
- All exported entry points are `extern "C"` and wrap their body in
  `catch_unwind`; a Rust panic is converted to `XR_ERR_INTERNAL` and never
  unwinds across the ABI. `panic = "abort"` is set for the release profile.
- No Rust internal type is exposed in the header. Only `#[repr(C)]` value types,
  fixed-width integers, opaque token typedefs, and `xr_connection_t` appear.

## Ownership and lifetime

| Object | Creation | Release | Owner |
| --- | --- | --- | --- |
| `xr_connection_t *` | `xr_connection_open` | `xr_connection_close` | Caller |
| `xr_window_t` | `xr_window_create` | `xr_window_destroy` | Connection |
| `xr_gc_t` | `xr_gc_create` | `xr_gc_free` | Connection |
| `xr_pixmap_t` | `xr_pixmap_create` | `xr_pixmap_free` | Connection |
| `xr_font_t` | `xr_font_open` | `xr_font_close` | Connection |

- Resource handles are opaque connection-local tokens generated monotonically;
  `0` (`XR_INVALID_HANDLE`) is invalid. A stale, wrong-kind, or foreign handle
  is rejected with `XR_ERR_RESOURCE` before any wire I/O.
- Closing a connection releases all server resources through the X11 close
  and invalidates every token issued by that connection.
- The library never retains caller pointers. Input arrays/strings are consumed
  during the call; output buffers are copied into caller storage. A buffer that
  is too small fails with `XR_ERR_BUFFER` and does not truncate silently.
- The `payload` pointer in `xr_event_t` points into connection-owned storage
  and is valid only until the next Rlib call on that connection. `xr_event_t`
  fields otherwise contain copied values. `window_handle` is `0` when the raw
  window is not one created by this connection.
- `xr_last_error()` returns a thread-local NUL-terminated string valid until
  the next Rlib call on that thread; `xr_take_error()` transfers one pending
  asynchronous X11 error into caller storage and returns `1`, or `0` when none
  is pending.

## Concurrency and reuse

A connection is single-threaded: it must not be used concurrently from
multiple threads and handles must not be used after their connection closes.
Separate connections may be used on separate threads. This matches the
single `poll()`/blocking-I/O design of the core client and introduces no
background threads.

## Errors and events

- Status codes are negative `xr_status_t` values; `XR_OK == 0`. `xr_last_error`
  supplies a human-readable detail for the latest failure.
- Asynchronous server errors are never silently dropped: the core retains them
  in its bounded queue and `xr_take_error` exposes them in order. The migrated
  App API window module drains and logs them after operations.
- Events are decoded with the same validated wire decoder as the Rust client.
  Core codes match X11 (`2` KeyPress, `12` Expose, `22` ConfigureNotify,
  `33` ClientMessage, etc.); `payload`/`data_len` expose GenericEvent and
  unknown raw packets. Every event is copied into caller-owned `xr_event_t`.

## Validation

Requests validate masks, enum values, dimensions, image lengths/overflow, and
reply packet lengths before encoding or accepting data. Untrusted reply and
event packets are bounded by the connection packet limit (16 MiB) and exact
length checks. Unsupported operations return `XR_ERR_UNSUPPORTED` rather than
silently degrading.

## Build integration

`rust/rlib/capi` builds a `staticlib` named `libxenus_rlib_capi.a`. C targets
compile with `-Irust/rlib/include` and link the archive plus the platform Rust
runtime libraries. The XENUS Makefile keeps libX11 linked while unmigrated C
modules remain. Because rustc 1.75 embeds identical `std` symbols in both the
UCore and Rlib static archives, the Makefile uses
`-Wl,--allow-multiple-definition` for links that include both.

## Stage 0 additions (ABI v1 compatible)

No existing `xr_status_t`, struct layout, or function signature was changed. Added statuses and functions only:

- `XR_ERR_TIMEOUT = -10`, `XR_ERR_CLOSED = -11`.
- `xr_connection_fd(conn)` returns the borrowed readiness descriptor (`-1` for invalid/null); never close it. `xr_connection_id(conn)` returns the connection identity. `xr_connection_set_timeouts(conn, read_ms, write_ms)` configures timeouts (`0` disables). `xr_connection_pending_events(conn)` reports the buffered client event queue length.
- `xr_window_borrow(conn, raw_xid, out_window)` registers a foreign XID as borrowed; `xr_window_forget` forgets it locally with no wire request; `xr_window_is_owned` returns 1 owned, 0 borrowed, or negative status on invalid input.
- Borrowed windows work with geometry, property, input and drawable APIs, but `xr_window_destroy` rejects them with `XR_ERR_RESOURCE`; use `xr_window_forget` to drop only the local token without sending a free request. Tokens from another connection are rejected with `XR_ERR_RESOURCE`.
- Invalid/stale resource handles now return `XR_ERR_RESOURCE` consistently (previously some returned `XR_ERR_ARG`).
