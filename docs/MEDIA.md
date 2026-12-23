# Native Multimedia Components

XENUS ships three native Xlib components backed by one modular Rust
multimedia engine (`rust/media`) and its stable C API
(`include/xenus/media.h`):

| Component | Formats | Decode/output path |
|---|---|---|
| Image Viewer | PNG, JPG/JPEG, WebP, GIF (first frame), BMP, TIFF | FFmpeg image demuxer -> scaled BGRA8888 -> `XPutImage` |
| Video Player | MP4, MKV, WebM, AVI, MOV, MPEG, FLV, WMV, 3GP, TS | FFmpeg raw BGRA frames over a non-blocking pipe + PulseAudio audio output |
| Music Player | MP3, FLAC, WAV, OGG, M4A, AAC, OPUS, WMA | FFmpeg -> PulseAudio (`pulse` muxer) |

No external viewer or player application (`feh`, `mpv`, `vlc`, ...) is
launched for media playback. The installed `ffmpeg`/`ffprobe` CLI is used as
the codec/demux backend and is executed directly (no shell) by the Rust
engine. Animated GIF/WebP currently display the first frame; animation
playback is not claimed.

## Architecture

```
metadata/probe  ffprobe -show_entries format=duration:stream=... -of compact
image decode    ffmpeg ... -vf scale=W:H -pix_fmt bgra -f rawvideo pipe:1
video playback  ffmpeg -re ... -map 0:v:0 ... -f rawvideo pipe:1
                         [-map 0:a:0? -vn -f pulse default]
audio playback  ffmpeg -re ... -vn -f pulse default
```

- **One process, one poll loop, no thread.** `src/media_viewer.c` presents
  the three windows and calls `xenus_media_tick()` from the existing desktop
  poll loop. During video playback the raw-frame pipe fd is added to the same
  `poll()` set; timeouts are suggested via `xenus_media_timeout_ms()`.
- **Bounded work.** Only the most recent decoded frame is retained, and frame
  reads are drained with a per-tick cap. Probe/decode requests are
  synchronous and local; closing a window kills and reaps its FFmpeg child.
- **Atomic presentation.** `src/media_viewer.c` renders window chrome and the
  latest BGRA frame into a per-window offscreen Pixmap backbuffer, then
  presents the complete surface with one `XCopyArea`. The pixmap is resized
  from `ConfigureNotify` and recreated after expose/resize without exposing
  half-drawn frames; closing or minimizing frees it. Frame pixels are copied
  out of the Rust engine before the next tick, so the Rust frame buffer
  lifetime never overlaps X11 drawing.
- **Honest capabilities.** Hardware decode is requested with `-hwaccel auto`
  only when a `/dev/dri/renderD128` or `/dev/dri/card0` character device is
  present; otherwise `xenus_media_hwaccel_status()` reports software decode.
  Codec/container support and real dimensions come from `ffprobe`; corrupt or
  unsupported files produce an error rather than a fake frame.
- **Audio path.** Audio output uses FFmpeg's `pulse` muxer and therefore
  honours the `PULSE_SERVER`/`PULSE_COOKIE` environment exported by the XENUS
  PulseAudio bridge (`docs/AUDIO_BRIDGE.md`). On Android/Termux the bridge
  routes PulseAudio to Termux's OpenSL ES sink. Audio-only playback reports an
  error if no PulseAudio endpoint is reachable. Video playback never loses its
  picture to an unavailable or hung audio endpoint: if the PulseAudio output
  exits with an error, or its handshake stalls past a 4 second startup grace
  without presenting a frame, the engine restarts the same position
  video-only, keeps delivering frames, clears the fatal error, and reports
  `xenus_media_play_audio_muted() == 1` so the player shows "Audio unavailable
  - muted". A non-fatal stderr message while FFmpeg is still running does not
  mute working audio. Seek keeps the muted state; a new play start retries
  audio.
- **Pause/seek.** Pause uses `SIGSTOP`/`SIGCONT` on the FFmpeg child; seek
  restarts the child at the requested offset with the same output layout and
  preserves the paused/playing state. Progress is derived from wall-clock time
  while playing and clamped to the probed duration.

## User controls

Open supported files by double-clicking them in Files or the Desktop. The
Desktop context menu also has **Image Viewer**, **Video Player**, and **Music
Player** entries for launching an empty window; the taskbar shows one entry
per component. The header traffic lights close, minimize to the taskbar, and
maximize (restoring geometry). Video and Music controls expose a real
play/pause button and clickable seek bar.

| Key | Action |
|---|---|
| `Space` / `P` | Play, pause, or replay after finish |
| `Left` / `Right` | Seek backward/forward 5 seconds |
| `Home` | Seek to the start |
| `R` | Replay/restart |
| `F` / `F11` / `Ctrl+F` | Toggle maximize |
| `Q` / `Esc` / `Ctrl+Q` / `Ctrl+W` | Close the window |

Minimizing closes nothing: a minimized Music Player keeps playing and its
taskbar entry restores the window. Closing the window stops its playback.

## C API

`include/xenus/media.h` is a standalone, versioned C ABI suitable for other
applications:

- capability/status: `xenus_media_backend()`,
  `xenus_media_hwaccel_status()`, `xenus_media_last_error()`;
- classification/probe: `xenus_media_kind_for_path()`,
  `xenus_media_probe()`;
- image: `xenus_media_image_load()`, `xenus_media_image_free()`;
- playback: `xenus_media_play_start()`, `_stop()`, `_toggle_pause()`,
  `_seek()`, `_state()`, `_position()`, `_duration()`, `_audio_muted()`,
  `_poll_fd()`, `_timeout_ms()`, `_tick()`, `_frame()`.

All paths must be absolute regular local files; relative paths, directories,
NUL/newline control characters, and overlong paths are rejected before any
process is spawned. No shell is involved: FFmpeg is executed with an argument
vector and `LC_ALL=C`. The image pixel buffer returned by
`xenus_media_image_load()` is owned by the engine and must be released with
`xenus_media_image_free()` using the same dimensions. The frame pointer from
`xenus_media_frame()` is valid only until the next tick/seek/stop.

## Build and link

`make` builds `rust/media` with Cargo (`--release --offline --locked`) into
`rust/media/target/release/libxenus_media.a` using the same zero-dependency,
C-ABI-only pattern as UCore. The media staticlib is independent of UCore; the
desktop binary links both, and the final link passes
`-Wl,--allow-multiple-definition` because both Rust staticlibs embed the same
rustc runtime (`rust_eh_personality`, `ARGV_INIT_ARRAY`). `make clean` also
removes the media target directory.

## Tests

`tests/media_api_test` generates PNG, MP4, and WAV fixtures with FFmpeg,
then verifies extension classification, probe metadata, BGRA image decoding
and channel order, frame delivery, pause/resume, seek, replay, video-only
fallback for a broken or hung PulseAudio endpoint, audio start/error-path
honesty, and rejection of relative/directory/corrupt input:

```sh
make tests/media_api_test && ./tests/media_api_test
```

`tests/media_video_flicker_test.sh` is an Xvfb/X11 integration regression for
black frames during playback, maximize/external resize, and pause/resume
(captured at 60fps with FFmpeg's `blackframe` filter). It requires `Xvfb`,
`xdotool`, `xprop`, ImageMagick, and `ffmpeg`:

```sh
bash tests/media_video_flicker_test.sh 3
```
