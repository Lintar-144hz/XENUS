# XENUS PulseAudio bridge (Android / Termux PRoot)

## Problem

On Android, XENUS and its applications run inside Ubuntu/Fedora PRoot and
display through Termux:X11. Audio is not provided by the Linux kernel or by
X11: the Termux-side PulseAudio daemon owns the Android audio output. On
Android 14 the legacy OpenSL ES sink can report `RUNNING` while the device
receives only zeros; Termux's `module-aaudio-sink` (`AAudio_sink`) is the
working output there.

In the original setup, three independent failures produced
`Connection refused` and silence:

1. **Wrong client address.** `proot-distro` generates
   `/etc/profile.d/termux-profile.sh`, which exports `PULSE_SERVER=127.0.0.1`
   on every login. That is a blind TCP host:port short form; the Termux
   PulseAudio daemon listens on its own runtime Unix socket, not on TCP port
   4713.
2. **Daemon not started.** Nothing in the PRoot login or XENUS startup
   launched the Termux PulseAudio daemon. A stale runtime directory can remain
   behind, making the failure look like a socket problem.
3. **Authentication mismatch.** PRoot's `/root/.config/pulse/cookie` differs
   from Termux's `$HOME/.config/pulse/cookie`. Even after enabling TCP,
   PulseAudio rejects clients using the wrong cookie.

There is a fourth trap: `pulseaudio --start` refuses to start when
`PULSE_SERVER` is already exported in the environment. XENUS therefore
sanitises `PULSE_SERVER` and `PULSE_COOKIE` for the daemon child and passes
the Termux home explicitly.

## Solution

`src/audio_bridge.c` (public API in `include/xenus/audio_bridge.h`) runs during
XENUS startup, before any application or XDG autostart entry is spawned:

1. **Detect Termux.** It validates a regular, executable, non-symlink
   `pulseaudio` helper under `XENUS_TERMUX_PREFIX`, `PREFIX`,
   `TERMUX__PREFIX`, or the standard Termux prefixes. When no Termux runtime
   is detected (ordinary Linux desktop), the module does nothing and leaves
   the environment untouched.
2. **Select the working sink and install the secure loopback listener.** It
   writes the managed drop-in
   `${PREFIX}/etc/pulse/default.pa.d/10-xenus-proot-bridge.pa`. When the
   Termux package ships `module-aaudio-sink`, the drop-in loads it and sets
   `AAudio_sink` as default before loading the TCP listener; otherwise it
   keeps the existing OpenSL ES default:

   ```text
   load-module module-aaudio-sink
   set-default-sink AAudio_sink
   load-module module-native-protocol-tcp listen=127.0.0.1 port=4713
   ```

   Loading AAudio before the TCP listener makes the listener's readiness
   probe wait until the sink is initialized. The listener binds loopback only
   and **requires PulseAudio cookie authentication**. `auth-anonymous=1` and
   `auth-ip-acl=127.0.0.1` are deliberately not used: an IP ACL would bypass
   cookie authentication. Because Termux's stock `default.pa` loads
   `module-sles-sink` after `default.pa.d`, XENUS also generates a managed
   copy `${PREFIX}/etc/pulse/xenus-default.pa` from that file with the active
   OpenSL ES line and `module-suspend-on-idle` disabled, preserving all other
   lines and the drop-in include. Suspending the AAudio sink on idle can
   wedge the Termux daemon when the next stream wakes it, so XENUS keeps the
   sink active instead. The daemon is started with `pulseaudio --start -n -F
   <managed-copy>` so only the AAudio sink is opened; without
   `module-aaudio-sink` the stock `default.pa` path is kept. If an older
   daemon is already running and the drop-in or managed config changes,
   XENUS stops it with `pulseaudio --kill` and starts it again once, so the
   new sink configuration takes effect without a manual reboot of the Termux
   session.
