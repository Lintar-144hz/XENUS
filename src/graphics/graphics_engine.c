/*
 * XENUS Graphics Engine - backend-neutral canvas conversion and frame pacing.
 *
 * No Xlib calls, no threads and no hidden allocations in the frame path.
 * The two small buffers used by the wallpaper renderer are owned by main.c;
 * this module only transforms pixels and keeps O(1) scheduler state.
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

    if (ge_cfg.enabled && ge_cfg.adaptive_resolution) {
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

static uint32_t pack_rgb(unsigned int r, unsigned int g, unsigned int b)
{
    if (r > 255)
        r = 255;
    if (g > 255)
        g = 255;
    if (b > 255)
        b = 255;
    return (r << 16) | (g << 8) | b;
}

static void unpack_rgb(uint32_t px, int *r, int *g, int *b)
{
    *r = (int)((px >> 16) & 0xffu);
    *g = (int)((px >> 8) & 0xffu);
    *b = (int)(px & 0xffu);
}

int graphics_engine_upscale_rgba(const uint8_t *src, int src_w, int src_h,
                                 uint8_t *dst, int dst_w, int dst_h)
{
    int x, y;

    if (!src || !dst || src_w <= 0 || src_h <= 0 ||
        dst_w <= 0 || dst_h <= 0)
        return -1;
    if (dst_w == src_w && dst_h == src_h) {
        memcpy(dst, src, (size_t)src_w * (size_t)src_h * 4u);
        return 0;
    }
    /* Bilinear interpolation with 16-bit fractional weights. */
    for (y = 0; y < dst_h; y++) {
        uint64_t yden = dst_h > 1 ? (uint64_t)(dst_h - 1) : 1u;
        uint64_t sy_num = (uint64_t)y * (uint64_t)(src_h - 1);
        int sy0 = (int)(sy_num / yden);
        int sy1 = sy0 + 1 < src_h ? sy0 + 1 : sy0;
        uint32_t fy = (uint32_t)(((sy_num % yden) << 16) / yden);

        for (x = 0; x < dst_w; x++) {
            uint64_t xden = dst_w > 1 ? (uint64_t)(dst_w - 1) : 1u;
            uint64_t sx_num = (uint64_t)x * (uint64_t)(src_w - 1);
            int sx0 = (int)(sx_num / xden);
            int sx1 = sx0 + 1 < src_w ? sx0 + 1 : sx0;
            uint32_t fx = (uint32_t)(((sx_num % xden) << 16) / xden);
            const uint32_t *row0 =
                (const uint32_t *)(const void *)(src +
                    (size_t)sy0 * (size_t)src_w * 4u);
            const uint32_t *row1 =
                (const uint32_t *)(const void *)(src +
                    (size_t)sy1 * (size_t)src_w * 4u);
            uint32_t *out =
                (uint32_t *)(void *)(dst + (size_t)y * (size_t)dst_w * 4u);
            int r00, g00, b00, r10, g10, b10;
            int r01, g01, b01, r11, g11, b11;
            int r0, g0, b0, r1, g1, b1;
            int r, g, b;

            unpack_rgb(row0[sx0], &r00, &g00, &b00);
            unpack_rgb(row0[sx1], &r10, &g10, &b10);
            unpack_rgb(row1[sx0], &r01, &g01, &b01);
            unpack_rgb(row1[sx1], &r11, &g11, &b11);

            r0 = r00 + (int)((int64_t)(r10 - r00) * (int64_t)fx >> 16);
            g0 = g00 + (int)((int64_t)(g10 - g00) * (int64_t)fx >> 16);
            b0 = b00 + (int)((int64_t)(b10 - b00) * (int64_t)fx >> 16);
            r1 = r01 + (int)((int64_t)(r11 - r01) * (int64_t)fx >> 16);
            g1 = g01 + (int)((int64_t)(g11 - g01) * (int64_t)fx >> 16);
            b1 = b01 + (int)((int64_t)(b11 - b01) * (int64_t)fx >> 16);

            r = r0 + (int)((int64_t)(r1 - r0) * (int64_t)fy >> 16);
            g = g0 + (int)((int64_t)(g1 - g0) * (int64_t)fy >> 16);
            b = b0 + (int)((int64_t)(b1 - b0) * (int64_t)fy >> 16);
            out[x] = pack_rgb((unsigned)r, (unsigned)g, (unsigned)b);
        }
    }
    return 0;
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
