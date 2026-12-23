/*
 * XENUS Graphics Engine - backend-neutral canvas conversion and frame pacing.
 *
 * No Xlib calls, no threads and no hidden allocations in the frame path.
 * The two small buffers used by the wallpaper renderer are owned by main.c;
 * pixel conversion is delegated to UCore's Rust wallpaper kernel while this
 * module keeps the C ABI and O(1) scheduler state.
 */
#include "graphics_engine.h"

#include <string.h>

#define GE_FRAME_MS 16
#define GE_INTERP_FRAME_MS 8

static GraphicsEngineConfig ge_cfg;
static int ge_pacing_armed;
static uint64_t ge_next_deadline;

void graphics_engine_init(void)
{
    memset(&ge_cfg, 0, sizeof(ge_cfg));
    graphics_engine_pace_reset();
}

void graphics_engine_shutdown(void)
{
    memset(&ge_cfg, 0, sizeof(ge_cfg));
    graphics_engine_pace_reset();
}

void graphics_engine_configure(const GraphicsEngineConfig *config)
{
    GraphicsEngineConfig next;
    int pacing_was;

    if (!config) {
        memset(&ge_cfg, 0, sizeof(ge_cfg));
        graphics_engine_pace_reset();
        return;
    }
    next = *config;
    /* Normalise flags to strict booleans. */
    next.enabled = next.enabled ? 1 : 0;
    next.adaptive_resolution = next.adaptive_resolution ? 1 : 0;
    next.spatial_upscaling = next.spatial_upscaling ? 1 : 0;
    next.temporal_upscaling = next.temporal_upscaling ? 1 : 0;
    next.frame_interpolation = next.frame_interpolation ? 1 : 0;
    next.frame_pacing = next.frame_pacing ? 1 : 0;
    /*
     * Reduced wallpaper rendering only exists as a pair: an adaptive
     * internal canvas plus the spatial upscaler that presents it at the
     * output size.  Discard half-enabled legacy configurations instead of
     * letting one control become an inert no-op.
     */
    if (!next.adaptive_resolution || !next.spatial_upscaling)
        next.adaptive_resolution = next.spatial_upscaling = 0;

    pacing_was = ge_cfg.enabled && ge_cfg.frame_pacing;
    ge_cfg = next;
    if (pacing_was != (ge_cfg.enabled && ge_cfg.frame_pacing) ||
        !ge_cfg.enabled)
        graphics_engine_pace_reset();
}

const GraphicsEngineConfig *graphics_engine_config(void)
{
    return &ge_cfg;
}

int graphics_engine_feature_active(int feature)
{
    if (!ge_cfg.enabled)
        return 0;
    switch (feature) {
    case GE_FEATURE_MASTER:
        return 1;
    case GE_FEATURE_ADAPTIVE_RESOLUTION:
        return ge_cfg.adaptive_resolution;
    case GE_FEATURE_SPATIAL_UPSCALING:
        return ge_cfg.spatial_upscaling;
    case GE_FEATURE_TEMPORAL_UPSCALING:
        return ge_cfg.temporal_upscaling &&
               graphics_engine_temporal_supported();
    case GE_FEATURE_FRAME_INTERPOLATION:
        return ge_cfg.frame_interpolation;
    case GE_FEATURE_FRAME_PACING:
        return ge_cfg.frame_pacing;
    default:
        return 0;
    }
}

int graphics_engine_temporal_supported(void)
{
    /* No compositor/full-frame history in the Xlib desktop backend. */
    return 0;
}

const char *graphics_engine_unavailable_reason(int feature)
{
    switch (feature) {
    case GE_FEATURE_TEMPORAL_UPSCALING:
        return "Temporal upscaling requires compositor frame history; "
               "unavailable in the Xlib desktop session.";
    default:
        return "Unsupported graphics engine feature.";
    }
}

void graphics_engine_render_size(int out_w, int out_h, int moving,
                                 int *render_w, int *render_h)
{
    long pixels;
    int rw, rh;

    if (!render_w || !render_h)
        return;
    if (out_w < 1)
        out_w = 1;
    if (out_h < 1)
        out_h = 1;
    rw = out_w;
    rh = out_h;

    if (ge_cfg.enabled && ge_cfg.adaptive_resolution && ge_cfg.spatial_upscaling) {
        pixels = (long)out_w * (long)out_h;
        if (pixels > 1920L * 1080L) {
            rw = (out_w + 1) / 2;
            rh = (out_h + 1) / 2;
        } else if (pixels > 640L * 480L) {
            rw = (out_w * 3 + 3) / 4;
            rh = (out_h * 3 + 3) / 4;
        }
        if (moving && pixels > 640L * 480L) {
            int half_w = (out_w + 1) / 2;
            int half_h = (out_h + 1) / 2;

            if (half_w < rw)
                rw = half_w;
            if (half_h < rh)
                rh = half_h;
        }
        if (rw < 1)
            rw = 1;
        if (rh < 1)
            rh = 1;
    }
    *render_w = rw;
    *render_h = rh;
}

/* Pixel conversion lives in Rust UCore (wallpaper.rs); this wrapper keeps the
 * existing C ABI for the graphics engine. */
extern int xenus_wallpaper_upscale_rgba(const uint8_t *src, int src_w, int src_h,
                                        uint8_t *dst, int dst_w, int dst_h);

int graphics_engine_upscale_rgba(const uint8_t *src, int src_w, int src_h,
                                 uint8_t *dst, int dst_w, int dst_h)
{
    return xenus_wallpaper_upscale_rgba(src, src_w, src_h, dst, dst_w, dst_h);
}

int graphics_engine_frame_interval_ms(void)
{
    if (ge_cfg.enabled && ge_cfg.frame_interpolation)
        return GE_INTERP_FRAME_MS;
    return GE_FRAME_MS;
}

static int pacing_active(void)
{
    return ge_cfg.enabled && ge_cfg.frame_pacing;
}

int graphics_engine_pace_ready(uint64_t now_ms)
{
    if (!pacing_active())
        return 1;
    if (!ge_pacing_armed)
        return 1;
    return now_ms >= ge_next_deadline ? 1 : 0;
}

int graphics_engine_pace_timeout_ms(uint64_t now_ms)
{
    uint64_t left;

    if (!pacing_active())
        return -1;
    if (!ge_pacing_armed)
        return 0;
    if (now_ms >= ge_next_deadline)
        return 0;
    left = ge_next_deadline - now_ms;
    if (left > 1000u)
        return 1000;
    return (int)left;
}

void graphics_engine_pace_presented(uint64_t now_ms)
{
    uint64_t interval;

    if (!pacing_active()) {
        graphics_engine_pace_reset();
        return;
    }
    interval = (uint64_t)graphics_engine_frame_interval_ms();
    if (!ge_pacing_armed ||
        now_ms > ge_next_deadline + interval * 4u) {
        ge_next_deadline = now_ms + interval;
    } else {
        ge_next_deadline += interval;
        /* If the loop woke slightly early for another event, never move the
           deadline backwards or force a burst of zero-delay frames. */
        if (ge_next_deadline <= now_ms)
            ge_next_deadline = now_ms + interval;
    }
    ge_pacing_armed = 1;
}

void graphics_engine_pace_reset(void)
{
    ge_pacing_armed = 0;
    ge_next_deadline = 0;
}
