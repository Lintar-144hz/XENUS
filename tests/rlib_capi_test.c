/*
 * Stage 7/8 integration test: stable C ABI over Rlib and the migrated
 * src/api/window.c module.  Intended to run under an X server (Xvfb).
 */
#include <xenus/event.h>
#include <xenus/window.h>
#include <xenus_rlib.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int checks;
static int failures;

#define CHECK(cond, msg)                                                     \
    do {                                                                     \
        checks++;                                                            \
        if (!(cond)) {                                                       \
            failures++;                                                      \
            printf("FAIL %s:%d: %s (%s)\n", __FILE__, __LINE__, (msg),       \
                   xr_last_error());                                         \
        }                                                                    \
    } while (0)

static void test_connection_and_extensions(xr_connection_t *conn)
{
    xr_screen_info_t screen;
    xr_extension_info_t ext;
    xr_xkb_info_t xkb;

    CHECK(xr_abi_version() == XR_ABI_VERSION, "ABI version");
    CHECK(xr_get_screen_info(conn, &screen) == XR_OK, "screen info");
    CHECK(screen.width > 0 && screen.height > 0, "screen dimensions");
    CHECK(screen.root != 0 && screen.root_depth > 0, "screen resources");
    CHECK(xr_query_extension(conn, "BIG-REQUESTS", &ext) == XR_OK,
          "query BIG-REQUESTS");
    CHECK(ext.present != 0, "BIG-REQUESTS present");
    CHECK(xr_query_xkb(conn, &xkb) == XR_OK, "query XKB");
    CHECK(xkb.extension_present == 0 || xkb.supported <= 1,
          "XKB info consistent");
}

static void test_graphics_and_images(xr_connection_t *conn)
{
    xr_screen_info_t screen;
    xr_window_config_t cfg;
    xr_window_t window;
    xr_gc_config_t gc_cfg;
    xr_gc_t gc;
    xr_pixmap_t pixmap;
    uint32_t values[1];
    uint8_t image[16];
    size_t image_len = 0;
    uint8_t depth = 0;
    xr_drawable_t dw;

    CHECK(xr_get_screen_info(conn, &screen) == XR_OK, "graphics screen info");
    memset(&cfg, 0, sizeof(cfg));
    cfg.depth = 0;
    cfg.width = 160;
    cfg.height = 120;
    cfg.class_hint = 1;
    cfg.background_pixel = 0x112233;
    cfg.has_background = 1;
    cfg.event_mask = 0x0002800fu; /* exposure + key/button + structure */
    cfg.has_event_mask = 1;
    CHECK(xr_window_create(conn, &cfg, &window) == XR_OK, "create window");
    CHECK(xr_window_map(conn, window) == XR_OK, "map window");
    CHECK(xr_connection_sync(conn) == XR_OK, "sync after map");

    values[0] = 0x00ff0000u;
    gc_cfg.mask = 1u << 2; /* GCForeground */
    gc_cfg.values = values;
    gc_cfg.value_count = 1;
    dw = xr_drawable_window(window);
    CHECK(xr_gc_create(conn, dw, &gc_cfg, &gc) == XR_OK, "create GC");
    CHECK(xr_fill_rectangle(conn, dw, gc, 10, 10, 20, 20) == XR_OK,
          "fill rectangle");
    CHECK(xr_draw_line(conn, dw, gc, 1, 1, 50, 50) == XR_OK, "draw line");
    CHECK(xr_gc_set_foreground(conn, gc, 0x0000ff00u) == XR_OK,
          "change GC foreground");
    CHECK(xr_fill_rectangle(conn, dw, gc, 80, 10, 10, 10) == XR_OK,
          "fill second rectangle");
    CHECK(xr_connection_sync(conn) == XR_OK, "sync drawing");

    CHECK(xr_get_image(conn, dw, 2 /* ZPixmap */, 12, 12, 1, 1, 0xffffffffu,
                       &depth, image, sizeof(image), &image_len) == XR_OK,
          "get image");
    CHECK(image_len == 4, "get image length");
    if (image_len == 4) {
        uint32_t pixel = (uint32_t)image[0] | ((uint32_t)image[1] << 8) |
                         ((uint32_t)image[2] << 16) |
                         ((uint32_t)image[3] << 24);
        CHECK((pixel & 0x00ffffffu) == 0x00ff0000u, "rendered red pixel");
    }

    CHECK(xr_pixmap_create(conn, dw, screen.root_depth, 16, 16, &pixmap) ==
              XR_OK,
          "create pixmap");
    dw = xr_drawable_pixmap(pixmap);
    CHECK(xr_fill_rectangle(conn, dw, gc, 0, 0, 16, 16) == XR_OK,
          "fill pixmap");
    CHECK(xr_connection_sync(conn) == XR_OK, "sync pixmap");
    image_len = 0;
    CHECK(xr_get_image(conn, dw, 2, 2, 2, 1, 1, 0xffffffffu, &depth, image,
                       sizeof(image), &image_len) == XR_OK,
          "get pixmap image");
    CHECK(image_len == 4, "pixmap image length");
    CHECK(xr_pixmap_free(conn, pixmap) == XR_OK, "free pixmap");
    CHECK(xr_gc_free(conn, gc) == XR_OK, "free GC");
    CHECK(xr_window_destroy(conn, window) == XR_OK, "destroy window");
    CHECK(xr_connection_sync(conn) == XR_OK, "sync cleanup");
}

