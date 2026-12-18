# Cache engine

XENUS keeps one bounded registry of *releasable* caches. It is not a key/value
cache: modules that own expensively derived data (file-manager listing,
security scan table) register a release callback and publish the number of
bytes they currently hold. When memory is short, the engine calls those
callbacks so each owner drops its data on its own terms.

```
owner module ──register(name, release)──►  engine (8 fixed slots)
             ──set(name, bytes, releasable)──►
             ◄──release() callback──            (under pressure)
```

## Where it lives

| Layer | File |
|-------|------|
| Implementation | `rust/ucore/src/cache.rs` (Rust, linked into `libxenus_ucore.a`) |
| C API (unchanged) | `src/cache.h` |
| Reference implementation | `src/cache.c` (not compiled into the product) |
| Contract test | `tests/cache_test.c` |
| Equivalence test | `tests/cache_equiv_test.c` (Rust vs C reference, same call trace) |
| A/B benchmark | `tests/cache_bench.c` (`make bench-cache`) |

The C ABI is byte-for-byte the one in `src/cache.h`; `extern "C"` symbols are
exported from the Rust static library and every existing caller
(`src/fm.c`, `src/security/scanner.c`, `src/main.c`, tests) is unchanged.

`src/cache.c` is kept as the reference oracle for the equivalence test. Its
symbols are renamed at compile time (`-Dxenus_cache_*=xenus_cache_ref_*`,
`CACHE_REF_RENAMES` in the `Makefile`) so both implementations can be linked
into one test binary.

## Policy

* **Bounded**: 8 slots, 23-byte names, no heap allocation anywhere. The state
  is one static struct of ~8 × 64 bytes.
* **Budget**: 2 MiB of tracked bytes; above it one `trim` pass runs.
* **Pressure**: when `/proc/meminfo` reports `MemAvailable` below 64 MiB, one
  `trim` pass runs. Unknown availability means *no* trim (fail safe).
* **Rate limit**: `xenus_cache_tick()` does at most one enforcement pass per
  10 s (`CLOCK_MONOTONIC`). It is called from the existing `poll()` loop; the
  engine has no thread, timer or fd of its own.
* **Eviction**: only entries the owner marked `releasable` and that hold
  non-zero bytes are released. Non-releasable data (open file manager, live
  scan) is never touched.
* **Invalidation**: `xenus_cache_unregister()` drops the slot; `set()` with
  zero bytes makes it ineligible. A release callback may re-enter the engine
  and unregister/re-register any slot — the current pass revalidates
  `(used, generation, release)` before invoking each callback, so stale or
  newly registered callbacks are never called.

## Benchmark

`make bench-cache` builds one binary containing both implementations and runs
the same workload through each, alternating order and keeping the best of
three rounds. Timing uses `CLOCK_PROCESS_CPUTIME_ID`; the `enforce` case
reports the median single call because `/proc` reads under PRoot have a long
tail.

Measurements on this container (x86_64, release build; ARM64 will differ in
absolute numbers):

| operation | C reference | Rust | ratio |
|-----------|------------:|-----:|------:|
| `register` (existing name) | 88 ns | 26 ns | 3.4× faster |
| `register` (new slot) | 96 ns | 33 ns | 2.9× faster |
| `set` | 8.6 ns | 10.7 ns | 0.80× |
| `bytes` | 8.9 ns | 8.5 ns | 1.04× |
| `trim` (4 callbacks) | 420 ns | 446 ns | 0.94× |
| `enforce` (reads `/proc/meminfo`) | 199 µs¹ | 139 µs¹ | ~2× faster (p10) |

¹ Dominated by `/proc` I/O in this sandbox; the numbers are for comparing the
two parsers, not as an absolute cost on a device. `register` is faster because
the C version formats the slot name with `snprintf`.

RSS delta across the whole run is noise (±64 KiB, dominated by the Rust
runtime's own startup); the engine itself allocates nothing.

## Deliberate differences from the C implementation

1. Name validation reads at most 24 bytes, so a caller-supplied string without
   a terminator cannot make the engine walk arbitrary memory (`strlen` could).
2. `/proc/meminfo` is parsed by the shared allocation-free line scanner in
   `system::read_meminfo` instead of `fopen` + `fgets` + `sscanf`.
3. If `MemAvailable` is missing the engine does not trim. The C version fell
   back to `sysinfo(2)` free RAM, which reports much harsher pressure than
   `MemAvailable` and would release caches that the kernel would have kept.
   XENUS targets Linux ≥ 3.14 (Termux/PRoot), which always exposes the field.