3. **Override the broken login profile.** It writes the managed
   `/etc/profile.d/zz-xenus-pulseaudio.sh` (overridable in tests with
   `XENUS_AUDIO_BRIDGE_PROFILE_DIR`) so interactive PRoot shells also get
   the working endpoint and cookie path:

   ```sh
   export PULSE_SERVER='tcp:127.0.0.1:4713'
   export PULSE_COOKIE='<Termux home>/.config/pulse/cookie'
   ```

   Both files carry a `Managed by XENUS` marker. Existing foreign files
   without that marker, or symlinks, are never overwritten.
4. **Export the working client environment** for XENUS and every child
   application: `PULSE_SERVER=tcp:127.0.0.1:4713` and the Termux
   `PULSE_COOKIE`. Firefox and Xlib/desktop applications inherit these
   variables through the normal process environment.
5. **Start the Termux daemon only when needed.** If the loopback endpoint is
   not already accepting connections, XENUS executes
   `${PREFIX}/bin/pulseaudio --start --exit-idle-time=-1` directly with
   `HOME=<Termux home>`, `TMPDIR=<Termux prefix>/tmp`, and without any
   inherited `PULSE_SERVER`/`PULSE_COOKIE`. If the endpoint stays unreachable
   (a stale/hung daemon can hold the PID and port while refusing or stalling
   connections), XENUS stops it once with `pulseaudio --kill`, force-stops any
   remaining XENUS-managed PulseAudio process that ignores SIGTERM, and retries
   the start. It waits up to 8 seconds for the listener and AAudio initialization
   (`XENUS_AUDIO_BRIDGE_TIMEOUT_MS` can lower/raise this within 1–10000 ms)
   and reports failure honestly if the listener or cookie is missing.
6. **Keep the daemon alive across XENUS exit.** XENUS has no audio daemon or
   background thread; it only prepares and probes the existing Termux
   PulseAudio process. Shutdown releases only the module state so other
   Termux/PRoot sessions keep audio.

No shell is invoked, no X11/Termux:X11 code is touched, and no unrelated
configuration is modified.

## Dependencies and Android permissions

| Component | Requirement |
|---|---|
| Termux PulseAudio | `pulseaudio` package in Termux (`${PREFIX}/bin/pulseaudio`) with `module-native-protocol-tcp` and a working sink (`module-aaudio-sink` preferred; `module-sles-sink` fallback) |
| Termux storage/home | Actual Termux home `${PREFIX}/../home`; XENUS reads its `.config/pulse/cookie` |
| PRoot-distro | `/etc/profile.d` writable by the PRoot user (root inside PRoot) and `${PREFIX}/etc/pulse/default.pa.d` writable |
| Android | No extra runtime permission for local audio playback; Termux must have its normal storage/app permissions |
| Network | Loopback `127.0.0.1:4713` only; no LAN exposure and no `auth-ip-acl` |

## Verification

On the target device, with the Termux PulseAudio daemon started by XENUS:

```sh
# Connection identity and sink (must use the cookie)
export PULSE_SERVER=tcp:127.0.0.1:4713
export PULSE_COOKIE="$HOME/.config/pulse/cookie"
pactl info
pactl list short sinks

# Real playback through the Android AAudio sink (default on Android 14)
paplay /path/to/test.wav

# Cookie security: without the Termux cookie access must be denied
env -u PULSE_COOKIE HOME=/root PULSE_SERVER=tcp:127.0.0.1:4713 pactl info
```

Host unit tests (no device required) run with:

```sh
make tests/audio_bridge_test && ./tests/audio_bridge_test
```

The test covers non-Termux no-op behavior, rejection of symlinked or
writable helpers, loopback-only/cookie-only drop-in content, managed profile
override, cookie export, foreign-file preservation, honest failure on a
missing cookie, AAudio sink selection and ordering before the TCP listener,
managed daemon config generation with OpenSL ES and idle suspend disabled,
and one-time daemon reload when an older config is updated.
