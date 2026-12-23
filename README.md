<div align="center">

# XENUS

### A lightweight, native X11 desktop environment

*Written from scratch in C11 + Xlib, with Rust runtime services.*

<br>

![Version](https://img.shields.io/badge/version-0.2-1f6feb?style=flat-square)
![Desktop](https://img.shields.io/badge/desktop-C11%20%2B%20Xlib-555555?style=flat-square&logo=c&logoColor=white)
![Runtime](https://img.shields.io/badge/runtime-Rust%20UCore-orange?style=flat-square&logo=rust&logoColor=white)
![Display](https://img.shields.io/badge/display-core%20X11-555555?style=flat-square&logo=xorg&logoColor=white)
![Platform](https://img.shields.io/badge/platform-Linux%20ARM64-555555?style=flat-square&logo=linux&logoColor=white)
![Status](https://img.shields.io/badge/status-active%20development-yellow?style=flat-square)
![License](https://img.shields.io/badge/license-GPLv3-blue?style=flat-square)

<br>

<img src="docs/screenshots/desktop.png" alt="XENUS 0.2 desktop with the Harbor menubar and floating dock" width="880">

<sub>XENUS 0.2 Harbor desktop, captured from a live session.</sub>

</div>

---

## Table of Contents

- [Project Overview](#project-overview)
- [Features](#features)
- [Screenshots](#screenshots)
- [Architecture](#architecture)
- [Requirements](#requirements)
- [Installation](#installation)
- [Usage](#usage)
- [Development](#development)
- [Troubleshooting](#troubleshooting)
- [Documentation](#documentation)
- [License](#license)

---

## Project Overview

**XENUS** is an independent native Linux desktop environment and runtime, built directly on core X11. It is not a distribution, a theme pack, or a wrapper around XFCE, GNOME, or KDE. The desktop is implemented in C11 + Xlib and compiled into a single process with one thread and one `poll()` event loop. Rust provides the in-process UCore runtime, safety/parser helpers, and the native installation manager over a stable C ABI.

The primary target is a mid-range ARM64 Android device running Ubuntu or Fedora under **PRoot** and displaying through **Termux:X11**. XENUS is designed to work without systemd, cgroups, udev, root access, or a compositor. The code uses no architecture-specific flags and can also be built natively on ordinary Linux desktops.

| | |
|---|---|
| **Version** | 0.2 |
| **Desktop language** | C11 + Xlib |
| **Runtime services** | Rust UCore static library (`libxenus_ucore.a`) |
| **Installer** | Native Rust manager (`xenus-installer`) |
| **Display stack** | Core X11 through `libX11` |
| **Process model** | One process · one thread · one `poll()` loop |
| **Build system** | GNU Make + Cargo |
| **Rust dependencies** | No external crates; builds offline |
| **Primary target** | Linux ARM64 — Ubuntu/Fedora PRoot + Termux:X11 |
| **Status** | Active development |
| **License** | GNU GPL v3.0 |

### Quick Start

```sh
make
make run
```

Or install system-wide:

```sh
make
sudo make install
xenus
```

---

## Features

### Window management and shell

- **Harbor window manager** — native reparenting WM with graphite frames, traffic-light controls, focus-follows-mouse or click-to-focus, move/resize, edge resizing, half-screen snap, maximize, minimize, fullscreen through `_NET_WM_STATE_FULLSCREEN`, and graceful `WM_DELETE_WINDOW` close handling.
- **Harbor desktop surfaces** — slim top menu bar, centred floating dock with running indicators, notification badge and per-window tiles, and configurable panel modules (launcher, window buttons, workspace switcher, clock, tray).
- **Workspaces and overview** — four workspaces with keyboard switching and window movement; `Alt+O` opens an honest window overview built from the real managed windows.
- **Application menu** — pinned entries plus discovered `/usr/share/applications/*.desktop` entries, with live search, keyboard navigation, and direct launching through the Universal Application Runner.
- **Run dialog** — `Alt+F2` accepts commands for the runner or detects URLs for the configured browser. Prefix `!` for an explicit shell.
- **Desktop icons and wallpaper** — shortcuts from `~/Desktop`, context menu, drag/rearrange, persisted layout, gradient wallpapers, and image wallpapers in fill/fit/center/stretch modes when `feh` is available.
- **Shell motion** — fixed-table tween scheduler using one monotonic clock, with shell window open/close motion and dock/menu transitions. The optional Graphics Engine is limited to adaptive resolution and bilinear scaling for the generated gradient wallpaper canvas, plus deadline-based pacing of XENUS shell-motion updates; it does not synthesize frames or pace the X server, video, or external applications.

### Built-in applications and surfaces

- **File manager** (`Alt+E`) — Finder-inspired native file manager with sidebar, path field, live search, list columns, hidden files, rename, new folder, delete, copy/move operations, and context actions. Copy/move/delete operations use bounded `fm_ops` helpers with path validation.
- **Text editor** — UTF-8 editor with a 4 MiB limit, cursor movement, status line, `Ctrl+S` save, and guarded close.
- **Image Viewer, Video Player, Music Player** — native Xlib components backed by the Rust `xenus-media` engine and the installed FFmpeg CLI (no external viewer/player is spawned). Image Viewer displays PNG/JPG/WebP/GIF (first frame) with BGRA `XPutImage`; Video Player renders MP4/MKV/WebM frames over the existing single poll loop with pause/seek/replay; Music Player plays MP3/FLAC/WAV/OGG through the PulseAudio bridge. The standalone C API is in `include/xenus/media.h`; see [docs/MEDIA.md](docs/MEDIA.md).
- **Settings** (`Alt+I`) — eleven categories: Personalization, Display, Desktop, Input, Sound, Applications, System, Power & Network, Security, Android Integration, and About. Android Integration shows the live Termux:API bridge, non-blocking battery/audio/vibrate probes, and persistent consent policy for sensitive Android services; unsupported helpers or permissions are reported as unavailable.
- **Control Center** (`Alt+C`) — quick controls for appearance, sound, brightness, network/power capabilities, workspaces, session actions, and shortcuts to Settings/System Center. Unavailable hardware is shown as *not exposed* and is never simulated.
- **System Center** (`Alt+X`) — UCore-backed overview, processes, applications, services, device information, and activity log.
- **Security Center** (`Alt+S`) — protection status, detected Linux/Android/PRoot mechanisms, application trust registry, per-app permissions, access-control policy, screen-lock account protection, and audit log.
- **Notification Center** (`Alt+N`) — history from the App API notification ring, unread state, Do Not Disturb, clear-all, and expiry handling.
- **Clipboard history** (`Alt+V`) — real X11 `CLIPBOARD` selection owner with TARGETS/UTF8_STRING/TEXT/STRING support and a bounded history surface.
- **System tray** — owns `_NET_SYSTEM_TRAY_S<screen>`, answers `SYSTEM_TRAY_REQUEST_DOCK`, reparents icons into an XEmbed host, and handles icon unmap/destroy inside the existing event loop.
- **Optional notification service** — implements the freedesktop `org.freedesktop.Notifications` D-Bus service when built with `dbus-1` and a session bus is available. Without D-Bus it builds a capability-reporting stub and keeps the internal notification ring.

### Session, platform, and security

- **Session manager** — XDG autostart scanning, optional saved workspace and application restoration, graceful logout/restart/shutdown dialog, and clean client reparenting on exit.
- **Universal Application Runner** — `xenus run` resolves PATH, absolute, or relative executables and executes with direct `fork` + `execv`. Arguments are preserved without implicit shell expansion unless `--shell` or `!` is explicitly requested.
- **UCore** — dependency-free Rust runtime for `/proc` and `/sys` snapshots, process calculations, events, notifications, cache registry, DNS codec, application registry, and hardware probing. It is linked into the desktop and exposed over a versioned C ABI.
- **Typed configuration** — legacy `key=value` configuration remains supported. The Config Manager adds schema validation, layered defaults/system/user resolution, merge-preserving saves, and namespaced channels (`xenus.session`, `xenus.panel`, `xenus.keyboard`, `xenus.display`, `xenus.security`, `xenus.notifications`, `xenus.wallpaper`).
- **Fail-closed launch security** — exec and plugin gates, persistent app trust registry, default-deny capability policy, verified sandbox tiers, `RLIMIT_DATA` ceiling, plugin ABI/trust checks, and audit ring. Mechanism probes detect seccomp, `no_new_privs`, rlimits, mount namespaces, AppArmor, filesystem permissions, UID/GID, Android and PRoot; unsupported controls are never reported active.
- **Android API (Termux:API bridge)** — one centralized asynchronous service layer (`include/xenus/android_api.h`) for battery, audio volume/player, microphone, notification, vibration, Wi-Fi/network, location, camera, sensors, clipboard, toast, torch, TTS, brightness and telephony info. Helpers are direct-exec’d from PRoot with `PREFIX`/`PATH`; timeouts, JSON/error responses, helper availability and Android permissions are checked, and sensitive services require default-ask user consent persisted in `~/.config/xenus/android-api/permissions.conf`. See [docs/ANDROID_API.md](docs/ANDROID_API.md).
- **PulseAudio bridge (Android PRoot)** — `include/xenus/audio_bridge.h` replaces the broken proot-distro `PULSE_SERVER=127.0.0.1` with a cookie-authenticated loopback endpoint (`tcp:127.0.0.1:4713`), installs a managed PulseAudio drop-in and login profile override, starts the Termux PulseAudio daemon with OpenSL ES output when needed, and exports `PULSE_SERVER`/`PULSE_COOKIE` to XENUS, Firefox, and all launched applications. No shell, no anonymous/IP-ACL bypass, and no impact on Termux:X11. See [docs/AUDIO_BRIDGE.md](docs/AUDIO_BRIDGE.md).
- **HAL (standalone)** — C11 hardware abstraction library for GPU, Bluetooth, and audio with Linux/Android backends. It builds and tests independently but is **not linked into the desktop yet**.
- **XENUS BIOS / X-FIRM** — standalone `xenus-bios` setup UI and `xfirm` launcher for display startup and recovery, independent of the desktop and UCore.
- **Native installer** — atomic installs, modes, checksummed manifest, reinstall/repair, and safe uninstall that preserves user data and locally modified files.

---

## Screenshots

All screenshots below were captured from a live XENUS 0.2 session running under Xvfb at 1280×800. They are genuine captures, not mockups.

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/desktop.png" alt="XENUS desktop with top menubar and floating dock" width="100%"><br>
      <sub><b>Harbor desktop and dock</b></sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/screenshots/app-menu.png" alt="XENUS searchable application menu" width="100%"><br>
      <sub><b>Searchable application menu</b></sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/settings.png" alt="XENUS Settings personalization page" width="100%"><br>
      <sub><b>Settings — Personalization</b></sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/screenshots/graphics-engine.png" alt="XENUS Settings Display page with Graphics Engine controls" width="100%"><br>
      <sub><b>Settings — Display and Graphics Engine</b></sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/file-manager.png" alt="XENUS built-in file manager" width="100%"><br>
      <sub><b>Built-in file manager</b></sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/screenshots/control-center.png" alt="XENUS Control Center" width="100%"><br>
      <sub><b>Control Center</b></sub>
    </td>
  </tr>
</table>

---

## Architecture

```text
xenus/
├── Makefile                   top-level build, test, install, and clean targets
├── config/
│   └── xenus-config.sample    annotated configuration template
├── docs/
│   ├── ANDROID_API.md         Termux:API bridge, services and permissions
│   ├── AUDIO_BRIDGE.md        PulseAudio bridge for Android/Termux PRoot
│   ├── BIOS.md                XENUS BIOS / X-FIRM and recovery
│   ├── MEDIA.md               Native Image Viewer, Video Player, Music Player
│   ├── CACHE.md               Rust bounded cache engine and C reference
│   ├── INSTALL.md             native installation and safe uninstall
│   ├── RUNNER.md              Universal Application Runner
│   ├── UCORE.md               UCore runtime, snapshots, events, hardware
│   ├── XENUS_APP_API.md       App API, event bus, windows, plugins
│   ├── SECURITY.md            Security Center architecture and limitations
│   ├── XFCE_REFERENCE.md      XFCE reference mapping and licensing policy
│   ├── xenus.1                manual page
│   └── screenshots/           genuine documentation screenshots
├── include/xenus/             public C headers and stable C ABI
│   ├── app.h  event.h  window.h  notification.h  plugin.h  common.h
│   ├── config.h  config_manager.h  config_channels.h
│   ├── clipboard.h  fm_ops.h  session.h  tray.h  wallpaper.h
│   ├── notification_service.h  panel_modules.h  status.h
│   ├── net.h  runner.h  ucore.h  safe.h  bios.h
│   ├── android_api.h  audio_bridge.h  media.h  security.h  security_resource.h
│   └── ...
├── plugins/example/           example App API plugin
├── packaging/
│   ├── xenus.desktop          X session desktop entry
│   └── xenus-session          POSIX session launcher
├── rust/
│   ├── media/                 native multimedia engine (Image/Video/Music)
│   ├── ucore/                 Rust UCore static library, no external crates
│   │   └── src/               api_event, apps, cache, config_manager, dns,
│   │                          events, ffi, hardware, lifecycle, log, modules,
│   │                          plugins, process, runner, safe, state, system,
│   │                          types, util, wallpaper
│   ├── installer/             native Rust install/uninstall/verify manager
│   └── desktop/               standalone services crate (not linked by the
│                              current top-level Makefile)
├── src/                       the desktop — one process
│   ├── main.c                 X connection, startup, single poll loop, signals
│   ├── wm.c                   reparenting WM, frames, focus, drag, overview hook
│   ├── input.c                key grabs, shortcuts, pointer and keyboard input
│   ├── ui.c                   Xlib drawing primitives and shared theme helpers
│   ├── panel.c  dock.c        Harbor top bar and floating dock
│   ├── panel_modules.c        panel module visibility and ordering
│   ├── launcher.c             application menu, Run dialog, logout entry
│   ├── desktop.c  wallpaper.c desktop shortcuts and wallpaper manager
│   ├── fm.c  fm_ops.c         file manager and safe filesystem operations
│   ├── text_editor.c          native text editor
│   ├── media_viewer.c         Image Viewer, Video Player, Music Player
│   ├── settings.c             Settings window and pages
│   ├── settings_prefs.c       Settings ↔ Config Manager bridge
│   ├── config.c               key=value config parser
│   ├── config_manager.c       typed layered configuration with atomic writes
│   ├── config_channels.c      namespaced configuration channels
│   ├── session.c              XDG autostart, save/restore, session dialog
│   ├── tray.c                 _NET_SYSTEM_TRAY / XEmbed host
│   ├── notification_center.c  in-shell notification history
│   ├── notification_service.c optional freedesktop D-Bus notification service
│   ├── clipboard.c            X11 CLIPBOARD owner and history surface
│   ├── status.c               live network/power/hardware status snapshot
│   ├── control_center.c       quick controls surface
│   ├── system_center.c        UCore-backed system monitor
│   ├── security_gui.c         Security Center
│   ├── auth_screen.c          password / lock screen
│   ├── overview.c  motion.c   window overview and fixed-table motion engine
│   ├── winfx.c                shell-surface open/close motion
│   ├── graphics/graphics_engine.c  gradient-canvas ABI and shell-motion timing
│   │                              (pixel kernel in rust/ucore/src/wallpaper.rs)
│   ├── apps.c  msgbox.c       application discovery/launch and modal notices
│   ├── audio_bridge.c         PulseAudio bridge for Android/Termux PRoot
│   ├── cache.c                C reference cache implementation (test oracle)
│   ├── api/                   App API static library sources
│   ├── plugin/                plugin loader and manager
│   ├── core/                  authentication and UCore log shim
│   ├── security/              gates, persistent store, capabilities, sandbox, audit
│   ├── bios/                  standalone BIOS engine, probe, UI and xfirm
│   ├── recovery/              xrecovery CLI
│   └── util.c                 logging, spawning, colour and text helpers
├── hal/                       standalone C11 hardware abstraction library
│   ├── include/hal/           GPU, Bluetooth, audio headers
│   ├── src/                   generic modules + Linux/Android backends
│   └── tests/                 HAL smoke and information tools
└── tests/                     headless, X11, BIOS, and security suites
```

### Process and event model

The desktop runs one X11 connection in one process and one thread. The main loop polls the X socket, optional D-Bus notification descriptor and active Android API helper pipes, then flushes X requests and computes a timeout from the next motion frame, clock tick, auth timeout, notification expiry, or Android request deadline. There is no worker pool, no resident daemon, no security watcher, and no background timer thread.

```mermaid
flowchart LR
    X[X server] <-->|Xlib events| L{{single poll loop}}
    L --> WM[Window manager]
    L --> SH[Harbor shell: panel · dock · menus]
    L --> APPS[Built-in apps and surfaces]
    L --> SVC[Session · tray · clipboard · notifications · status]
    L --> MOT[Motion and graphics engine]
    L --> UC[UCore Rust static library]
    UC --> PROC[(procfs · sysfs)]
    L --> CFG[Config Manager / channels]
    CFG --> FILE[(~/.config/xenus/config)]
    L --> RUN[Universal Runner]
    RUN --> EXEC[(fork + execv)]
    L --> API[App API · plugins]
```

### Rust and C boundary

- C owns the X11 connection, window manager, UI rendering, built-in applications, and the event loop.
- `rust/ucore` builds `libxenus_ucore.a`, exporting UCore, event bus, runner, cache, DNS codec, application registry, config validation, wallpaper geometry, and safety/auth helpers over a stable C ABI in `include/xenus/`.
- `rust/installer` builds the standalone `xenus-installer`; it has no external crates.
- `rust/desktop` is an experimental standalone services crate; it is **not linked** by the current top-level Makefile.
- FFI boundaries use null checks, explicit lengths, `repr(C)` layout checks where applicable, `panic = "abort"`, and no third-party crates. Rust never owns a long-running thread.

### Configuration model

The user configuration lives at `~/.config/xenus/config` (or the path passed with `-c`). Missing files use built-in defaults. Unknown keys are reported and ignored. Settings-owned keys are written through the Config Manager merge saver so comments, menu entries, and unrelated keys survive; namespaced channels share the same file and publish configuration-change events through the App API queue. BIOS keeps its own separate store at `~/.config/xenus/bios.conf`.

### Security model

Security is fail-closed: if a check cannot complete, the launch is refused and the decision is logged. The launch path resolves the executable, checks the trust registry and capability policy, selects and verifies a sandbox tier, then executes. The sandbox is a launch-policy and resource-limit layer, not a container: sandboxed applications still run as the same user, in-process capability checks are policy-level, and core X11 provides no per-client isolation while they are running. The Security Center probes Linux/Android/PRoot mechanisms at runtime and never reports an unsupported control as active. The legacy on-access scanner and Bait/Mirage decoys were removed; see [docs/SECURITY.md](docs/SECURITY.md).

---

## Requirements

### Runtime

- Linux with an X11 server (`Termux:X11`, Xorg, Xvfb, etc.) and a valid `$DISPLAY`
- `libX11`
- `libcrypt` (`libxcrypt` on modern distributions)
- `libc`
- Optional: `libdbus-1.so.3` for the freedesktop notification service when built with D-Bus support
- Optional: `feh` for image wallpapers
- `ffmpeg` and `ffprobe` for the native Image Viewer, Video Player, and Music Player codec/demux backend (directly executed; no shell or external player application)
- Optional external applications used by menu entries and defaults: a terminal emulator (for example `xterm`) and a browser

### Build

- C compiler (`gcc` or `clang`) and GNU `make`
- Rust and Cargo (`rustc`, `cargo`) for UCore and the installer
- libX11 headers
- `libcrypt` headers
- `git` for repository checkouts
- Optional: `pkg-config` and `libdbus-1-dev` to enable the D-Bus notification service

Ubuntu / Debian:

```sh
sudo apt update
sudo apt install -y build-essential rustc cargo libx11-dev libcrypt-dev git
# optional D-Bus notification service
sudo apt install -y pkg-config libdbus-1-dev
```

Fedora:

```sh
sudo dnf install -y gcc make rust cargo libX11-devel libxcrypt-devel git
# optional D-Bus notification service
sudo dnf install -y pkgconf-pkg-config dbus-devel
```

For the Xvfb BIOS smoke test and headless GUI checks, install `xvfb`, `x11-utils`, `xdotool`, and coreutils `timeout`.

---

## Installation

XENUS uses a native Rust installation manager. It writes files atomically, sets modes explicitly, records owned files in a checksummed `.install-manifest`, and never installs a daemon or touches user configuration.

```sh
make
sudo make install
xenus
```

Useful options:

```sh
make INSTALL_DEV=0 install          # runtime only; no headers or static libraries
make PREFIX=/usr/local install      # alternate prefix
make DESTDIR=/tmp/stage install     # staged package install without touching /
sudo make uninstall                 # remove unchanged manager-owned files
make UNINSTALL_FORCE=1 uninstall    # deliberately remove modified owned files
```

| Installed path (`PREFIX=/usr`) | Mode | Contents |
|---|---:|---|
| `/usr/bin/xenus` | 0755 | desktop binary |
| `/usr/bin/xenus-bios`, `/usr/bin/xfirm`, `/usr/bin/xrecovery` | 0755 | BIOS, display launcher, recovery CLI |
| `/usr/bin/xenus-session` | 0755 | POSIX X session entry |
| `/usr/bin/xenus-installer` | 0755 | install/uninstall/verify manager |
| `/usr/share/xsessions/xenus.desktop` | 0644 | display-manager session entry |
| `/usr/share/man/man1/xenus.1` | 0644 | manual page |
| `/usr/share/xenus/config.sample` | 0644 | annotated configuration template |
| `/usr/share/xenus/docs/` | 0644 | README, license, and native documentation |
| `/usr/share/xenus/.install-manifest` | 0644 | owned paths, modes, sizes, and checksums |
| `/usr/include/xenus/*.h` | 0644 | public headers (`INSTALL_DEV=1`) |
| `/usr/lib/libxenusapp.a` | 0644 | App API static library (`INSTALL_DEV=1`) |
| `/usr/lib/libxenus_ucore.a` | 0644 | UCore static library (`INSTALL_DEV=1`) |

`make uninstall` removes a recorded file only when its size and checksum still match. Modified files are kept and the manifest is preserved; `UNINSTALL_FORCE=1` is the explicit override. Without a manifest, uninstall refuses to guess. See [`docs/INSTALL.md`](docs/INSTALL.md) for ARM64 PRoot notes and direct manager commands.

---

## Usage

### Start the desktop

```sh
./xenus                # use ~/.config/xenus/config or built-in defaults
./xenus -c my.conf     # explicit configuration file
./xenus -v             # version
./xenus -h             # help and key bindings
make run               # build and run
```

`xenus-session` is the installable session entry for display managers, `startx`, or session wrappers. It honors `DISPLAY` and optional `XENUS_CONFIG`. An X server is required; without one, XENUS exits with `cannot open display`.

The desktop enforces one instance per user account using a lock under `$XDG_CACHE_HOME/xenus` (or `~/.cache/xenus`). Stop it with `kill -TERM <pid>` or `Ctrl+C`; managed clients are reparented back to the root window.

### Universal Application Runner

`xenus run` works without starting the desktop and without X for CLI programs:

```sh
xenus run firefox                       # foreground GUI or CLI program
xenus run mpv --fullscreen video.mkv    # arguments passed directly
xenus run ./build/my-tool --verbose     # relative path resolution
xenus run -d firefox                    # detached; prints child PID
xenus run --shell 'echo $HOME | wc -c'  # explicit shell only
```

The runner never inserts a shell unless `--shell` is requested (or `!` is used in the GUI Run Dialog). See [`docs/RUNNER.md`](docs/RUNNER.md).

### XENUS BIOS and recovery

```sh
xfirm                  # ensure the display (Termux:X11) and exec xenus-bios
xenus-bios             # standalone BIOS / X-FIRM setup UI
xrecovery status       # authentication and recovery status
xrecovery enroll       # enroll a recovery verifier
xrecovery bypass       # audited one-shot recovery path
```

BIOS stores its settings in `~/.config/xenus/bios.conf`, supports safe boot mode, diagnostic logging, startup delay, staged apply, backups, and restore/factory reset. It is a userspace setup environment and does not load kernel modules or modify Android firmware. See [`docs/BIOS.md`](docs/BIOS.md).

### Keyboard shortcuts

| Shortcut | Action |
|---|---|
| `Alt+F4` | Close the focused window or active built-in surface |
| `Alt+Tab` / `Shift+Alt+Tab` | Cycle windows |
| `Alt+Up` / `Alt+Down` | Maximize / minimize |
| `Alt+Left` / `Alt+Right` | Snap to left / right half |
| `Alt` + drag | Move a window |
| `Alt` + right-drag | Resize a window |
| `Alt+D` | Show desktop toggle |
| `Alt+Space` | Application menu |
| `Alt+F2` | Run dialog (`!` = explicit shell) |
| `Alt+O` | Window overview |
| `Alt+Enter` | Launch the configured/detected terminal |
| `Alt+E` | File manager |
| `Alt+S` | Security Center |
| `Alt+C` | Control Center |
| `Alt+N` | Notification Center |
| `Alt+V` | Clipboard history |
| `Alt+X` | System Center |
| `Alt+I` | Settings |
| `Ctrl+Alt+Left/Right` | Switch workspace |
| `Ctrl+Alt+Shift+Left/Right` | Move window to workspace |

Inside built-in surfaces:

| Context | Shortcut | Action |
|---|---|---|
| File manager | `Ctrl+F` | Focus live search |
| File manager | `Ctrl+N` | New folder |
| File manager | `Ctrl+H` | Toggle hidden files |
| File manager | `F2` | Rename selected entry |
| Text editor | `Ctrl+S` | Save |
| Text editor | `Ctrl+Q` | Close, with discard confirmation |
| Settings | `Esc` | Close |

### Configuration

`~/.config/xenus/config` is a plain `key=value` file. See [`config/xenus-config.sample`](config/xenus-config.sample) for documented keys.

```ini
# shell and desktop
theme=0                  # 0 = dark graphite, 1 = light paper
accent=0                 # 0 = Harbor blue, 1 = silver, 2 = graphite
animations=1
focus_follows_mouse=1
background=#0b0c10
wallpaper_top=#222b46
wallpaper_bottom=#08090e
desktop_apps=0

# menu bar
show_clock=1
clock_format=%a %d %b  %H:%M
show_tray=1

# sandbox resource limit
sandbox_memory_mb=3072

# external programs (empty = auto-detect where supported)
terminal=xterm
browser=
wallpaper=
font=

# pinned application-menu entries
menu=Terminal|xterm
menu=Editor|${EDITOR:-vi}
menu=Files|@files
```

Settings also persist graphics-engine, display, and other preference keys through the Config Manager. BIOS-managed keys remain in `bios.conf` and sync only the five managed appearance/boot keys to the shell config.

---

## Development

### Build targets

```sh
make                    # desktop, test binaries, plugins, BIOS, recovery, installer
make debug              # xenus-debug with -O0 -g in build-debug/
make hal                # standalone HAL static library and tools
make bios               # xenus-bios and xfirm
make plugins            # example and test plugin .so files
make clean              # remove build artifacts; never removes sources or user data
```

The C build uses:

```text
-std=c11 -D_POSIX_C_SOURCE=200809L -Wall -Wextra -Wpedantic -O2
```

No `-march`, `-mcpu`, or other architecture-specific flags are used. Override optimization with `make OPT=-O0` or add flags with `make EXTRA_CFLAGS=...`. Rust crates are built with `--offline --locked` and have no external dependencies.

### Tests and checks

Headless suites are built by `make` and can be run directly:

```sh
./tests/cache_test
./tests/cache_equiv_test
./tests/ucore_test
./tests/net_dns_test
./tests/apps_registry_test
./tests/spawn_argv_test
./tests/runner_test
./tests/bios_test
./tests/config_manager_test
./tests/config_channels_test
./tests/wallpaper_test
./tests/fm_ops_test
./tests/clipboard_test
./tests/status_test
./tests/auth_test
./tests/memory_safety_test
./tests/graphics_engine_test
./tests/graphics_prefs_test
./tests/android_api_test
./tests/audio_bridge_test
./tests/media_api_test
./tests/api_test build/plugins/libxenus-example.so \
    build/plugins/test-badver.so build/plugins/test-failinit.so
./tests/security_test build/plugins/libxenus-example.so
dbus-run-session -- ./tests/notification_service_test   # D-Bus session if available
```

Additional checks:

```sh
make test-bios         # BIOS engine
make test-bios-gui     # BIOS end-to-end smoke test under Xvfb
make -C hal test       # standalone HAL
make test-net          # live DNS/HTTP/TCP checks (requires network)
make bench-cache       # C reference vs Rust cache microbenchmark
```

> **Note:** The Makefile still defines aggregate `make test` and `make test-install` targets, but the scripts `tests/run_tests.sh` and `tests/install_test.sh` referenced by those targets are not present in this checkout. Use the individual commands above until those scripts are restored. The BIOS GUI smoke test and all listed test binaries are present.

### Screenshot capture

Documentation screenshots live in `docs/screenshots/`. To capture a fresh screenshot from a running Xvfb session, launch XENUS against an isolated `HOME` and capture the root window with ImageMagick `import` (or `xwd` + a converter). Never use mockups for documentation images.

### Contributing guidelines

- Keep the desktop C11 and dependency-light: `libX11`, `libdl`, `libcrypt`, libc, and optional `libdbus-1`.
- Keep the build warning-free under `-Wall -Wextra -Wpedantic` and avoid architecture-specific flags.
- Add or update a test for changed behavior; do not delete or weaken existing tests.
- Preserve public headers in `include/xenus/` and the App API/plugin ABI unless a change is explicitly justified and documented.
- Do not copy incompatible third-party implementation code into this GPLv3 project. XFCE is a behavioral reference only; see [`docs/XFCE_REFERENCE.md`](docs/XFCE_REFERENCE.md).
- Keep final documentation free of unsupported feature claims.

---

## Troubleshooting

### XENUS exits with `cannot open display`

Ensure an X server is running and `$DISPLAY` is set:

```sh
echo "$DISPLAY"
xdpyinfo >/dev/null && echo "X display OK"
```

On Android/Termux, start Termux:X11 or run `xfirm`, which can launch `termux-x11` and bring its activity forward when needed.

### Another XENUS instance is already running

The single-instance lock is stored at `$XDG_CACHE_HOME/xenus/xenus.lock`, or `~/.cache/xenus/xenus.lock` when `XDG_CACHE_HOME` is unset. Find the existing process, or use a separate `XDG_CACHE_HOME` for an isolated test session.

### Notification service reports unavailable

The freedesktop notification service requires XENUS to be built with `libdbus-1` development headers and a reachable session bus (`DBUS_SESSION_BUS_ADDRESS`). Without them, XENUS keeps the internal App API notification ring and Notification Center working, while the D-Bus service reports its status instead of pretending to run. Test with:

```sh
dbus-run-session -- ./tests/notification_service_test
```

### Image wallpaper does not apply

Image wallpapers are rendered by `feh` operating on the root window. If `feh` is not installed, XENUS reports image wallpapers as unavailable; gradient wallpapers and the rest of the desktop continue to work. Install `feh` or set the wallpaper from Settings when available.

### Plugins fail with `TRUST_REQUIRED`

Plugins are native in-process `.so` files and pass through the security gate before `dlopen()`. Check the XENUS stderr log and plugin trust state. Plugin discovery uses `~/.local/share/xenus/plugins`, `$XENUS_PLUGIN_PATH`, and the installed plugin directories; ABI-incompatible or failing plugins are marked failed without terminating the session.

### Settings page or control shows unavailable hardware

XENUS reports capabilities from `/proc`, `/sys`, the Android bridge, or tools such as `pactl` when present. Unavailable hardware is shown as *not exposed* or disabled rather than simulated. In a PRoot container without sysfs access, many controls will legitimately be unavailable.

### Graphics Engine settings have limited scope

The Graphics Engine only affects the generated gradient wallpaper canvas and XENUS shell-motion timing. **Adaptive Wallpaper Resolution** is one combined switch for a reduced internal gradient canvas presented with bilinear spatial upscaling; it falls back to the direct renderer when no resolution reduction applies and never scales application, media, or compositor contents. Temporal upscaling is not supported by this non-compositing Xlib session and is shown disabled. **Motion Tweening at 120 Hz** only changes the shell-motion update interval from 16 ms to 8 ms; it does not create interpolated video or compositor frames. **Motion Frame Pacing** only schedules XENUS shell-motion presentation deadlines; it does not pace external applications, video, or the X server.

### Desktop session does not start from a display manager

Verify that the session entry and launcher were installed:

```sh
command -v xenus-session
cat /usr/share/xsessions/xenus.desktop
```

The launcher requires `DISPLAY` to be set and `xenus` to be on `PATH`.

### Configuration or startup recovery

If a configuration change prevents the desktop from starting, edit or remove `~/.config/xenus/config`, or start through `xfirm` / XENUS BIOS and choose safe startup mode. BIOS also supports backups, restore, store verification, and factory reset for the keys it manages.

### Getting help

If you can't figure it out, just ask an AI for help.

---

## Documentation

| Document | Contents |
|---|---|
| [`docs/INSTALL.md`](docs/INSTALL.md) | Native installer, installed layout, reinstall, safe uninstall, ARM64 PRoot notes |
| [`docs/RUNNER.md`](docs/RUNNER.md) | Universal Application Runner, direct execution, CLI and Alt+F2 behavior |
| [`docs/XENUS_APP_API.md`](docs/XENUS_APP_API.md) | App API, events, notifications, windows, plugin ABI and manager |
| [`docs/AUDIO_BRIDGE.md`](docs/AUDIO_BRIDGE.md) | PulseAudio bridge for Android/Termux PRoot sessions |
| [`docs/MEDIA.md`](docs/MEDIA.md) | Native Image Viewer, Video Player, Music Player and media C API |
| [`docs/UCORE.md`](docs/UCORE.md) | UCore lifecycle, snapshots, hardware honesty, events and consumers |
| [`docs/CACHE.md`](docs/CACHE.md) | Bounded cache engine, Rust implementation, C reference oracle and benchmark |
| [`docs/BIOS.md`](docs/BIOS.md) | XENUS BIOS / X-FIRM pages, configuration store, recovery and boundaries |
| [`docs/XFCE_REFERENCE.md`](docs/XFCE_REFERENCE.md) | XFCE reference mapping, licensing policy and phased plan |
| [`config/xenus-config.sample`](config/xenus-config.sample) | Annotated configuration template |

---

## License

XENUS is released under the **GNU General Public License v3.0** (GPL-3.0). See [`LICENSE`](LICENSE) for the complete license text.

Copyright © 2026 Lintar-144hz.
