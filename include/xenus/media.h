/*
 * XENUS native multimedia API (Rust engine, stable C ABI).
 *
 * Three components share one modular engine:
 *   - Image Viewer: PNG, JPG/JPEG, WebP, GIF (first frame)
 *   - Video Player: MP4, MKV, WebM (FFmpeg decode, BGRA frames, MJPEG-free)
 *   - Music Player: MP3, FLAC, WAV, OGG (FFmpeg decode -> PulseAudio)
 *
 * Codec/demux backend: the installed FFmpeg CLI is executed directly (no
 * shell); no external player application is launched. Audio uses FFmpeg's
 * PulseAudio muxer and therefore honours PULSE_SERVER/PULSE_COOKIE exported by
 * the XENUS audio bridge (Termux OpenSL_ES_sink). Hardware decode is requested
 * with `-hwaccel auto` only when a /dev/dri render/card node exists; otherwise
 * software decode is reported honestly.
 */
#ifndef XENUS_MEDIA_H
#define XENUS_MEDIA_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define XENUS_MEDIA_KIND_NONE  0
#define XENUS_MEDIA_KIND_IMAGE 1
#define XENUS_MEDIA_KIND_VIDEO 2
#define XENUS_MEDIA_KIND_AUDIO 3

#define XENUS_MEDIA_PLAY_STOPPED 0
#define XENUS_MEDIA_PLAY_PLAYING 1
#define XENUS_MEDIA_PLAY_PAUSED  2
#define XENUS_MEDIA_PLAY_ENDED   3
#define XENUS_MEDIA_PLAY_ERROR   4

typedef struct {
    int kind;                  /* XENUS_MEDIA_KIND_* */
    int width;
    int height;
    double duration;           /* seconds, 0 when unknown/still image */
    int has_video;
    int has_audio;
    int hw_accel;              /* 1 when hardware decode path is selected */
    char video_codec[32];
    char audio_codec[32];
    char error[256];
} XenusMediaInfo;

/* Backend/capability reporting (static strings, never NULL). */
const char *xenus_media_backend(void);
const char *xenus_media_hwaccel_status(void);
const char *xenus_media_last_error(void);
int xenus_media_error_code(void);

/* Extension classification for the supported multimedia formats. */
int xenus_media_kind_for_path(const char *path);

/* Probe a local absolute file using ffprobe. Returns 0 on success, -1 on
 * error (out->error is NUL-terminated). */
int xenus_media_probe(const char *path, XenusMediaInfo *out);

/*
 * Image API: decode and fit into max_w x max_h (1..4096), returning BGRA8888
 * pixels in *out_pixels (width*height*4 bytes, BGRA byte order). The pointer is
 * owned by the engine and MUST be released with xenus_media_image_free using
 * the same width/height. Animated GIF/WebP currently decode the first frame.
 */
int xenus_media_image_load(const char *path, int max_w, int max_h,
                           unsigned char **out_pixels,
                           int *out_w, int *out_h);
void xenus_media_image_free(unsigned char *pixels, int width, int height);

/*
 * Playback API (audio/video): single active playback session, no thread.
 * Start probes the file and spawns one FFmpeg child; video frames are read
 * non-blockingly from xenus_media_poll_fd() when the desktop poll loop wakes,
 * and xenus_media_tick() must be called on every loop iteration. Video with
 * audio falls back to muted video if the audio output fails or stalls; check
 * xenus_media_play_audio_muted() for that degraded state. Audio-only playback
 * still reports the backend error.
 */
int xenus_media_play_start(const char *path, int kind, int view_w, int view_h);
int xenus_media_play_stop(void);
int xenus_media_play_toggle_pause(void); /* returns new state or -1 */
int xenus_media_play_seek(double seconds); /* 0 ok, -1 error */
int xenus_media_play_restart(void);
int xenus_media_play_state(void);
double xenus_media_play_position(void);
double xenus_media_play_duration(void);
/* Non-zero when video playback fell back to a muted picture because the
 * audio output was unavailable/hung; 0 for normal playback or stopped. */
int xenus_media_play_audio_muted(void);
int xenus_media_poll_fd(void);       /* video pipe fd or -1 */
int xenus_media_timeout_ms(void);    /* suggested poll timeout or -1 */
void xenus_media_tick(void);

/* Latest decoded video frame as BGRA8888; NULL until a frame is available.
 * Pointer remains valid until the next tick/seek/stop. */
const unsigned char *xenus_media_frame(int *out_w, int *out_h,
                                       uint64_t *out_serial);

#ifdef __cplusplus
}
#endif

#endif /* XENUS_MEDIA_H */
