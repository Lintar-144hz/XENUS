#include "../src/graphics/graphics_engine.h"

#include <stdint.h>
#include <stdio.h>
#include <string.h>

static int failures;

#define CHECK(cond, msg) do { \
    if (!(cond)) { \
        fprintf(stderr, "FAIL: %s\n", msg); \
        failures++; \
    } \
} while (0)

static uint32_t pixel(const uint8_t *buf, int w, int x, int y)
{
    uint32_t v;

    memcpy(&v, buf + ((size_t)y * (size_t)w + (size_t)x) * 4u, 4u);
    return v;
}

int main(void)
{
    GraphicsEngineConfig g;
    GraphicsEngineConfig want;
    uint8_t src[2 * 2 * 4];
    uint8_t dst[4 * 4 * 4];
    uint32_t p[4] = { 0x000000UL, 0xff0000UL, 0x00ff00UL, 0x0000ffUL };
    int rw, rh;

    memcpy(src, p, sizeof(src));

    graphics_engine_init();
    CHECK(graphics_engine_feature_active(GE_FEATURE_MASTER) == 0,
          "engine defaults off");
    graphics_engine_render_size(1280, 1024, 0, &rw, &rh);
    CHECK(rw == 1280 && rh == 1024, "off keeps native render size");
    CHECK(graphics_engine_frame_interval_ms() == 16,
          "off keeps 60 Hz interval");
    CHECK(graphics_engine_pace_timeout_ms(100) == -1,
          "off disables frame pacing");

    memset(&g, 0, sizeof(g));
    g.enabled = 1;
    g.adaptive_resolution = 1;
    g.spatial_upscaling = 1;
    g.frame_interpolation = 1;
    g.frame_pacing = 1;
    graphics_engine_configure(&g);
    want = *graphics_engine_config();
    CHECK(want.enabled && want.adaptive_resolution && want.spatial_upscaling,
          "configuration is stored");
    CHECK(want.temporal_upscaling == 0, "temporal flag not invented");
    CHECK(graphics_engine_temporal_supported() == 0,
          "temporal reported unsupported");
    CHECK(graphics_engine_feature_active(GE_FEATURE_TEMPORAL_UPSCALING) == 0,
          "temporal is never active on this backend");
    CHECK(graphics_engine_unavailable_reason(GE_FEATURE_TEMPORAL_UPSCALING) !=
          NULL, "temporal reason exposed");

    graphics_engine_render_size(1280, 1024, 0, &rw, &rh);
    CHECK(rw == 960 && rh == 768, "adaptive lowers 1280x1024 to 3/4");
    graphics_engine_render_size(1280, 1024, 1, &rw, &rh);
    CHECK(rw == 640 && rh == 512, "adaptive moving step");
    CHECK(graphics_engine_feature_active(GE_FEATURE_ADAPTIVE_RESOLUTION) == 1 &&
          graphics_engine_feature_active(GE_FEATURE_SPATIAL_UPSCALING) == 1,
          "reduced canvas and upscaler activate as one pair");
    CHECK(graphics_engine_upscale_rgba(src, 2, 2, dst, 4, 4) == 0,
          "bilinear upscale succeeds");
    CHECK(pixel(dst, 4, 0, 0) == 0x000000UL, "top-left preserved");
    CHECK(pixel(dst, 4, 3, 0) == 0xff0000UL, "top-right preserved");
    CHECK(pixel(dst, 4, 0, 3) == 0x00ff00UL, "bottom-left preserved");
    CHECK(pixel(dst, 4, 3, 3) == 0x0000ffUL, "bottom-right preserved");
    CHECK(pixel(dst, 4, 1, 0) == 0x540000UL ||
          pixel(dst, 4, 1, 0) == 0x550000UL,
          "interpolated top edge");
    CHECK(graphics_engine_upscale_rgba(src, 2, 2, dst, 2, 2) == 0 &&
          memcmp(src, dst, sizeof(src)) == 0,
          "same-size path is exact copy");
    CHECK(graphics_engine_upscale_rgba(NULL, 2, 2, dst, 4, 4) != 0,
          "null source rejected");
    {
        uint8_t odd_src[3 * 2 * 4];
        uint8_t odd_dst[5 * 4 * 4];
        uint32_t solid = 0x112233UL;
        int i;

        for (i = 0; i < 3 * 2; i++)
            memcpy(odd_src + (size_t)i * 4u, &solid, 4u);
        memset(odd_dst, 0, sizeof(odd_dst));
        CHECK(graphics_engine_upscale_rgba(odd_src, 3, 2, odd_dst, 5, 4) == 0,
              "non-uniform dimensions upscale");
        for (i = 0; i < 5 * 4; i++)
            CHECK(pixel(odd_dst, 5, i % 5, i / 5) == solid,
                  "solid image stays solid across odd output dimensions");
    }
    CHECK(graphics_engine_frame_interval_ms() == 8,
          "higher-rate motion sampling requests 8 ms subframes");

    graphics_engine_pace_reset();
    CHECK(graphics_engine_pace_ready(100) == 1, "first frame ready");
    graphics_engine_pace_presented(100);
    CHECK(graphics_engine_pace_ready(104) == 0, "second frame paced");
    CHECK(graphics_engine_pace_timeout_ms(104) == 4,
          "pace timeout counts to deadline");
    CHECK(graphics_engine_pace_ready(108) == 1, "deadline releases frame");
    graphics_engine_pace_presented(108);
    CHECK(graphics_engine_pace_timeout_ms(108) == 8,
          "deadline advances without drift");
    graphics_engine_pace_presented(1000);
    CHECK(graphics_engine_pace_timeout_ms(1000) == 8,
          "long stall resynchronises pacer");

    /* Half-enabled wallpaper scaling is normalised away, never inert. */
    g.enabled = 1;
    g.adaptive_resolution = 1;
    g.spatial_upscaling = 0;
    graphics_engine_configure(&g);
    want = *graphics_engine_config();
    CHECK(want.adaptive_resolution == 0 && want.spatial_upscaling == 0,
          "adaptive without upscaler is disabled");
    CHECK(graphics_engine_feature_active(GE_FEATURE_ADAPTIVE_RESOLUTION) == 0 &&
          graphics_engine_feature_active(GE_FEATURE_SPATIAL_UPSCALING) == 0,
          "half pair reports inactive");
    graphics_engine_render_size(1280, 1024, 0, &rw, &rh);
    CHECK(rw == 1280 && rh == 1024, "half pair keeps native render size");
    g.adaptive_resolution = 0;
    g.spatial_upscaling = 1;
    graphics_engine_configure(&g);
    want = *graphics_engine_config();
    CHECK(want.adaptive_resolution == 0 && want.spatial_upscaling == 0,
          "upscaler without reduced canvas is disabled");
    graphics_engine_render_size(1280, 1024, 0, &rw, &rh);
    CHECK(rw == 1280 && rh == 1024,
          "spatial-only pair keeps native render size");

    /* Master switch off must disable every feature immediately. */
    g.enabled = 0;
    graphics_engine_configure(&g);
    CHECK(graphics_engine_feature_active(GE_FEATURE_ADAPTIVE_RESOLUTION) == 0,
          "master off disables adaptive");
    CHECK(graphics_engine_feature_active(GE_FEATURE_SPATIAL_UPSCALING) == 0,
          "master off disables spatial");
    CHECK(graphics_engine_feature_active(GE_FEATURE_FRAME_INTERPOLATION) == 0,
          "master off disables interpolation");
    CHECK(graphics_engine_feature_active(GE_FEATURE_FRAME_PACING) == 0,
          "master off disables pacing");
    CHECK(graphics_engine_frame_interval_ms() == 16,
          "master off restores 16 ms grid");
    CHECK(graphics_engine_pace_ready(100) == 1 &&
          graphics_engine_pace_timeout_ms(100) == -1,
          "master off bypasses pacing");
    graphics_engine_render_size(1280, 1024, 0, &rw, &rh);
    CHECK(rw == 1280 && rh == 1024,
          "master off restores native resolution");

    graphics_engine_shutdown();
    if (failures) {
        fprintf(stderr, "graphics_engine_test: %d failures\n", failures);
        return 1;
    }
    printf("graphics_engine_test: all checks passed\n");
    return 0;
}
