/*
 * XENUS Graphics Engine
 *
 * Backend-neutral software/canvas graphics stage for XENUS-owned surfaces.
 * It does not call Xlib.  The shell renders into an offscreen RGBA buffer,
 * passes it through this engine, and presents the result with Xlib.
 *
 * Features (limited to the gradient wallpaper canvas and shell motion):
 *   - adaptive resolution + bilinear spatial upscaling as one combined
 *     reduced-wallpaper-canvas path (independent half states are disabled)
 *   - motion tween sampling at 120 Hz instead of 60 Hz
 *   - deadline pacing for shell-motion presentation
 *
 * Temporal upscaling needs a compositor frame history which this non-
 * compositing Xlib session does not provide; the engine reports it as
 * unavailable instead of faking it.
 */
#ifndef XENUS_GRAPHICS_ENGINE_H
#define XENUS_GRAPHICS_ENGINE_H

#include <stdint.h>

typedef struct {
    int enabled;
    int adaptive_resolution;
    int spatial_upscaling;
    int temporal_upscaling;
    int frame_interpolation;
    int frame_pacing;
} GraphicsEngineConfig;

enum {
    GE_FEATURE_MASTER = 0,
    GE_FEATURE_ADAPTIVE_RESOLUTION,
    GE_FEATURE_SPATIAL_UPSCALING,
    GE_FEATURE_TEMPORAL_UPSCALING,
    GE_FEATURE_FRAME_INTERPOLATION,
    GE_FEATURE_FRAME_PACING
};

/* Initialise defaults (all off) and clear pacing state. */
void graphics_engine_init(void);
void graphics_engine_shutdown(void);

/*
 * Replace the live configuration.  The engine never mutates the caller's
 * struct.  Frame pacing is reset when the pacing configuration changes.
 */
void graphics_engine_configure(const GraphicsEngineConfig *config);
const GraphicsEngineConfig *graphics_engine_config(void);

/* 1 when the master switch and the requested feature are both active. */
int graphics_engine_feature_active(int feature);

/* Capability query used by the Settings UI and the render path. */
int graphics_engine_temporal_supported(void);
const char *graphics_engine_unavailable_reason(int feature);

/*
 * Choose the internal render dimensions for an output surface.  Adaptive
 * resolution lowers the internal gradient-wallpaper resolution on larger
 * canvases only when both adaptive resolution and bilinear spatial
 * upscaling are enabled; otherwise the output size is returned unchanged.
 * moving != 0 allows a more aggressive step for API callers with animated
 * surfaces; the live Xlib shell uses the static wallpaper path.  Dimensions
 * are clamped to at least 1x1.
 */
void graphics_engine_render_size(int out_w, int out_h, int moving,
                                 int *render_w, int *render_h);

/*
 * Bilinear spatial upscale from src (src_w x src_h) to dst (dst_w x dst_h).
 * Buffers hold packed 0x00RRGGBB pixels (32-bit).  Returns 0 on success and
 * -1 on invalid arguments.  When both dimensions match this is a copy.
 * Sample positions use fixed-point accumulation (no per-pixel division);
 * the pixel kernel is implemented in Rust UCore and exported over the C ABI.
 */
int graphics_engine_upscale_rgba(const uint8_t *src, int src_w, int src_h,
                                 uint8_t *dst, int dst_w, int dst_h);

/* Frame scheduling ---------------------------------------------------- */

/* Current target shell-motion interval in milliseconds (16 ms, or 8 ms
 * when higher-rate motion tween sampling is active). */
int graphics_engine_frame_interval_ms(void);

/*
 * Frame-pacing hooks.  When pacing is inactive or the master switch is off,
 * pace_ready() is always 1 and pace_timeout_ms() returns -1.  With pacing
 * active the caller submits at most one frame per deadline; the deadline is
 * anchored to the previous deadline (no drift) and resynchronised after a
 * long stall so wake-up bursts cannot flood the server.
 */
int graphics_engine_pace_ready(uint64_t now_ms);
int graphics_engine_pace_timeout_ms(uint64_t now_ms);
void graphics_engine_pace_presented(uint64_t now_ms);
void graphics_engine_pace_reset(void);

#endif /* XENUS_GRAPHICS_ENGINE_H */
