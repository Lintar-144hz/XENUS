# Rust Rlib protocol and transport contracts (Stages 1–5)

These contracts are implemented by `rust/rlib` codecs, its native Unix
transport, the Stage 3 client/resource/event layer, Stage 4 input handling,
and the Stage 5 native graphics subsystem. They do not include C ABI or
application migration.

## Negotiated byte order

- Every request encoder and reply/event/error decoder implements X11
  `LSBFirst` (little-endian) wire format only, exposed as
  `request::SUPPORTED_BYTE_ORDER == ByteOrder::LsbFirst`.
- Connection setup sends the `LSBFirst` byte-order byte and rejects a setup
  response whose protocol version is byte-swapped (`SetupError::ByteOrderMismatch`).
  Codecs have no runtime byte-order switch.

## BIG-REQUESTS (`BigReqEnable`)

- Pass `big_requests = false` to encoders until connection setup has:
  1. confirmed the `BIG-REQUESTS` extension with `QueryExtension`;
  2. issued `BigReqEnable` (BIG-REQUESTS minor opcode `0`, length `1`) and
     received its reply's `maximum-request-length`.
- If `QueryExtension` reports the extension absent, BIG-REQUESTS stays disabled
  and the setup maximum request length remains in effect.
- A request whose standard 16-bit word count overflows fails with
  `EncodeError::BigRequestsRequired` while `big_requests == false`.
- After negotiation, `big_requests = true` encodes the extended layout:
  the 16-bit length is zero, an extra 32-bit length word is inserted at offset
  4, and that extended length is the total 32-bit word count including the
  32-bit request header and the extended length word (`body_words + 2`).

## Maximum request length (`Dmax`)

- The `maximum-request-length` returned by `BigReqEnable` is the server's
  `Dmax` in 32-bit units, including the request header and, for extended
  requests, the extra length word.
- `Connection::queue_request` validates framing and rejects any request whose
  total wire words exceed the negotiated `max_request_length()` with
  `ConnectionError::RequestTooLarge` before transmitting or assigning a
  sequence number.
- Standard requests are limited to `STANDARD_REQUEST_MAX_WORDS == 65535` total
  words (including the header); extended requests add
  `BIG_REQUEST_HEADER_WORDS == 2` overhead words relative to their body.

## Transport and connection setup (Stage 2)

- `Display` accepts local Unix `DISPLAY` forms (`:N`, `:N.S`, `unix:N`,
  `unix/:N`, etc.) and rejects remote/TCP displays.  Socket path is
  `/tmp/.X11-unix/XN`; on Linux, if the filesystem socket fails, the client
  tries the matching Linux abstract-namespace name.
- `XAuthority` parses bounded big-endian `.Xauthority` records, selects
  `MIT-MAGIC-COOKIE-1` entries for the requested display number, preferring
  exact local hostname matches before `FamilyWild`.  The authority file is
  size-limited and read with a hard cap; authentication cookie debug output
  is always redacted and cookies are never logged or included in errors.
- Setup sends protocol 11.0 with `LSBFirst` and optional authentication data,
  then parses a bounded success/failure setup packet including screens,
  depths, visuals, formats, and keycode range.
- `Connection` uses buffered partial read/write I/O, optional read/write
  timeouts, and reports distinct EOF/closed, timeout, zero-write, I/O, and
  protocol failures.
- Server reply lengths and GenericEvent lengths are bounded by
  `MAX_SERVER_PACKET_BYTES` (16 MiB) before reading payload.  Asynchronous
  events, errors, and replies for other sequence numbers observed while
  waiting for a requested reply are decoded/validated and queued with bounded
  queue counts and bytes.

## Stage 3 client, resources, and events

- `ResourceManager` allocates client XIDs from the setup `resource-id-base`
  and contiguous `resource-id-mask`. Handles carry a generation; releasing a
  handle invalidates it, reusing its XID yields a new generation, wrong-kind
  use is rejected, and exhaustion returns `ResourceError::Exhausted`.
- `Client` coordinates `Connection`, the resource manager, a bounded
  `EventQueue`, and a bounded atom cache. Window operations are
  fire-and-forget and return request sequence numbers; reply-bearing methods
  verify the reply sequence and decode with the Stage 1 validators.
  Destroying a window releases its handle only after the request was queued
  successfully, after which stale handles are rejected before any wire I/O.
- Properties support raw format 8 bytes and little-endian `u16`/`u32` helpers
  for formats 16 and 32. `get_property_all` reads in 64 KiB-word chunks with
  an explicit byte limit (`ClientError::PropertyTooLarge`), validates
  type/format consistency between chunks, and reports
  `PropertyInconsistent`/overflow errors rather than unchecked offsets.
  Large writes rely on the connection's negotiated BIG-REQUESTS `Dmax`.
