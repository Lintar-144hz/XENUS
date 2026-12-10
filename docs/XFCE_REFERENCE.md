# XFCE Reference and Integration Policy

XENUS uses XFCE as a **functional and architectural reference**, not as a
source to copy. The goal is to reach comparable desktop workflows while keeping
the native XENUS window manager, its MIT license, its single-process C11 design
and its low memory footprint.

## Compatibility boundary

| Layer | XENUS approach |
|---|---|
| Display / IPC | X11 core, EWMH/ICCCM, XDG desktop specifications |
| Session | Native XENUS session state; XDG autostart directories |
| Configuration | Existing typed, layered Config Manager |
| Panel / menu | Native Harbor shell; `.desktop` registry |
| Notifications | App API ring now; optional `org.freedesktop.Notifications` service later |
| File manager | Native File Manager |
| Window manager | **Native XENUS WM only** — never replaced by XFWM4 |

Interoperability is achieved through public specifications and process
boundaries, so a third-party XFCE component can be studied or run alongside
XENUS without linking GPL code into the MIT shell.

## Licensing rules

XFCE components are predominantly **GPL-2.0-or-later**; libraries such as
libxfce4panel, libxfce4util, libxfce4ui and garcon carry **LGPL-2.0-or-later**
(always verify the SPDX header of the exact release and file). XENUS is MIT.

Therefore:

1. **Allowed without approval:** reading documentation, specifications and
   behavior; testing an installed XFCE component as an external process;
   implementing an independent XENUS feature that follows a public protocol.
2. **Allowed only with explicit project-owner approval:** dynamically loading
   an LGPL library without modification under its license terms, with notices
   and relinking rights preserved.
3. **Not allowed:** copying GPL source into XENUS, linking GPL libraries into
   the `xenus` binary, or shipping GPL-derived assets under the MIT license.
4. Every integration must record component, version, license, linkage model and
   attribution in this document before it is merged.

## Phased implementation plan

The runner is the first completed phase because every later feature needs a
reliable, shell-free launch path.

### Phase 1 — Universal Application Runner (done)

- `xenus run` for GUI and CLI applications, PATH/absolute/relative paths and
  arguments.
- Alt+F2 Run Dialog uses the same direct-exec engine; `!` or `--shell` is the
  explicit shell path.
- Rust process manager registry and UCore process events.

### Phase 2 — Session management

Reference: `xfce4-session`.

- startup order and readiness markers;
- XDG autostart with `Hidden`, `OnlyShowIn`, `NotShowIn` and `TryExec`;
- graceful logout dialog (logout / restart / shutdown / cancel);
- optional session save/restore of managed clients and workspaces;
- no new daemon: state is owned by the existing event loop and Config Manager.

### Phase 3 — Configuration system

Reference: `xfconf`.

- keep fixed-size, schema-driven storage;
- add namespaced channels (`xenus.session`, `xenus.panel`, `xenus.keyboard`);
- atomic writes, validation, defaults and per-key reset already exist;
- expose a bounded change notification path to shell surfaces.

### Phase 4 — Panel and taskbar

Reference: `xfce4-panel`.

- native panel regions and plugin slots without GTK;
- real `_NET_SYSTEM_TRAY` / XEmbed host;
- window buttons, workspace switcher, launcher and clock as separable modules;
- preserve the Harbor look; XFCE is the behavior reference, not the theme.

### Phase 5 — Application menu

Reference: `garcon` / `libxfce4menu`.

- merged user/system `.desktop` directories and overrides;
- categories, `OnlyShowIn`, `TryExec`, actions and quoted `Exec` parsing;
- direct runner launching, no `sh -c`.

### Phase 6 — Settings

Reference: `xfce4-settings`.

- Display, Input, Sound, Applications, System and About pages;
- hardware capabilities remain honest (`not exposed` when sysfs/procfs is
  unavailable);
- reuse the Config Manager rather than adding a second settings daemon.

### Phase 7 — Notifications

Reference: `xfce4-notifyd`.

- keep the App API notification ring;
- add an optional freedesktop notification service with actions, expiry and DND;
- never fabricate a daemon: it starts only when the session requests it.

### Phase 8 — Wallpaper and desktop

Reference: `xfdesktop`.

- image and gradient wallpaper, per-workspace wallpapers later;
- desktop icons and menus already exist and stay native;
- no compositor dependency.

### Phase 9 — File management

Reference: `thunar`.

- native navigation, copy/move/rename/delete with confirmation;
- volume/device views backed by HAL only when the host exposes them;
- no GPL file-manager code copied into the tree.

## Non-goals

- Replacing the XENUS WM with XFWM4.
- Adding GTK, GLib, D-Bus or a compositor as mandatory runtime dependencies.
- A daemon-per-feature architecture.
- Copying GPL implementation code into the MIT binary.

## Verification gate for every phase

- `make` with no new warnings;
- headless unit tests for new logic;
- Xvfb regression suite green except documented baseline hardware failures;
- RAM/CPU impact measured on the idle event loop;
- README and this document updated;
- no commit or push without owner authorization.
