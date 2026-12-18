# XENUS Rlib Stage 0 baseline

Environment: Linux aarch64, 8 vCPU Cortex-A55, Xvfb 1024x768x24 (software),
rustc/cargo from the workspace toolchain.  These numbers are a reference for
the existing C/libX11 path, not an Rlib comparison: Rlib has no transport or
client benchmark yet.

## Existing test baseline (re-run before Stage 1 edits)

- `cargo test --manifest-path rust/ucore/Cargo.toml --offline --locked`:
  13 passed, 0 failed.
- `cargo test --manifest-path rust/installer/Cargo.toml --offline --locked`:
  0 tests, success.
- `cargo test --manifest-path rust/desktop/Cargo.toml --offline --locked`:
  0 tests, success, 10 pre-existing warnings.
- The existing `xenus` binary was observed; no existing XENUS application file
  or binary was modified for Stage 0/1.

## Xlib microbenchmark

Harness: `bench/xlib_baseline.c` (standalone C, links `-lX11`).

```sh
cc -O2 -Wall -Wextra bench/xlib_baseline.c -lX11 -o /tmp/xlib_baseline
for i in 1 2 3; do
  xvfb-run -a -s '-screen 0 1024x768x24' /tmp/xlib_baseline
done
```

All values are microseconds per operation, except `event_send_drain_us` which
is per event including its share of the batch sync/drain.

| Metric | Run 1 | Run 2 | Run 3 |
|---|---:|---:|---:|
| open_close_us | 4025.89 | 3281.60 | 4179.38 |
| sync_roundtrip_us | 221.76 | 199.73 | 201.38 |
| window_batch_us | 8.31 | 6.27 | 8.46 |
| property_set_us | 1.96 | 1.30 | 1.83 |
| property_get_us | 269.30 | 237.22 | 241.52 |
| draw_batch_us | 1.02 | 1.23 | 1.15 |
| event_send_drain_us | 2.95 | 3.71 | 3.48 |

Workload definitions are in the harness: 200 display open/close cycles; 1000
create/map/destroy triples per batch; 2000 16-byte property sets plus 500
round-trip gets; 20k fill-rectangle/line pairs on a pixmap; 1000 self-sent
ClientMessage events synced and drained.

When Rlib gets a transport, add an equivalent benchmark and compare the same
workloads on the same machine/X server, reporting all runs rather than only the
best one.  Xvfb removes real compositor/window-manager effects, so absolute
values are not meaningful for a physical Termux:X11 session.

## Stage 1 verification

The Stage 1 suite is run with:

```sh
cargo test --manifest-path rust/rlib/Cargo.toml --offline
RUSTFLAGS='-D warnings' cargo test --manifest-path rust/rlib/Cargo.toml --offline
```

`rustfmt` and `clippy` are not installed in this environment; the crate was
compiled with warnings denied instead.

Stage 1 deliberately has no transport, connection setup, extension
negotiation, C ABI, or application integration.