- `EventQueue` limits both event count and total retained bytes. Push is
  recoverable on full/decode errors; `dispatch_matching` preserves relative
  order and removes only matching events after all queued events decode.
  Coalescing is opt-in and only merges adjacent MotionNotify events with the
  same event-window/child/state/same-screen/detail/send-event key, or adjacent
  same-window Expose rectangles with the same `send_event` bit into their
  bounding box while preserving conservative repaint semantics and count.
  Server-generated and synthetic Expose events are never merged. Expose
  coalescing is skipped when the union would not fit 16-bit coordinates.
- `Client::poll_event`/`wait_event` move validated asynchronous events from
  the connection into the queue without silently dropping replies or errors;
  async protocol errors remain available through `take_error`. Event queue
  overflow is reported explicitly and a deferred event is retained rather
  than discarded.

## Stage 4 input system

- `input` provides `Keycode`, `Keysym`, `KeyboardMapping`,
  `ModifierMapping`, `ModifierState`, `FocusState`, `GrabOwnership`,
  `GrabOwnershipState`, and aggregate `InputState`, exposed through
  `Client::input_state()`.
- Core request encoders cover Get/ChangeKeyboardMapping, Get/SetModifierMapping,
  Grab/UngrabKeyboard, Grab/UngrabPointer, plus existing QueryPointer,
  TranslateCoords, Get/SetInputFocus, and pointer event-mask selection.
  Keyboard and pointer events update client-side modifier/button/focus state
  only after the event is accepted into the bounded event queue.
- Modifier tracking uses the retrieved modifier mapping: non-lock modifier
  keys set/clear their server-reported modifier bit, Caps Lock toggles on
  key press, and button/motion/query-pointer masks track pointer buttons and
  modifiers. Keysym lookup is core single-group: Shift selects column 1 when
  available, otherwise column 0; zero keysyms are absent.
- Focus state caches Get/SetInputFocus and FocusIn/FocusOut transitions. A
  matching FocusOut clears the known focus window to unknown; GetInputFocus
  restores authoritative `None`, `PointerRoot`, or `Window(raw)` state.
- Grab APIs return the full server status (`Success`, `AlreadyGrabbed`,
  `InvalidTime`, `NotViewable`, `Frozen`); ownership is recorded only on
  `Success` and preserved on known non-success statuses or matching server
  errors. Timeout, flush/I/O failure, closed connection, malformed reply, or
  other post-send ambiguity marks ownership `GrabOwnershipState::Uncertain`;
  `keyboard_grab`/`pointer_grab` then return `None` (no ownership claim) and
  `release_grabs` still attempts cleanup for both grabs. Ungrab on a known
  grab keeps ownership when the server timestamp rule would ignore it and
  clears it when the ungrab is known to release; ambiguous ungrabs preserve
  `Uncertain` unless issued with `CurrentTime`.
- `MappingNotify` invalidates only the affected cache: `Keyboard` clears the
  keyboard mapping, `Modifier` clears the modifier mapping, and `Pointer` or
  unknown request categories leave both intact. Cached state is updated only
  after the event is accepted into the bounded queue.
- Connection asynchronous queue overflow retains a deferred packet rather
  than dropping an already-read event, error, or reply; callers must drain
  the consuming queue and retry the same wait/poll operation.

## Stage 5 native graphics subsystem

- `graphics` defines typed GC values/masks, `GraphicsContext`, `Pixmap`,
  `Font`, `Drawable` (window, pixmap, or root), geometry (`Point`,
  `Rectangle`, `Segment`, `Arc`), `Image`, `Rgb`, SHAPE types, and
  `GraphicsError`. GCs, pixmaps, and fonts are generational handles allocated
  through the existing `ResourceManager`; stale, wrong-kind, or released
  handles are rejected before wire I/O. Freeing a resource releases its local
  handle only after the free request is queued successfully.
- Protocol request encoders cover CreateGC, ChangeGC, CopyGC, FreeGC;
  CreatePixmap, FreePixmap; PutImage, GetImage; ClearArea, CopyArea,
  CopyPlane; PolyPoint, PolyLine, PolySegment, PolyRectangle, PolyFillRectangle,
  PolyArc, PolyFillArc, FillPoly; OpenFont, CloseFont, QueryFont; ImageText8
  and ImageText16; AllocColor, AllocNamedColor, FreeColors, QueryColors,
  LookupColor; and SHAPE QueryVersion, Rectangles, Mask, Combine, Offset,
  QueryExtents, SelectInput, InputSelected, GetRectangles. Every encoder
  validates field ranges, list emptiness/count limits, masks, dimensions,
  depth, geometry, and can return `EncodeError::BigRequestsRequired`; large
  PutImage payloads use the existing negotiated BIG-REQUESTS path and Dmax
  validation.