static void test_properties_fonts_focus(xr_connection_t *conn)
{
    xr_window_config_t cfg;
    xr_window_t window;
    uint32_t atom = 0;
    uint32_t type = 0;
    uint8_t format = 0;
    char buf[64];
    size_t len = 0;
    xr_font_t font;
    xr_font_info_t info;
    int32_t width = 0;
    xr_gc_config_t gc_cfg;
    xr_gc_t gc;
    uint32_t values[2];
    uint32_t focus = 0;
    uint8_t revert = 0;

    memset(&cfg, 0, sizeof(cfg));
    cfg.width = 80;
    cfg.height = 60;
    cfg.class_hint = 1;
    cfg.has_event_mask = 1;
    cfg.event_mask = 1u << 22; /* PropertyChangeMask */
    CHECK(xr_window_create(conn, &cfg, &window) == XR_OK,
          "props window create");
    CHECK(xr_intern_atom(conn, "XENUS_TEST_PROP", 0, &atom) == XR_OK,
          "intern property atom");
    CHECK(xr_change_property(conn, window, atom, xr_atom_string(), 8,
                             "hello", 5) == XR_OK,
          "change property");
    CHECK(xr_connection_sync(conn) == XR_OK, "sync property event");
    {
        xr_event_t event;
        int found = 0;
        int i;
        for (i = 0; i < 32 && !found; i++) {
            memset(&event, 0, sizeof(event));
            int rc = xr_wait_event(conn, &event);
            if (rc <= 0) {
                break;
            }
            if (event.type == 28 && event.atom == atom &&
                event.window == xr_window_id(conn, window) &&
                event.window_handle == window) {
                found = 1;
            }
        }
        CHECK(found, "PropertyNotify event conversion and handle lookup");
    }
    CHECK(xr_get_property(conn, window, atom, 0, &type, &format, buf,
                          sizeof(buf), &len) == XR_OK,
          "get property");
    CHECK(type == xr_atom_string() && format == 8 && len == 5 &&
              memcmp(buf, "hello", 5) == 0,
          "property value");
    CHECK(xr_delete_property(conn, window, atom) == XR_OK,
          "delete property");
    CHECK(xr_window_set_input_focus(conn, window, 1, 0) == XR_OK,
          "set input focus");
    CHECK(xr_connection_sync(conn) == XR_OK, "sync focus");
    CHECK(xr_window_get_input_focus(conn, &focus, &revert) == XR_OK,
          "get input focus");
    CHECK(focus != 0, "focus returned");

    CHECK(xr_font_open(conn, "fixed", &font) == XR_OK, "open fixed font");
    CHECK(xr_font_query(conn, font, &info) == XR_OK, "query font");
    CHECK(info.ascent >= 0, "font ascent");
    CHECK(xr_font_text_width8(conn, font, "hello", 5, &width) == XR_OK,
          "font text width");
    CHECK(width > 0, "font width positive");
    values[0] = 0x00ffffffu;
    values[1] = font;
    gc_cfg.mask = (1u << 2) | (1u << 14); /* foreground + font */
    gc_cfg.values = values;
    gc_cfg.value_count = 2;
    CHECK(xr_gc_create(conn, xr_drawable_window(window), &gc_cfg, &gc) ==
              XR_OK,
          "create text GC");
    CHECK(xr_image_text8(conn, xr_drawable_window(window), gc, 4, 20,
                         "hi", 2) == XR_OK,
          "draw text");
    CHECK(xr_gc_free(conn, gc) == XR_OK, "free text GC");
    CHECK(xr_font_close(conn, font) == XR_OK, "close font");
    CHECK(xr_window_destroy(conn, window) == XR_OK, "props window destroy");
    CHECK(xr_connection_sync(conn) == XR_OK, "sync props cleanup");
}


