# XENUS Android API (Termux:API bridge)

XENUS exposes Android device features to desktop applications through one
central C library: `include/xenus/android_api.h`, implemented in
`src/android_api.c`. There is no daemon and no worker thread; every service
call is a direct `fork`/`execve` of a Termux:API helper integrated into the
single XENUS `poll()` loop.

## Audit of the previous integration

Before this layer existed, Termux references were scattered:

- `src/bios/bios_backend.c` only probed whether `termux-*` commands existed
  and reported availability flags used by the BIOS UI.
- `src/bios/bios_ui.c` rendered those flags as text; it did not call the API.
- `rust/ucore/src/hardware.rs` invoked `termux-battery-status`,
  `termux-volume`, `termux-wifi-connectioninfo` and `termux-wifi-enable`
  synchronously for hardware snapshots/controls.
- `src/api/net.c` mentioned the Termux `resolv.conf` path only.
- There was no central service registry, permission policy, Android
  permission tracking, timeout/response validation, or asynchronous API for
  desktop applications.

The existing BIOS/UCore hardware probes were left untouched so their current
behaviour is preserved. All new desktop-facing Android functionality goes
through the central Android API; the BIOS/UCore probes are not duplicated.

## PRoot → Termux:API communication

In the target setup XENUS runs in an Ubuntu/Fedora PRoot root on Android,
while Termux:API helpers live in the Termux prefix
(`/data/data/com.termux/files/usr/bin`). The bridge:

1. Resolves a helper directory once per detection pass:
   - `XENUS_TERMUX_API_BIN` if set (authoritative override; no fallback);
   - otherwise `$TERMUX_PREFIX/bin`, `$PREFIX/bin`,
     `/data/data/com.termux/files/usr/bin`, `$HOME/bin`, `$PATH` entries,
     then `/usr/local/bin`, `/usr/bin`, `/bin`.
2. Validates that each `termux-*` helper is a real regular file (not a
   symlink), executable, and owned by root or the current user, and is not
   group/other writable.
3. Executes the helper with `execve` directly — never through `sh -c`.
   Arguments are passed as an argv vector, so shell metacharacters in text
   (notifications, clipboard, TTS) are literal data.
4. Prepares the child environment: `PREFIX` from the resolved `.../bin`
   directory, a `PATH` beginning with that directory plus `/system/bin`,
   `ANDROID_ROOT=/system` when present, and
   `TERMUX_API_XENUS_BRIDGE=direct-exec`.
5. Runs the helper in its own process group. A short-lived supervisor child
   waits for the helper and reports its exit status over a pipe; the XENUS
   process only polls non-blocking pipes.

The PRoot root must make the Termux prefix reachable at its real mount point
(or `PREFIX`/`XENUS_TERMUX_API_BIN` must point at a reachable path). If it
does not, detection reports `helper_found = 0` with an explicit error and
every request completes as `XENUS_ANDROID_RESULT_UNAVAILABLE`; XENUS never
falls back to a fake service.

The Termux:API Android app is detected only from filesystem evidence
(`/data/data/com.termux.api`, `/data/user/0/com.termux.api`,
`/data/user_de/0/com.termux.api`) or from a real successful API response.
Under PRoot those paths are often not visible, so the UI reports
"not visible from PRoot" rather than claiming the app is missing.

## Services

All calls are asynchronous: `xenus_android_request()` validates arguments,
queues a request and returns an id; the callback runs from
`xenus_android_tick()` in the main loop. Successful responses require helper
exit status 0, no error object in JSON output, and valid JSON where the
helper returns JSON. Timeout (default 4 s, overridable for diagnostics),
non-zero exit, empty output where JSON is expected, JSON `{"error":...}`,
and Android permission errors are reported as failures, never success.