- Image APIs validate format/depth against the setup-pixmap format actually
  advertised for the depth, require positive dimensions, enforce Bitmap depth
  1 and ZPixmap/XYPixmap drawable-depth consistency when known, reject
  GetImage Bitmap, validate `left_pad` against the bitmap scanline pad,
  validate exact scanline-padded payload length with overflow checks, and
  reject MSBFirst image byte order (this client is LSBFirst). GetImage replies
  validate depth, visual, exact reply length, and expected payload size.
  SHAPE is negotiated through QueryExtension and QueryVersion: absence is
  reported as `Ok(None)`/`GraphicsError::ExtensionUnavailable`, opcodes below
  128 and unsupported major versions are rejected, and no SHAPE requests are
  sent when the extension is absent.
- Color APIs use the default screen colormap or a caller-supplied nonzero
  colormap and decode exact fixed/variable reply lengths. Visual and pixmap
  format queries expose only information advertised by X11 setup.
- Stage 5 boundaries: core X11 protocol only, no libX11/XCB or external
  dependencies, no `unsafe`, no GPU acceleration, no adaptive-resolution,
  upscaling, or frame-interpolation logic, no C ABI, and no application
  migration. Text drawing is implemented through ImageText8/ImageText16;
  PolyText8/PolyText16 are not exposed in this stage.

## Stage 4 boundaries

- Input injection and extension protocol beyond BIG-REQUESTS are not part of
  Stage 4; Stage 5 graphics covers GCs, pixmaps, images, colors, core fonts,
  drawing, and SHAPE as described above.
- Only `LSBFirst` Unix-socket X11 connections are supported.
- `EventQueue` coalescing is off by default; bounding-box Expose coalescing is
  conservative (larger than original damage) and skipped when unrepresentable.
- Focus set/grab requests are fire-and-forget for async protocol errors;
  explicit ownership/cleanup is client-side and does not wait for server
  confirmation beyond reply-bearing operations.

## Stage 2 boundaries

- Unix-domain sockets only; no TCP, remote displays, or MSBFirst connections.
- No C ABI, window management, rendering, or application migration.
- Replies/events preserve unknown extension enums where their types include an
  `Unknown` variant; request encoders and fixed protocol enums are validated.
- `rustfmt` and `clippy` are not available in this environment; builds/tests
  are run with `RUSTFLAGS='-D warnings'`.

## Stage 0 connection, ownership, and event-loop contract

- **Single owner:** `Connection` (and `Client`) owns exactly one X11 stream. `Connection::fd()` / `Client::connection_fd()` returns a borrowed `RawFd` for `poll`/`select` readiness only. The caller must not close it or read/write it directly; the owner closes it on drop/`close`. Closing invalidates every handle from that connection.
- **Identity and handles:** every `ResourceManager` has a process-local `ConnectionId`; `ResourceId` carries raw XID, generation, and connection identity. Validation rejects wrong connection, wrong kind, and stale generation before wire I/O. Owned handles have generation >= 1.
- **Borrowed/foreign XIDs:** `ResourceManager::borrow` and `Client::borrow_window` register a foreign XID without transferring ownership. Borrowed handles are validated and usable for protocol operations, but owned release/destroy paths reject them; `release_borrowed`/`forget_window` only forget the local entry and never send a free request. Cleanup only invalidates local entries.
- **Event loop:** `Client::poll_event()` and `Connection::poll_event()` are non-blocking and return `Ok(None)` when the socket has no complete packet. Integrate with `poll()` by waiting for readiness on the borrowed fd, then draining with `poll_event()` until it returns `None`. No event loop, timer thread, or idle wake-up is created by the library.
- **Timeout/disconnect/wake-up:** read/write timeouts are configurable (`set_read_timeout`, `set_write_timeout`); timeout maps to `Timeout`, peer EOF maps to `Closed`, and other transport errors map to `Io`/`WriteZero`. Descriptor readiness is the only wake-up. Queued capacity/depth saturation maps to `QueueLimitExceeded`; deferred server packets are preserved rather than dropped.
- **Error classes:** protocol/decode/server errors, asynchronous server errors (`take_error`), transport errors, timeout, closed connection, invalid resource, and invalid connection are distinct Rust enum variants and distinct C ABI statuses (`XR_ERR_PROTOCOL`, `XR_ERR_CONNECTION`, `XR_ERR_TIMEOUT`, `XR_ERR_CLOSED`, `XR_ERR_RESOURCE`, `XR_ERR_QUEUE`, `XR_ERR_ARG`).