static void test_stage0_connection_and_borrowed_resources(xr_connection_t *conn)
{
    xr_connection_t *other;
    xr_window_config_t cfg;
    xr_window_t owned;
    xr_window_t foreign;
    xr_window_t borrowed;
    int16_t x = 0;
    int16_t y = 0;
    uint16_t width = 0;
    uint16_t height = 0;
    uint16_t border = 0;
    uint8_t depth = 0;
    uint32_t raw;

    CHECK(xr_connection_fd(conn) >= 0, "connection fd valid");
    CHECK(xr_connection_id(conn) != 0, "connection id non-zero");
    CHECK(xr_connection_set_timeouts(conn, 2000, 2000) == XR_OK,
          "set connection timeouts");
    CHECK(xr_connection_pending_events(conn) == 0,
          "pending client event queue empty");

    memset(&cfg, 0, sizeof(cfg));
    cfg.width = 64;
    cfg.height = 48;
    cfg.class_hint = 1;
    CHECK(xr_window_create(conn, &cfg, &owned) == XR_OK,
          "stage0 owned window");
    raw = xr_window_id(conn, owned);
    CHECK(raw != 0 && xr_window_is_owned(conn, owned) == 1,
          "owned window identity");
    CHECK(xr_window_borrow(conn, raw, &borrowed) == XR_ERR_RESOURCE,
          "cannot borrow already-owned XID");

    other = xr_connection_open(NULL);
    CHECK(other != NULL, "open second connection");
    if (other != NULL) {
        CHECK(xr_connection_id(other) != xr_connection_id(conn),
              "connection ids distinct");
        CHECK(xr_window_create(other, &cfg, &foreign) == XR_OK,
              "foreign window create");
        CHECK(xr_window_get_geometry(conn, foreign, &x, &y, &width, &height,
                                     &border, &depth) == XR_ERR_RESOURCE,
              "wrong-connection handle rejected");
        CHECK(xr_window_borrow(conn, xr_window_id(other, foreign), &borrowed) ==
                  XR_OK,
              "borrow foreign window");
        CHECK(xr_window_is_owned(conn, borrowed) == 0,
              "borrowed handle reported as borrowed");
        CHECK(xr_window_get_geometry(conn, borrowed, &x, &y, &width, &height,
                                     &border, &depth) == XR_OK,
              "borrowed window readable");
        CHECK(width == 64 && height == 48, "borrowed geometry values");
        CHECK(xr_window_destroy(conn, borrowed) == XR_ERR_RESOURCE,
              "borrowed window destroy rejected");
        CHECK(xr_window_forget(conn, borrowed) == XR_OK,
              "borrowed window forget");
        CHECK(xr_window_get_geometry(conn, borrowed, &x, &y, &width, &height,
                                     &border, &depth) == XR_ERR_RESOURCE,
              "forgotten borrowed handle stale");
        CHECK(xr_window_destroy(other, foreign) == XR_OK,
              "foreign owner destroys window");
        xr_connection_close(other);
    }
    CHECK(xr_window_destroy(conn, owned) == XR_OK, "owned window destroy");
    CHECK(xr_connection_sync(conn) == XR_OK, "stage0 sync");
}

