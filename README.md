<div align="center">

# XENUS

### Solo Coding Desktop Environment

*Minimal desktop. Maximum control.*

A lightweight Linux desktop environment written from scratch in **C11 + Xlib**,
with a Rust runtime for platform services.

<br>

![Version](https://img.shields.io/badge/version-0.2-1f6feb?style=flat-square)
![Language](https://img.shields.io/badge/C-11-555555?style=flat-square&logo=c&logoColor=white)
![Toolkit](https://img.shields.io/badge/Xlib-X11-555555?style=flat-square&logo=xorg&logoColor=white)
![Build](https://img.shields.io/badge/build-make-555555?style=flat-square&logo=gnu&logoColor=white)
![Platform](https://img.shields.io/badge/platform-Linux%20%C2%B7%20ARM64-555555?style=flat-square&logo=linux&logoColor=white)
![Runtime](https://img.shields.io/badge/runtime-libX11%20%C2%B7%20libcrypt%20%C2%B7%20libc-3fb950?style=flat-square)
![Tests](https://img.shields.io/badge/tests-1%2C738%20checks-3fb950?style=flat-square)
![License](https://img.shields.io/badge/license-MIT-3fb950?style=flat-square)
![Rust](https://img.shields.io/badge/Rust-Native-orange?logo=rust&logoColor=white)

<br>

<img src="screenshot-desktop.png" alt="XENUS desktop" width="880">

<sub><i>Captured from an earlier revision. The current Harbor shell uses traffic-light controls and a floating dock.</i></sub>

<br><br>

<table>
  <tr>
    <td align="center">
      <img src="screenshot-menu.png" alt="XENUS application menu" width="280"><br>
      <sub><b>Application Menu</b></sub>
    </td>
    <td align="center">
      <img src="screenshot-firefox.png" alt="Firefox running on XENUS" width="280"><br>
      <sub><b>Applications</b></sub>
    </td>
    <td align="center">
      <img src="screenshot-missing.png" alt="XENUS missing program notice" width="280"><br>
      <sub><b>Missing Program Notice</b></sub>
    </td>
  </tr>
</table>

</div>

---

## Overview

XENUS is a small, readable desktop environment built directly on core X11.
It runs as **one process, one thread and one `poll()` loop** — no background
daemon, no worker pool, no GTK/Qt/Electron, and no compositor.

The design targets modest hardware. The reference system is an **ARM64** phone
running Ubuntu under **PRoot** with **Termux:X11**, but the code has no
architecture-specific flags and is intended to run on ordinary Linux desktops.

| | |
|---|---|
| **Version** | 0.2 |
| **Desktop** | C11 + Xlib |
| **Platform services** | Rust (UCore, runner, installer, safety helpers) |
| **Display stack** | Xlib — core X11 only |
| **Build system** | GNU Make + Cargo |
| **Process model** | One process · one thread · one `poll()` loop |
| **Runtime dependencies** | `libX11`, `libcrypt`, `libc` |
| **Binary size** | ~520 KB (~450 KB stripped) |
| **Primary target** | ARM64 Linux — Ubuntu/Fedora under PRoot + Termux:X11 |
| **Status** | Active development |
| **License** | MIT |

## Quick Start

```sh
# Build from this checkout
make

# Install to /usr (requires root)
sudo make install

# Launch the desktop
xenus
```

Run without installing:

```sh
make run
```

Update or repair an installation by repeating `make && sudo make install`.
Remove it safely with `sudo make uninstall`. See [Installation](#installation)
for prefixes, staging and uninstall guarantees.

## Documentation

| Document | Contents |
|---|---|
| [`docs/INSTALL.md`](docs/INSTALL.md) | Native installer, standard paths, reinstall and safe uninstall |
| [`docs/RUNNER.md`](docs/RUNNER.md) | Universal Application Runner, direct exec, CLI and Alt+F2 |
| [`docs/XENUS_APP_API.md`](docs/XENUS_APP_API.md) | App API, event queue, windows, notifications and plugin ABI |
| [`docs/UCORE.md`](docs/UCORE.md) | UCore runtime, snapshots, registries, events and hardware probe |
| [`docs/XFCE_REFERENCE.md`](docs/XFCE_REFERENCE.md) | XFCE reference mapping, licensing policy and phased roadmap |
| [`docs/BIOS.md`](docs/BIOS.md) | XENUS BIOS / X-FIRM pages and recovery boundaries |
| [`config/xenus-config.sample`](config/xenus-config.sample) | Annotated configuration template |

---

## Table of Contents

- [Overview](#overview)
- [Quick Start](#quick-start)
- [Documentation](#documentation)
- [Status](#status)
- [Features](#features)
- [Keyboard Shortcuts](#keyboard-shortcuts)
- [Architecture](#architecture)
- [Security](#security)
- [App API and Plugins](#app-api-and-plugins)
- [HAL](#hal)
- [Build](#build)
- [Installation](#installation)
- [Run](#run)
- [Debug](#debug)
- [Testing](#testing)
- [Configuration](#configuration)
- [Design Notes](#design-notes)
- [Platform Support](#platform-support)
- [Roadmap](#roadmap)
- [Limitations](#limitations)
- [Contributing](#contributing)
- [License](#license)
- [Screenshots](#screenshots)

---

## Status

### Working today

| Area | Summary |
|---|---|
| **Window manager** | Native reparenting WM with Harbor chrome, focus-follows-mouse, move/resize, snap, maximize, `Alt+Tab`, fullscreen and four workspaces |
| **Desktop shell** | Harbor top bar and floating dock, searchable application menu, `Alt+F2` launcher, desktop shortcuts, notification center |
| **Built-in apps** | File manager, text editor, Settings, Control Center, System Center, Security Center |
| **Application runner** | `xenus run` for GUI and CLI programs via direct `fork`+`execv`; explicit-only shell mode |
| **Platform services** | UCore registries and events, typed Config Manager, security gate and sandbox tiers |
| **Installation** | Native Rust installer with checksummed manifest, idempotent reinstall and safe uninstall |
| **Quality** | **1,738 checks** across headless and Xvfb suites; single-process lifecycle with no new daemons |

### In development

- **XFCE-referenced workflow** — session management, configuration channels,
  panel modules, settings pages, notifications, wallpaper and file-management
  parity are tracked in [`docs/XFCE_REFERENCE.md`](docs/XFCE_REFERENCE.md).
- **HAL ↔ desktop integration** — `libhal.a` builds and passes its tests, but the
  desktop does not link it yet; panel status glyphs are still decorative.
- **Settings pages** — Personalization and Desktop are functional; Display,
  Input, Sound, Applications, System, Security, Android Integration and About
  are placeholders.

### Not implemented yet

Real system tray (`_NET_SYSTEM_TRAY` / XEmbed), built-in terminal, clipboard,
power management, live network/device status, `.desktop` session entry and a man
page. See [Roadmap](#roadmap).

---

## Features

### Window management

- Reparenting frames with Harbor chrome: traffic-light controls on the left and
  the title beside them.
- Focus-follows-mouse, or click-to-focus with `focus_follows_mouse=0`.
- `Alt`+drag to move; `Alt`+right-drag or a 5 px edge drag to resize.
- Double-click the title bar to maximize; `Alt+Up` / `Alt+Down` to maximize or
  minimize.
- Half-screen snap with `Alt+Left` / `Alt+Right`.
- `Alt+Tab` / `Shift+Alt+Tab`, `Alt+F4`, `Alt+D` show desktop.
- Four workspaces with `Ctrl+Alt+Left/Right` and
  `Ctrl+Alt+Shift+Left/Right`.
- Fullscreen through `_NET_WM_STATE_FULLSCREEN`.
- Graceful close via `WM_DELETE_WINDOW`; an application that does not advertise
  the protocol is never force-killed — a notice explains why.

### Desktop shell

- **Top bar** — XENUS mark, active application menu (About/Hide/Close), Window
  menu, Help menu, status glyphs and a configurable clock.
- **Floating dock** — launcher, one tile per running application, window-count
  badge, per-window running dots and a lifted focused tile. Left click
  focuses/restores, middle click closes, right click opens the app menu.
- **Application menu** — pinned entries plus every
  `/usr/share/applications/*.desktop`; type to search, arrows to move, `Enter`
  to run, `Esc` to close.
- **Run Dialog** — `Alt+F2` executes through the Universal Application Runner or
  opens a URL in the detected browser. Prefix `!` for an explicit shell.
- **Desktop** — `~/Desktop` icons drawn on the wallpaper: select, open,
  rearrange, context menu, set wallpaper. Positions persist in
  `~/.local/share/xenus/desktop.layout`.
- **Control Center** — quick settings for Wi-Fi, Bluetooth, airplane mode, DND,
  appearance, volume, brightness, battery, workspaces and lock screen.
  Unavailable hardware is shown as *not exposed*, never as a fake toggle.
- **Notification Center** — history from the App API ring, unread badge, DND,
  clear-all and scrolling.
- **Settings** — ten-category window; Personalization and Desktop persist
  through the Config Manager.

### Built-in applications

- **File manager** (`Alt+E`) — Finder-inspired toolbar, path field, live search,
  Name/Size/Kind columns, Favorites/Locations sidebar, rename, delete, new
  folder, hidden files and context menu.
- **Text editor** — UTF-8 byte storage, 4 MiB limit, cursor movement,
  `Ctrl+S` save, `Ctrl+Q` close and a status line.
- **System Center** (`Alt+X`) — Overview, Processes, Applications, Services,
  Device facts and the UCore activity log. All data comes from UCore.
- **Security Center** — protection mode, bounded scans, permission/policy
  toggles, account protection and a scrollable audit log.
- **Media** — images open with `feh`, video/audio with `mpv`; `wallpaper=` loads
  a background image.
- **Terminal** (`Alt+Enter`) — launches the configured or detected external
  terminal emulator.

### Platform and security

- **Universal Application Runner** — direct `fork`+`execv`, PATH/absolute/
  relative resolution, argv arguments, exit-status propagation and detached GUI
  launches.
- **UCore** — dependency-free Rust runtime for sysinfo, `/proc` snapshots, app
  and service registries, logs, events and hardware probing.
- **Config Manager** — schema-driven, typed, three-layer configuration with
  validation and atomic writes.
- **Fail-closed launch gate** — resolve, SHA-256 scan, trust, capability policy,
  verified sandbox tier, then exec.
- **Sandbox limits** — `RESTRICT` and `FULL` tiers, runtime verification and a
  default 3 GiB `RLIMIT_DATA` ceiling per sandboxed process.
- **Lifecycle** — single-instance `fcntl` lock; clean shutdown on
  `SIGINT`/`SIGTERM`/`SIGHUP`; clients reparented back to the root.
- **HAL** — separate C11 library for GPU, Bluetooth and audio with Linux and
  Android backends.

---

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Alt+F4` | Close the focused window gracefully |
| `Alt+Tab` / `Shift+Alt+Tab` | Switch windows |
| `Alt+Up` / `Alt+Down` | Maximize / minimize |
| `Alt+Left` / `Alt+Right` | Snap to half screen |
| `Alt` + drag | Move a window |
| `Alt` + right-drag | Resize a window |
| `Alt+D` | Show desktop |
| `Alt+Space` | Application menu |
| `Alt+F2` | Run Dialog (`!` = explicit shell) |
| `Alt+Enter` | Detected terminal |
| `Alt+E` | File manager |
| `Alt+I` | Settings |
| `Alt+C` | Control Center |
| `Alt+X` | System Center |
| `Alt+N` | Notification Center |
| `Alt+S` | Security Center |
| `Ctrl+Alt+Left/Right` | Switch workspace |
| `Ctrl+Alt+Shift+Left/Right` | Move window to workspace |

Inside built-in windows:

| Context | Shortcut | Action |
|---|---|---|
| File manager | `Ctrl+F` | Focus the live search filter |
| File manager | `Ctrl+N` | New folder |
| File manager | `Ctrl+H` | Toggle hidden files |
| File manager | `F2` | Rename the selected entry |
| Text editor | `Ctrl+S` | Save |
| Text editor | `Ctrl+Q` | Close (second press discards changes) |
| Settings | `Esc` | Close |

---

## Architecture

```text
xenus/
├── Makefile                   top-level build
├── README.md
├── config/
│   └── xenus-config.sample    annotated configuration template
├── docs/
│   ├── INSTALL.md             native installer and safe uninstall
│   ├── RUNNER.md              Universal Application Runner
│   ├── XENUS_APP_API.md       App API + plugin ABI
│   ├── UCORE.md               UCore runtime
│   ├── XFCE_REFERENCE.md      XFCE reference and licensing policy
│   └── BIOS.md                XENUS BIOS (X-FIRM)
├── include/xenus/             public C headers
│   ├── app.h  event.h  plugin.h  window.h  notification.h  common.h
│   ├── config.h  config_manager.h  net.h  ucore.h  bios.h  runner.h
│   ├── security.h  security_bait.h  security_mirage.h  security_resource.h
│   └── safe.h                 bounded-copy/parse C ABI (Rust implementation)
├── plugins/example/           example plugin
├── rust/
│   ├── ucore/                 UCore, App event bus, runner, safety helpers
│   │   └── src/
│   │       ├── api_event.rs   App API event ring (fixed 64 slots / 32 subscribers)
│   │       ├── safe.rs        bounded copy/parse/verifier helpers
│   │       ├── process.rs     /proc snapshots + per-PID lookup
│   │       ├── runner.rs      Universal Application Runner
│   │       ├── events.rs      UCore event ring
│   │       └── ffi.rs         C ABI boundary and repr(C) layout checks
│   └── installer/             native installation manager (no external crates)
│       └── src/main.rs        install / uninstall / status + manifest
├── src/                       the desktop — one process
│   ├── xenus.h                shared types, config, prototypes
│   ├── main.c                 X connection, setup, poll loop, signals, lock
│   ├── wm.c                   client list, frames, focus, close, drag
│   ├── input.c                grabs, Alt-drag, desktop clicks
│   ├── ui.c                   drawing primitives
│   ├── panel.c                top menu bar
│   ├── dock.c                 floating dock
│   ├── taskbar.c              unified window registry
│   ├── launcher.c             application menu + Alt+F2
│   ├── desktop.c              desktop shortcuts and icons
│   ├── fm.c                   built-in file manager
│   ├── text_editor.c          native text editor
│   ├── settings.c             Settings window
│   ├── settings_prefs.c       Settings ↔ Config Manager bridge
│   ├── config.c               legacy config parser
│   ├── config_manager.c       typed, layered, atomic configuration
│   ├── cache.c                bounded cache registry (C reference)
│   ├── auth_screen.c          password / lock screen
│   ├── apps.c                 program detection, launch helpers, media
│   ├── msgbox.c               modal message dialogs
│   ├── security_gui.c         Security Center
│   ├── system_center.c        System Center
│   ├── control_center.c       Control Center
│   ├── notification_center.c  notification history
│   ├── core/                  auth + variadic log shim
│   ├── bios/                  standalone BIOS engine and Xlib UI
│   ├── recovery/              xrecovery CLI
│   ├── api/                   App API (libxenusapp.a)
│   ├── plugin/                dlopen-based plugin loader
│   ├── security/              scanner, policy, audit, trust, sandbox
│   └── util.c                 logging, spawn, colours, text helpers
├── hal/                       standalone hardware abstraction library
│   ├── include/hal/           hal.h, gpu.h, bluetooth.h, audio.h
│   ├── src/                   generic modules + Linux/Android backends
│   └── tests/                 hal_smoke.c (182 checks), hal_info.c
├── tests/                     X11 and headless suites
│   ├── run_tests.sh           Xvfb end-to-end suite
│   ├── api_test.c             App API (304 checks)
│   ├── ucore_test.c           UCore (86 checks)
│   ├── runner_test.c          runner (21 checks)
│   ├── bios_test.c            BIOS engine (48 checks)
│   ├── security_test.c        security boundaries (197 checks)
│   ├── cache_test.c           cache registry (20 checks)
│   ├── cache_equiv_test.c     cache engine C↔Rust equivalence (44 steps)
│   ├── net_test.c             Net API (55 checks)
│   ├── config_manager_test.c  layered config (366 checks)
│   ├── install_test.sh        installer (19 checks)
│   ├── auth_test.c            authentication (101 checks)
│   ├── memory_safety_test.c   bounded memory helpers (160 checks)
│   └── plugins/               badver/failinit test plugins
└── screenshot*.png            captured sessions
```

### Process model

```mermaid
flowchart LR
    X[X server] <-->|Xlib events| L{{poll loop}}
    L --> WM[Window manager]
    L --> SH[Shell: panel · dock · menus]
    L --> APPS[Built-in apps]
    APPS --> SET[Settings]
    APPS --> FM[File manager]
    APPS --> ED[Text editor]
    APPS --> CC[Control / System / Security / Notifications]
    L --> UC[UCore runtime]
    UC --> PROCFS[(procfs · sysfs)]
    UC --> REG[/usr/share/applications/]
    L --> RUN[Universal Runner]
    RUN --> EXEC[(fork + execv · PATH)]
    RUN --> UC
    L --> CFG[Config Manager]
    CFG --> FILE[(~/.config/xenus/config)]
    L --> API[App API · plugins]
```

One process, one thread, one `poll()` on the X socket. The clock is the only
scheduled wakeup — there is no worker pool and no background timer.

### Build artifacts

All artifacts are removed by `make clean`.

| Path | Produced by |
|---|---|
| `build/src/*.o`, `*.d` | `make` |
| `build/libxenusapp.a` | `make` |
| `build/plugins/*.so` | `make plugins` |
| `xenus`, `xenus-bios`, `xfirm`, `xrecovery` | `make` |
| X and headless test binaries | `make` |
| `tests/net_test` | `make test-net` |
| `build-debug/`, `xenus-debug` | `make debug` |
| `hal/libhal.a`, HAL tools | `make hal` |

`src/` and `hal/` are independent: the desktop does not link the HAL. There is
no `configure` script, generated source tree or submodule.

---

## Security

Security lives inside the desktop process. There is no security daemon and no
privileged helper. The launch path is **fail-closed**: if a check cannot be
completed, the application is not started and the decision is recorded.

```mermaid
flowchart LR
    REQ[Launch request] --> RES[Resolve executable]
    RES --> SCAN[SHA-256 scan]
    SCAN --> TRUST[Trust store]
    TRUST --> POL[Capability policy]
    POL --> SBX[Sandbox tier]
    SBX --> EXEC[execve]
    EXEC --> AUD[(Audit ring)]
```

| Control | Behaviour |
|---|---|
| **Spawn gate** | Resolve → scan → trust → policy. A denial stops the launch; there is no silent fallback |
| **Scanning** | SHA-256 hashing, path validation and a bounded filesystem scanner (plugins, Desktop, Home) |
| **Trust and policy** | Trust store plus per-application capability policy decide whether execution is allowed |
| **Sandbox tiers** | `RESTRICT` and `FULL`, selected per launch and verified at runtime |
| **Resource ceiling** | 3 GiB `RLIMIT_DATA` per sandboxed process, configurable downward with `sandbox_memory_mb`; no CPU quota is imposed |
| **Plugin gate** | ABI/API version and trust checks run before `dlopen()`; a broken plugin is marked failed without taking down the session |
| **Audit** | Fixed 64-entry audit ring for security decisions and recovery actions |
| **Decoys** | Bait and Mirage are advisory detection only — never a security boundary |

The sandbox is a launch-policy and resource-limit layer, not a container or VM.
Applications still run as the same user, and core X11 provides no per-client
isolation while they run.

### Rust migration

The migration is incremental and keeps every public C header and ABI intact.
C remains responsible for X11, the window manager and the UI; risky fixed-buffer
logic moves to Rust behind the same C symbols, so there is never a duplicate
implementation running.

| Component | Rust responsibility | C responsibility |
|---|---|---|
| **Event bus** | 64-slot queue, 32 subscribers, wildcard dispatch | Header/ABI only |
| **Plugin loader** | Bounded metadata copy so plugin strings cannot overrun fields | `dlopen`/`dlsym`, ABI gate, trust, lifecycle |
| **Process management** | `/proc` parsing, snapshots, per-PID lookup | Public `ucore.h` wrappers |
| **Configuration parser** | Strict bounded integer parsing | File I/O, schema, atomic writes, layering |
| **Authentication** | yescrypt validation, constant-time comparison, recovery-key checks | `O_NOFOLLOW`, permissions, rate limiting, `libcrypt` |

`unsafe` is confined to the C ABI boundary, `repr(C)` layout assertions and
documented libc calls. Every FFI pointer is null-checked, strings carry explicit
lengths, the crates use `panic = "abort"`, and no third-party crates are used.

Remaining risks: plugins are native in-process code; `libcrypt` remains C; X11,
the WM and the UI are deliberately outside the migration; global state relies on
the one-process/one-thread invariant.

---

## App API and Plugins

XENUS exposes a native C API in `include/xenus/*.h`, implemented in `src/api/`
and `src/plugin/` and linked as `build/libxenusapp.a`: app lifecycle, services,
an event queue, notifications, read-only config access, minimal top-level
windows, a network helper and plugins.

A plugin is one `.so` exporting:

```c
const xenus_plugin_info_t *xenus_plugin_info(void);
int  xenus_plugin_init(const xenus_api_t *api);
void xenus_plugin_shutdown(void);
```

Plugins are discovered from `~/.local/share/xenus/plugins` and
`$XENUS_PLUGIN_PATH`, validated against ABI/API versions before `init()`, and
communicate only through the versioned `xenus_api_t` table. A broken plugin is
logged and marked failed without ending the session. See
[`docs/XENUS_APP_API.md`](docs/XENUS_APP_API.md).

---

## HAL

`hal/` is a standalone C11 static library (`libhal.a`) with no dependencies
beyond libc and kernel UAPI headers. It has its own Makefile, and the top-level
`make test` drives it.

| Module | Header | Capabilities |
|---|---|---|
| GPU | `hal/gpu.h` | render, modeset, software |
| Bluetooth | `hal/bluetooth.h` | adapter, power, discovery |
| Audio | `hal/audio.h` | playback, capture, mixer, PulseAudio |

The generic API provides `hal_init()`, `hal_shutdown()`, `hal_is_android()`,
`hal_module_available()`, `hal_available_mask()` and `hal_module_get_info()`.
Linux backends read `/sys/class/drm`, `/dev/rfkill`, HCI, `/proc/asound` and
`/dev/snd`; the Android backend is selected when Android system files exist.

Unavailable hardware reports `available = no`, `caps = 0x0` and explicit
`unsupported` / `unavailable` statuses instead of failing the process. The HAL
is **not linked into `xenus` yet**; it is a build-time library and is not
installed.

---

## Build

### Requirements

- `gcc` or `clang`, GNU `make`
- Rust and Cargo (`rustc`, `cargo`)
- libX11 headers
- `libcrypt` headers

Ubuntu / Debian:

```sh
sudo apt update
sudo apt install -y build-essential rustc cargo libx11-dev libcrypt-dev git
```

Fedora:

```sh
sudo dnf install -y gcc make rust cargo libX11-devel libxcrypt-devel git
```

### Compile

```sh
make
```

This builds the desktop, App API, plugins and BIOS sources into `build/src/*.o`
with `-MMD -MP` header tracking, then links `xenus`, the test helpers and the
standalone `xenus-bios` / `xfirm` / `xrecovery` tools. Rust components are built
offline by Cargo without external crates.

```text
-std=c11 -D_POSIX_C_SOURCE=200809L -Wall -Wextra -Wpedantic -O2
```

No `-march` or `-mcpu` flags are used: build natively for the target. Override
optimization with `make OPT=-O0` or add flags with `make EXTRA_CFLAGS=…`.

```sh
make hal        # HAL library and tools only
make bios       # BIOS and xfirm only
make plugins    # example and test plugins only
make clean      # remove build artifacts, never sources or user data
```

The link line is `-lX11 -ldl -lcrypt`. The binary is about 520 KB (~450 KB
stripped). The Xvfb suite measured ~3.7 MB resident at idle and asserts < 40 MB;
real usage depends on open applications.

### Debug build

```sh
make debug
./xenus-debug
```

`xenus-debug` uses `build-debug/` with `-O0 -g` and leaves the release build
untouched, so switching does not require `make clean`.

---

## Installation

The native installer is a Rust program in `rust/installer/`. It has no external
crates and no daemon, and it is invoked by the Makefile.

```sh
make
sudo make install
xenus
```

`make install` installs atomically, sets file modes explicitly and writes a
checksummed `.install-manifest`. Re-running it repairs a stale or wrongly moded
`/usr/bin/xenus` and is otherwise idempotent.

```sh
make INSTALL_DEV=0 install          # runtime only (no headers or static libs)
make PREFIX=/usr/local install      # alternate prefix
make DESTDIR=/tmp/stage install     # staged packaging install
sudo make uninstall                 # remove unchanged manager-owned files
make UNINSTALL_FORCE=1 uninstall    # deliberately remove modified owned files
make test-install                   # staged installation tests
```

| Installed path (`PREFIX=/usr`) | Mode | Contents |
|---|---:|---|
| `/usr/bin/xenus` | 0755 | desktop binary |
| `/usr/bin/xenus-bios`, `xfirm`, `xrecovery` | 0755 | setup and recovery tools |
| `/usr/bin/xenus-installer` | 0755 | reinstall/uninstall manager |
| `/usr/share/xenus/config.sample` | 0644 | annotated configuration template |
| `/usr/share/xenus/docs/` | 0644 | README, license and native docs |
| `/usr/share/xenus/.install-manifest` | 0644 | owned paths, modes, sizes and checksums |
| `/usr/include/xenus/*.h` | 0644 | public headers (`INSTALL_DEV=1`) |
| `/usr/lib/libxenusapp.a`, `libxenusucore.a` | 0644 | static libraries (`INSTALL_DEV=1`) |

Uninstall verifies each recorded size and FNV-1a checksum. Modified files are
kept and the manifest is preserved; `--force` is the explicit override. Unknown
files and user data under `~/.config`, `~/.local/share` and `~/.cache` are never
touched. A missing manifest refuses uninstall instead of guessing. Ubuntu and
Fedora ARM64 PRoot notes are in [`docs/INSTALL.md`](docs/INSTALL.md).

---

## Run

```sh
make run                       # ./xenus
make run ARGS='-c my.conf'     # pass arguments through
```

Or run the binary directly:

```sh
./xenus                # uses ~/.config/xenus/config
./xenus -c my.conf     # explicit config
./xenus -v             # version
./xenus -h             # help and key bindings
```

An X server and a valid `$DISPLAY` are required (Termux:X11, Xorg, Xvfb…).
Without one XENUS exits with `cannot open display ''`.

### Universal Application Runner

`xenus run` works without starting the desktop, and without X for CLI programs:

```sh
xenus run firefox                       # GUI, foreground
xenus run mpv --fullscreen video.mkv    # arguments go to the app
xenus run ./build/my-tool --verbose     # relative path
xenus run -d firefox                    # detached; prints PID
xenus run --shell 'echo $HOME | wc -c'  # explicit shell only
```

The runner resolves PATH/absolute/relative executables and calls
`fork`+`execv`; it never inserts a shell unless `--shell` is requested. In the
Alt+F2 dialog, prefix the line with `!`. See
[`docs/RUNNER.md`](docs/RUNNER.md).

### XENUS BIOS

```sh
xfirm
```

`xfirm` starts Termux:X11 when `$DISPLAY` is unreachable, then execs
`xenus-bios`. The setup UI is standalone: it needs neither `xenus` nor UCore and
is the recommended recovery path when the desktop will not start. See
[`docs/BIOS.md`](docs/BIOS.md).

### Account recovery

```sh
xrecovery status       # auth and recovery configuration
xrecovery enroll       # enroll a recovery verifier
xrecovery bypass       # one-shot, audited recovery path
```

Stop XENUS with `kill -TERM <pid>` or Ctrl-C. A second instance on the same
account is refused by the single-instance lock.

---

## Testing

```sh
make test
```

`make test` runs the headless suites first, then the full Xvfb suite.

| Suite | Checks | Coverage |
|---|---:|---|
| HAL | 182 | hardware probe and graceful unavailable states |
| Cache | 20 | registration, trimming, bounds |
| UCore | 86 | lifecycle, sysinfo, process/app/service snapshots, events |
| Runner | 21 | PATH resolution, direct argv exec, explicit shell, detach, registry |
| BIOS | 48 | defaults, staged apply, validation, atomic store, backups |
| Config Manager | 366 | schema, layering, validation, atomic writes |
| Installation | 19 | staged /usr layout, modes, manifest, reinstall, user-data safety, uninstall |
| Auth | 101 | set/verify, throttling, tampering, symlinks, fail-closed init |
| Memory safety | 160 | event ring limits, bounded parse/copy, oversized keys/values |
| App API | 304 | lifecycle, events, notifications, windows, plugins |
| Security | 197 | spawn gate, trust, policy, sandbox, audit, decoys |
| XENUS on Xvfb | 179 | the desktop itself, end to end |
| Net API | 55 | address parsing, bounds, availability (`make test-net`) |

That is **1,738 checks**. `make test` runs everything except the Net API suite,
which is intentionally separate.

On the ARM64/PRoot reference image, the HAL `kgsl` probe (3 checks) and six Xvfb
dock/geometry assertions fail identically on unmodified `HEAD`. All suites
covering the Rust migration pass.

The Xvfb suite is timeout-guarded (default **300 s**, override with
`make test TEST_TIMEOUT=600`). It starts its own Xvfb on display `:97` with a
private `$HOME`, traps `INT`/`TERM`, and cleans up Xvfb, XENUS and test clients —
nothing is left running. It counts only XENUS instances on its own display, so a
desktop session elsewhere does not affect the result.

Individual suites:

```sh
bash tests/run_tests.sh   # X suite alone
make -C hal test          # HAL alone
make test-net             # Net API alone
make test-bios            # BIOS engine alone
make test-bios-gui        # BIOS under Xvfb alone
make test-install         # installation manager alone
```

Test dependencies: `xvfb`, `x11-utils`, `xdotool` and coreutils `timeout`.

---

## Configuration

`~/.config/xenus/config` is a plain `key=value` file. See
[`config/xenus-config.sample`](config/xenus-config.sample) for every key.

```ini
# shell
panel_height=28
border_width=1
title_height=28
focus_follows_mouse=1

# desktop
theme=0                   # 0 = dark graphite, 1 = light paper
accent=0                  # 0 = Harbor blue, 1 = silver, 2 = graphite
animations=1
background=#0b0c10
wallpaper_top=#222b46
wallpaper_bottom=#08090e
desktop_apps=0            # 1 = installed apps as desktop icons

# menu bar
show_clock=1
clock_format=%a %d %b  %H:%M
clock_date_format=        # empty = single-line clock
show_tray=1

# sandbox
sandbox_memory_mb=3072    # per-process ceiling (MiB)

# programs (empty = auto-detect from PATH)
terminal=xterm
browser=
wallpaper=
font=

# pinned application-menu entries: menu=Label|command
menu=Terminal|xterm
menu=Editor|${EDITOR:-vi}
menu=Files|@files
```

A missing file means built-in defaults. Unknown keys are reported and ignored.
The Settings app writes only the keys it owns through the Config Manager's merge
saver, so comments and unrelated keys survive. Credential-like keys are
rejected; the lock-screen hash lives in `~/.config/xenus/.auth`, not here.

---

## Design Notes

- A single `poll()` on the X socket, with a timeout computed to the next clock
  tick. The Xvfb run measured 1 tick over 3 s at idle; the suite asserts ≤ 3.
- Client windows are reparented into a frame carrying the title bar and border;
  on shutdown they are reparented back to the root.
- Move/resize use a short nested `XNextEvent` loop while a pointer grab is
  active; motion events are compressed and other events are dispatched normally.
- Key/button grabs are re-registered for every NumLock/CapsLock combination.
- Built-in applications are override-redirect windows drawn by the same
  self-rendered UI layer. A single taskbar registry makes them and external
  clients look identical to the panel.
- Configuration writes are atomic: temp file (`0600`) → `fsync` → `rename`.

---

## Platform Support

| Platform | Status |
|---|---|
| **ARM64 (aarch64) Linux** | Primary target. Developed and tested on Ubuntu 24.04 under PRoot on Android, with Termux:X11 |
| **x86_64 Linux** | Expected to build and run — no architecture-specific flags or assembly — but not tested on x86_64 hardware in this tree |
| **Android / Termux** | Runs under Termux:X11; the HAL Android backend is selected automatically when Android system files are present |
| **Wayland** | Not supported — core X11 only |

A binary built for one architecture cannot run on another. An ARM64 `xenus` will
not run on x86_64, and vice versa: copy the source tree and run `make` on the
target. There is nothing to cross-configure, only a native compile.

---

## Roadmap

XFCE is the functional reference for the next workflow phases. Component
mapping, licensing rules and acceptance gates are in
[`docs/XFCE_REFERENCE.md`](docs/XFCE_REFERENCE.md). The native XENUS window
manager is not replaced by XFWM4.

Planned next, in rough order:

1. **Session management** — XDG autostart, logout dialog, bounded save/restore,
   no new daemon.
2. **Configuration channels** — XFCE-like namespaces with typed validation and
   atomic writes.
3. **Panel modules** — separable launchers, window buttons, workspace switcher
   and a real `_NET_SYSTEM_TRAY` / XEmbed host.
4. **Settings pages** — Display, Input, Sound, Applications, System, Security,
   Android Integration and About wired to live subsystems.
5. **Notifications** — optional freedesktop notification service on top of the
   existing App API ring.
6. **HAL integration** — link `libhal.a` and drive status glyphs from real data.
7. **Terminal and clipboard** — optional built-in terminal and X11 selection
   support.
8. **Packaging** — `.desktop` session entry and man page.

---

## Limitations

- **No compositor** — no transparency, shadows or vsync; tearing is possible on
  some drivers.
- **No built-in terminal** — XENUS launches the configured or detected external
  terminal.
- **Decorative status glyphs** — no `_NET_SYSTEM_TRAY` yet; glyphs do not reflect
  live hardware state.
- **No clipboard, power management or network configuration.**
- **Eight Settings categories are placeholders** — only Personalization and
  Desktop are functional.
- **HAL is not used by the desktop yet.**
- **The security layer is not a container** — applications run as the same user
  and X11 clients are not isolated from one another.
- **One instance per user account**, enforced by a lock under
  `$XDG_CACHE_HOME/xenus` (not per display).
- **Core X11 only** — no Wayland, accessibility APIs or internationalized input
  methods beyond what the X server provides.
- **Tested on a single ARM64 device/distribution**; other setups should work but
  are unverified.

---

## Contributing

- Keep the desktop C11 and dependency-light: `libX11`, `libdl`, `libcrypt` and
  libc. The HAL links only libc.
- Keep the build warning-free with `-Wall -Wextra -Wpedantic` and no
  architecture-specific flags.
- Add a check to `tests/run_tests.sh` or the matching headless suite for every
  behavior change. Run `make clean && make && make test` before handing over.
- Match the existing style: 4-space indent, no tabs, ~80-column lines,
  `snake_case`, and a short `XENUS - …` header comment in each source file.
- Do not document a feature that is absent from the source, and do not remove a
  passing check.

XFCE-derived code is not copied into this MIT project. See
[`docs/XFCE_REFERENCE.md`](docs/XFCE_REFERENCE.md) before integrating any XFCE
component.

---

## License

XENUS is released under the **MIT License**. See [`LICENSE`](LICENSE) for the
full text.

Copyright © 2026 Lintar-144hz.

---

## Screenshots

Images are captured from a real session with `tests/shoot.sh` and live in the
project root: `screenshot-desktop.png`, `screenshot-menu.png`,
`screenshot-firefox.png`, `screenshot.png` and `screenshot-missing.png`.

They show an **earlier revision** of the shell and are retained as historical
captures; they do not yet show the Harbor traffic-light chrome or floating dock.