| Service id | Helper | Actions / parameters | Android permission | XENUS default |
|---|---|---|---|---|
| `battery` | `termux-battery-status` | none; parses `percentage`, `status`, `plugged` | none | Allow |
| `audio_volume` | `termux-volume` | `GET` (default) or `SET` with `value` level and `subtype` stream (`music`, ...) | none | Allow |
| `audio_player` | `termux-media-player` | `PLAY` + absolute `path`, `PAUSE`, `STOP`, `INFO` | storage access if file is outside shared storage | Allow |
| `microphone` | `termux-microphone-record` | `START` + absolute `path` (+ `value` seconds), `STOP`, `INFO` | `RECORD_AUDIO` | **Ask** |
| `notification` | `termux-notification` | `text` title, `body`, optional `value` id | `POST_NOTIFICATIONS` (Android 13+) | Allow |
| `vibrate` | `termux-vibrate` | `value` ms (0 = helper default, 1–10000) | `VIBRATE` | Allow |
| `wifi_info` | `termux-wifi-connectioninfo` | none; JSON | `ACCESS_FINE_LOCATION` / nearby Wi-Fi | **Ask** |
| `wifi_scan` | `termux-wifi-scaninfo` | none; JSON | `ACCESS_FINE_LOCATION` / nearby Wi-Fi | **Ask** |
| `location` | `termux-location` | none; JSON | `ACCESS_FINE_LOCATION` / `ACCESS_COARSE_LOCATION` | **Ask** |
| `camera_info` | `termux-camera-info` | none; JSON | `CAMERA` | **Ask** |
| `camera_photo` | `termux-camera-photo` | `value` camera id, absolute `path` | `CAMERA` | **Ask** |
| `sensors` | `termux-sensor` | `LIST` or `READ` + `text` sensor name + `value` count | none normally | **Ask** |
| `clipboard_read` | `termux-clipboard-get` | none | none (Android background clipboard limits apply) | **Ask** |
| `clipboard_write` | `termux-clipboard-set` | `text` | none | Allow |
| `toast` | `termux-toast` | `text` | none | Allow |
| `torch` | `termux-torch` | `ON` or `OFF` | `CAMERA` on some devices | Allow |
| `tts` | `termux-tts-speak` | `text` | none | Allow |
| `brightness` | `termux-brightness` | `value` 0–255 | `WRITE_SETTINGS` if required by ROM | Allow |
| `telephony_info` | `termux-telephony-deviceinfo` | none; JSON | `READ_PHONE_STATE` | **Ask** |

Android runtime permissions are owned by the Termux:API app. XENUS cannot
grant or revoke them; it records what real API responses reveal
(`unknown` / `granted` / `denied`) and reports permission errors explicitly.
A service whose helper is missing, or whose Android permission is denied,
stays visible as unavailable/denied.

### Not exposed in this version

High-risk telephony actions (SMS send/read, calls, contacts) and interactive
Android UI helpers (`termux-dialog`, `termux-share`, `termux-storage-get`,
file pickers) are deliberately not wrapped yet. Clipboard read on Android 10+
may be blocked by the OS unless the app is foreground; that is reported as a
failure rather than worked around.

## User consent and persistent policy

Sensitive services default to `ASK`. Non-sensitive services default to
`ALLOW`. Policy is persisted atomically in:

- directory: `$XENUS_ANDROID_DIR`, or `$XDG_CONFIG_HOME/xenus/android-api`,
  or `$HOME/.config/xenus/android-api` (mode `0700`, no symlinks, owned by
  the current user);
- file: `permissions.conf` (mode `0600`, `O_NOFOLLOW`, regular file).

A sensitive request under `ASK` first invokes the callback with
`XENUS_ANDROID_RESULT_CONSENT_REQUIRED`. The caller resolves it with
`xenus_android_confirm(id, allow, remember)`. Denial cancels the request
without forking; `remember` persists `ALLOW` or `DENY`. Pending consent
expires after 120 seconds. Policy changes and denials are recorded in the
Security Center audit ring.

The Settings → Android Integration page shows the detected bridge, helper
count, app visibility and exposes live Battery / Audio info / Vibrate probes
plus user policy buttons (`Ask`, `Allow`, `Deny`) for every sensitive
service. Probe results and errors are shown verbatim from the API result.

## API sketch

```c
#include <xenus/android_api.h>

static void on_result(int id, int svc,
                      const xenus_android_result_t *r, void *user)
{
    if (r->status == XENUS_ANDROID_RESULT_CONSENT_REQUIRED)
        xenus_android_confirm(id, 1, 0); /* allow once after user UI */
    else if (r->status == XENUS_ANDROID_RESULT_SUCCESS)
        /* use r->output / parsed fields */;
}

xenus_android_init(NULL);              /* also done by main.c */
int id = xenus_android_request(XENUS_ANDROID_SVC_BATTERY, NULL,
                               on_result, NULL);
```

The main loop adds `xenus_android_pollfds()`, clamps the poll timeout with
`xenus_android_timeout_ms()` and calls `xenus_android_tick()` after each
wake, so the X11 event loop is never blocked by an Android helper.

## Verification

`tests/android_api_test.c` creates fake `termux-*` helpers and runs every
service separately, checks argument separation against shell injection,
validates JSON error/bad JSON/missing helper handling, checks timeout and
process-group cleanup, verifies concurrent requests and callback ordering,
and tests persistent policy file permissions and symlink rejection under
`XENUS_TEST_LOG`. It also verifies the PRoot-style bridge by checking the
child environment (`PREFIX`, `PATH`, direct-exec marker).

```sh
make -j4 tests/android_api_test
./tests/android_api_test
```

On a real Android/PRoot device the helpers and `termux-api` app must be
installed and Android permissions granted through Termux; a generic Linux
host reports helpers unavailable unless fixtures or a Termux prefix are
mounted.