static int event_tap_count;
static void event_tap(const xenus_event_t *ev, void *user)
{
    (void)ev;
    (void)user;
    event_tap_count++;
}

static void test_app_api_window_module(void)
{
    xenus_window_attrs_t attrs;
    xenus_window_t *w = NULL;
    xenus_window_attrs_t bad;
    xenus_event_t ev;

    memset(&attrs, 0, sizeof(attrs));
    attrs.x = 20;
    attrs.y = 30;
    attrs.width = 140;
    attrs.height = 90;
    attrs.title = "rlib-capi-test";
    attrs.background = 0x223344;
    CHECK(xenus_window_create(&attrs, &w) == XENUS_OK,
          "App API create window");
    CHECK(w != NULL && xenus_window_id(w) != 0, "App API window id");
    CHECK(xenus_api_has_display() != 0, "App API has display");
    CHECK(xenus_window_set_title(w, "rlib-capi-renamed") == XENUS_OK,
          "App API set title");
    CHECK(xenus_window_set_size(w, 180, 110) == XENUS_OK,
          "App API resize");
    CHECK(xenus_window_set_background(w, 0x334455) == XENUS_OK,
          "App API background");
    CHECK(xenus_window_show(w) == XENUS_OK, "App API show");
    CHECK(xenus_window_process_events(w, 8) >= 0,
          "App API process events");
    CHECK(xenus_window_hide(w) == XENUS_OK, "App API hide");
    xenus_window_destroy(w);
    CHECK(xenus_window_id(w) == 0, "App API destroyed id zero");

    memset(&bad, 0, sizeof(bad));
    bad.width = 0;
    bad.height = 10;
    CHECK(xenus_window_create(&bad, &w) == XENUS_ERR_ARG,
          "App API rejects zero width");
    xenus_api_close_display();
    CHECK(xenus_api_has_display() == 0, "App API closed display");

    event_tap_count = 0;
    CHECK(xenus_event_subscribe(XENUS_EVENT_ANY, event_tap, NULL) == XENUS_OK,
          "event subscribe");
    memset(&ev, 0, sizeof(ev));
    ev.type = XENUS_EVENT_WINDOW_CLOSE;
    CHECK(xenus_event_post(&ev) == XENUS_OK, "event queue post");
    CHECK(xenus_event_dispatch() >= 1, "event dispatch");
    CHECK(event_tap_count >= 1, "event callback delivered");
    CHECK(xenus_event_unsubscribe(event_tap, NULL) == XENUS_OK,
          "event unsubscribe");
}

int main(void)
{
    xr_connection_t *conn;
    const char *display = getenv("DISPLAY");

    if (!display || !*display) {
        printf("SKIP rlib_capi_test: DISPLAY not set\n");
        return 0;
    }
    conn = xr_connection_open(NULL);
    if (!conn) {
        printf("FAIL rlib_capi_test: cannot open display: %s\n", xr_last_error());
        return 1;
    }
    test_connection_and_extensions(conn);
    test_graphics_and_images(conn);
    test_properties_fonts_focus(conn);
    test_stage0_connection_and_borrowed_resources(conn);
    xr_connection_close(conn);
    test_app_api_window_module();

    printf("rlib_capi_test: %d checks, %d failures\n", checks, failures);
    return failures ? 1 : 0;
}
