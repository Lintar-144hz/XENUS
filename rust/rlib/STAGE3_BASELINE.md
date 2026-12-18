# Stage 3 performance baseline

Measured on the workspace aarch64 Linux environment under `xvfb-run`
(1024x768x24 software Xvfb), release build, three separate runs:

```sh
xvfb-run -a env RUSTFLAGS='-D warnings' \
  cargo run --manifest-path rust/rlib/Cargo.toml --release --offline \
  --example stage3_baseline
```

These are absolute Rlib baselines, not comparisons against libX11 (no
performance improvement is claimed). Xvfb runs on a shared host, so scheduler
noise is visible, especially in property round trips and one event run.

| Metric | Run 1 | Run 2 | Run 3 |
|---|---:|---:|---:|
| Window map/configure/unmap requests/sec | 105,592 | 156,241 | 258,796 |
| 32-byte property change+get roundtrips/sec | 8,672 | 3,494 | 1,082 |
| 300,000-byte property change+get, MB/s | 36.3 | 12.2 | 6.6 |
| Synthetic event dispatch, events/sec | 14,715,798 | 15,291,006 | 1,982,410 |
| Synthetic event dispatch, ns/event | 68.0 | 65.4 | 504.4 |
| Process CPU time (`/proc/self/stat`, USER_HZ=100), ms | 120 | 120 | 200 |
| RSS start / end / peak kB | 832 / 6868 / 6868 | 820 / 6752 / 6752 | 820 / 6680 / 6680 |

Workload details:

- **Window throughput**: 2,000 iterations of `MapWindow` + `ConfigureWindow` +
  `UnmapWindow` on one live 64x64 window (6,000 fire-and-forget requests),
  followed by one `GetGeometry` round trip to synchronize the stream.
- **Property throughput**: 1,000 iterations of 32-byte format-8
  `ChangeProperty` followed by a `GetProperty` round trip, verifying every
  returned byte sequence.
- **Large property**: one 300,000-byte format-8 `ChangeProperty` using
  BIG-REQUESTS, followed by chunked `get_property_all` and byte comparison.
- **Event dispatch**: 50,000 prebuilt 32-byte MapNotify packets pushed into a
  local `EventQueue` and dispatched through `dispatch_matching`; this measures
  local decode/dispatch overhead, not socket or server event generation.
- **Memory/CPU**: RSS from `/proc/self/status` and user+system ticks from
  `/proc/self/stat`; a process-level baseline only. Allocations are not
  individually counted because the crate remains dependency-free and
  unsafe-free; direct allocation instrumentation is a remaining limitation.
