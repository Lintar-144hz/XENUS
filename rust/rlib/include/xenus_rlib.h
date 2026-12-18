/*
 * XENUS Rlib C ABI (Stage 7)
 *
 * Stable C interface over the dependency-free native X11 protocol client.
 * It never uses libX11/XCB.  All X11 communication uses the configured
 * DISPLAY environment (or an explicit local Unix display name).
 *
 * Ownership:
 *   - xr_connection_t is owned by the caller; close with xr_connection_close.
 *     A connection and its handles must not be used concurrently from
 *     multiple threads.
 *   - Resource handles (xr_window_t, xr_gc_t, xr_pixmap_t, xr_font_t) are
 *     connection-local opaque tokens (0 is invalid) carrying connection
 *     identity.  Tokens from another connection, wrong-kind or stale tokens
 *     are rejected with XR_ERR_RESOURCE without wire I/O.  Owned tokens must
 *     be released with the matching function; borrowed foreign windows are
 *     created with xr_window_borrow, are never freed by this connection, and
 *     must only be forgotten with xr_window_forget.  Closing the connection
 *     invalidates every handle.
 *   - Events are copied into caller-owned xr_event_t values.
 *   - Caller-supplied buffers are never retained by the library.
 *   - xr_last_error() returns a thread-local string valid until the next
 *     Rlib call on the same thread.
 */
#ifndef XENUS_RLIB_H
#define XENUS_RLIB_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define XR_ABI_VERSION 1u
#define XR_INVALID_HANDLE ((uint64_t)0)

typedef struct xr_connection xr_connection_t;
typedef uint64_t xr_window_t;
typedef uint64_t xr_gc_t;
typedef uint64_t xr_pixmap_t;
typedef uint64_t xr_font_t;

typedef enum xr_status {
    XR_OK = 0,
    XR_ERR_ARG = -1,
    XR_ERR_DISPLAY = -2,
    XR_ERR_CONNECTION = -3,
    XR_ERR_PROTOCOL = -4,
    XR_ERR_RESOURCE = -5,
    XR_ERR_UNSUPPORTED = -6,
    XR_ERR_QUEUE = -7,
    XR_ERR_BUFFER = -8,
    XR_ERR_INTERNAL = -9,
    XR_ERR_TIMEOUT = -10,
    XR_ERR_CLOSED = -11
} xr_status_t;

const char *xr_last_error(void);
uint32_t xr_abi_version(void);

/* ------------------------------------------------------------- connection */

xr_connection_t *xr_connection_open(const char *display_name);
void xr_connection_close(xr_connection_t *conn);
xr_status_t xr_connection_flush(xr_connection_t *conn);
xr_status_t xr_connection_sync(xr_connection_t *conn);

/*
 * Connection ownership and event-loop contract:
 *   - xr_connection_fd returns a borrowed descriptor owned by the connection,
 *     suitable only for poll()/select() readiness.  The caller must not close
 *     it or read/write it directly; use xr_poll_event after readiness.
 *   - The descriptor remains owned until xr_connection_close; closing the
 *     connection invalidates every token from it.
 *   - xr_connection_set_timeouts sets read/write socket timeouts in
 *     milliseconds; 0 disables the corresponding timeout.  Timeout failures
 *     return XR_ERR_TIMEOUT, peer disconnects return XR_ERR_CLOSED, and other
 *     transport failures return XR_ERR_CONNECTION.
 *   - Wake-up is descriptor readiness; there is no background thread or
 *     second blocking event loop.  xr_poll_event returns 0 promptly when no
 *     event is ready.
 */
int xr_connection_fd(xr_connection_t *conn);
uint64_t xr_connection_id(xr_connection_t *conn);
xr_status_t xr_connection_set_timeouts(xr_connection_t *conn,
                                       uint32_t read_timeout_ms,
                                       uint32_t write_timeout_ms);
/* Number of decoded events currently buffered in the client event queue. */
uint32_t xr_connection_pending_events(xr_connection_t *conn);

typedef struct xr_screen_info {
    uint32_t root;
    uint32_t colormap;
    uint32_t root_visual;
    uint32_t white_pixel;
    uint32_t black_pixel;
    uint16_t width;
    uint16_t height;
    uint16_t width_mm;
    uint16_t height_mm;
    uint8_t root_depth;
    uint8_t min_keycode;
    uint8_t max_keycode;
    uint8_t image_byte_order; /* 0 = LSBFirst, 1 = MSBFirst */
    uint8_t bitmap_bit_order; /* 0 = least significant, 1 = most */
    uint8_t scanline_unit;
    uint8_t scanline_pad;
    uint8_t reserved;
    uint32_t resource_id_base;
    uint32_t resource_id_mask;
} xr_screen_info_t;

xr_status_t xr_get_screen_info(xr_connection_t *conn, xr_screen_info_t *out_info);

typedef struct xr_extension_info {
    uint8_t present;
    uint8_t major_opcode;
    uint8_t first_event;
    uint8_t first_error;
} xr_extension_info_t;

xr_status_t xr_query_extension(xr_connection_t *conn, const char *name,
                               xr_extension_info_t *out_info);

typedef struct xr_xkb_info {
    uint8_t extension_present;
    uint8_t supported;
    uint16_t major;
    uint16_t minor;
} xr_xkb_info_t;

xr_status_t xr_query_xkb(xr_connection_t *conn, xr_xkb_info_t *out_info);

typedef struct xr_server_error {
    uint32_t resource_id;
    uint16_t sequence;
    uint8_t error_code;
    uint8_t major_opcode;
    uint16_t minor_opcode;
} xr_server_error_t;

/* Returns 1 and fills out_error when an asynchronous error is pending. */
int xr_take_error(xr_connection_t *conn, xr_server_error_t *out_error);

/* ------------------------------------------------------------------ events */

typedef struct xr_event {
    uint32_t type;          /* X11 event code (or XR_EVENT_GENERIC) */
    uint32_t window;        /* raw X11 window/drawable id */
    uint64_t window_handle; /* opaque xr_window_t if tracked by this conn */
    uint32_t root;
    uint32_t send_event;
    uint32_t state;
    uint32_t time;
    int32_t x;
    int32_t y;
    int32_t root_x;
    int32_t root_y;
    uint32_t width;
    uint32_t height;
    uint32_t border_width;
    uint32_t keycode;
    uint32_t keysym;
    uint32_t button;
    uint32_t detail;
    uint32_t notify_type;   /* GenericEvent evtype */
    uint32_t atom;
    uint32_t request;
    uint32_t first_keycode;
    uint32_t count;
    uint32_t override_redirect;
    uint32_t same_screen;
    uint32_t focus;
    uint32_t major_opcode;
    uint32_t minor_opcode;
    uint64_t data[5];       /* ClientMessage 32-bit data, zero-extended */
    uint32_t data_len;      /* GenericEvent additional payload bytes */
    const uint8_t *payload; /* valid only until next event call */
} xr_event_t;

/* Returns 1 when an event was filled, 0 when no event is pending,
 * negative xr_status_t on error. */
int xr_poll_event(xr_connection_t *conn, xr_event_t *out_event);
int xr_wait_event(xr_connection_t *conn, xr_event_t *out_event);

/* ---------------------------------------------------------------- windows */

typedef struct xr_window_config {
    uint8_t depth;
    uint8_t override_redirect;
    uint8_t has_override_redirect;
    uint8_t reserved;
    int16_t x;
    int16_t y;
    uint16_t width;
    uint16_t height;
    uint16_t border_width;
    uint16_t class_hint; /* 0 CopyFromParent, 1 InputOutput, 2 InputOnly */
    uint32_t visual;
    uint32_t background_pixel;
    uint32_t event_mask;
    uint8_t has_background;
    uint8_t has_event_mask;
    uint16_t pad;
} xr_window_config_t;

xr_status_t xr_window_create(xr_connection_t *conn, const xr_window_config_t *cfg,
                             xr_window_t *out_window);
xr_status_t xr_window_destroy(xr_connection_t *conn, xr_window_t window);
xr_status_t xr_window_map(xr_connection_t *conn, xr_window_t window);
xr_status_t xr_window_unmap(xr_connection_t *conn, xr_window_t window);
xr_status_t xr_window_raise(xr_connection_t *conn, xr_window_t window);
xr_status_t xr_window_configure(xr_connection_t *conn, xr_window_t window,
                                int has_x, int16_t x, int has_y, int16_t y,
                                int has_width, uint16_t width,
                                int has_height, uint16_t height,
                                int has_border, uint16_t border);
xr_status_t xr_window_set_background(xr_connection_t *conn, xr_window_t window,
                                     uint32_t pixel);
xr_status_t xr_window_clear(xr_connection_t *conn, xr_window_t window);
xr_status_t xr_window_set_title(xr_connection_t *conn, xr_window_t window,
                                const char *title);
xr_status_t xr_window_set_wm_delete(xr_connection_t *conn, xr_window_t window);
xr_status_t xr_window_get_geometry(xr_connection_t *conn, xr_window_t window,
                                   int16_t *x, int16_t *y,
                                   uint16_t *width, uint16_t *height,
                                   uint16_t *border_width, uint8_t *depth);
xr_status_t xr_window_get_attributes(xr_connection_t *conn, xr_window_t window,
                                     uint32_t *event_mask, uint8_t *map_state,
                                     uint32_t *visual, uint8_t *class_out);
uint32_t xr_window_id(xr_connection_t *conn, xr_window_t window);

/*
 * Borrowed/foreign XID contract:
 *   - xr_window_borrow registers an existing XID for this connection without
 *     taking ownership.  The returned token validates connection identity and
 *     resource kind like an owned token, but xr_window_destroy rejects it.
 *   - xr_window_forget removes a borrowed token locally without sending any
 *     request; the original owner remains responsible for the XID.
 *   - xr_window_is_owned returns 1 for an owned token, 0 for a borrowed token,
 *     or a negative xr_status_t for an invalid connection/handle.
 *   - A handle from another connection is rejected with XR_ERR_RESOURCE.
 */
xr_status_t xr_window_borrow(xr_connection_t *conn, uint32_t raw_xid,
                             xr_window_t *out_window);
xr_status_t xr_window_forget(xr_connection_t *conn, xr_window_t window);
int xr_window_is_owned(xr_connection_t *conn, xr_window_t window);

/* ------------------------------------------------------------ input/focus */

xr_status_t xr_window_set_input_focus(xr_connection_t *conn, xr_window_t window,
                                      uint8_t revert_to, uint32_t time);
xr_status_t xr_window_get_input_focus(xr_connection_t *conn,
                                      uint32_t *out_focus, uint8_t *out_revert_to);
xr_status_t xr_window_select_input(xr_connection_t *conn, xr_window_t window,
                                   uint32_t event_mask);

/* ------------------------------------------------------------- properties */

uint32_t xr_atom_string(void);
uint32_t xr_atom_atom(void);

xr_status_t xr_intern_atom(xr_connection_t *conn, const char *name,
                           int only_if_exists, uint32_t *out_atom);
xr_status_t xr_get_atom_name(xr_connection_t *conn, uint32_t atom,
                             char *buffer, size_t capacity, size_t *out_len);
xr_status_t xr_change_property(xr_connection_t *conn, xr_window_t window,
                               uint32_t property, uint32_t type, uint8_t format,
                               const void *data, size_t data_len);
xr_status_t xr_change_property_u32(xr_connection_t *conn, xr_window_t window,
                                   uint32_t property, uint32_t type,
                                   const uint32_t *values, size_t count);
xr_status_t xr_delete_property(xr_connection_t *conn, xr_window_t window,
                               uint32_t property);
xr_status_t xr_get_property(xr_connection_t *conn, xr_window_t window,
                            uint32_t property, uint32_t type,
                            uint32_t *out_type, uint8_t *out_format,
                            void *buffer, size_t capacity, size_t *out_len);

/* --------------------------------------------------------------- graphics */

typedef struct xr_drawable {
    uint32_t kind; /* 0 = root, 1 = window, 2 = pixmap */
    uint32_t reserved;
    uint64_t handle;
} xr_drawable_t;

xr_drawable_t xr_drawable_root(void);
xr_drawable_t xr_drawable_window(xr_window_t window);
xr_drawable_t xr_drawable_pixmap(xr_pixmap_t pixmap);

typedef struct xr_gc_config {
    uint32_t mask;            /* X11 GC value-mask bits */
    const uint32_t *values;   /* values in X11 mask bit order */
    size_t value_count;
} xr_gc_config_t;

xr_status_t xr_gc_create(xr_connection_t *conn, xr_drawable_t drawable,
                         const xr_gc_config_t *cfg, xr_gc_t *out_gc);
xr_status_t xr_gc_change(xr_connection_t *conn, xr_gc_t gc,
                         const xr_gc_config_t *cfg);
xr_status_t xr_gc_copy(xr_connection_t *conn, xr_gc_t src, xr_gc_t dst,
                       uint32_t components_mask);
xr_status_t xr_gc_free(xr_connection_t *conn, xr_gc_t gc);
xr_status_t xr_gc_set_foreground(xr_connection_t *conn, xr_gc_t gc,
                                 uint32_t foreground);

xr_status_t xr_pixmap_create(xr_connection_t *conn, xr_drawable_t drawable,
                             uint8_t depth, uint16_t width, uint16_t height,
                             xr_pixmap_t *out_pixmap);
xr_status_t xr_pixmap_free(xr_connection_t *conn, xr_pixmap_t pixmap);

xr_status_t xr_put_image(xr_connection_t *conn, xr_drawable_t drawable,
                         xr_gc_t gc, uint8_t format, uint8_t depth,
                         uint16_t width, uint16_t height, uint8_t left_pad,
                         const uint8_t *data, size_t data_len,
                         int16_t dst_x, int16_t dst_y);
xr_status_t xr_get_image(xr_connection_t *conn, xr_drawable_t drawable,
                         uint8_t format, int16_t x, int16_t y,
                         uint16_t width, uint16_t height, uint32_t plane_mask,
                         uint8_t *out_depth, uint8_t *out_data,
                         size_t capacity, size_t *out_len);

typedef struct xr_point { int16_t x, y; } xr_point_t;
typedef struct xr_rectangle { int16_t x, y; uint16_t width, height; } xr_rectangle_t;
typedef struct xr_segment { int16_t x1, y1, x2, y2; } xr_segment_t;
typedef struct xr_arc {
    int16_t x, y;
    uint16_t width, height;
    int16_t angle1, angle2;
} xr_arc_t;

xr_status_t xr_fill_rectangle(xr_connection_t *conn, xr_drawable_t drawable,
                              xr_gc_t gc, int16_t x, int16_t y,
                              uint16_t width, uint16_t height);
xr_status_t xr_draw_line(xr_connection_t *conn, xr_drawable_t drawable,
                         xr_gc_t gc, int16_t x1, int16_t y1,
                         int16_t x2, int16_t y2);
xr_status_t xr_poly_point(xr_connection_t *conn, xr_drawable_t drawable,
                          xr_gc_t gc, uint8_t coord_mode,
                          const xr_point_t *points, size_t count);
xr_status_t xr_poly_line(xr_connection_t *conn, xr_drawable_t drawable,
                         xr_gc_t gc, uint8_t coord_mode,
                         const xr_point_t *points, size_t count);
xr_status_t xr_poly_segment(xr_connection_t *conn, xr_drawable_t drawable,
                            xr_gc_t gc, const xr_segment_t *segments,
                            size_t count);
xr_status_t xr_poly_rectangle(xr_connection_t *conn, xr_drawable_t drawable,
                              xr_gc_t gc, const xr_rectangle_t *rects,
                              size_t count);
xr_status_t xr_poly_fill_rectangle(xr_connection_t *conn, xr_drawable_t drawable,
                                   xr_gc_t gc, const xr_rectangle_t *rects,
                                   size_t count);
xr_status_t xr_poly_arc(xr_connection_t *conn, xr_drawable_t drawable,
                        xr_gc_t gc, const xr_arc_t *arcs, size_t count);
xr_status_t xr_poly_fill_arc(xr_connection_t *conn, xr_drawable_t drawable,
                             xr_gc_t gc, const xr_arc_t *arcs, size_t count);
xr_status_t xr_fill_polygon(xr_connection_t *conn, xr_drawable_t drawable,
                            xr_gc_t gc, uint8_t shape, uint8_t coord_mode,
                            const xr_point_t *points, size_t count);
xr_status_t xr_copy_area(xr_connection_t *conn, xr_drawable_t src,
                         xr_drawable_t dst, xr_gc_t gc,
                         int16_t src_x, int16_t src_y, int16_t dst_x, int16_t dst_y,
                         uint16_t width, uint16_t height);
xr_status_t xr_copy_plane(xr_connection_t *conn, xr_drawable_t src,
                          xr_drawable_t dst, xr_gc_t gc,
                          int16_t src_x, int16_t src_y, int16_t dst_x, int16_t dst_y,
                          uint16_t width, uint16_t height, uint32_t bit_plane);
xr_status_t xr_clear_area(xr_connection_t *conn, xr_window_t window, int exposures,
                          int16_t x, int16_t y, uint16_t width, uint16_t height);

/* ----------------------------------------------------------------- colors */

typedef struct xr_rgb { uint16_t red, green, blue; } xr_rgb_t;

xr_status_t xr_alloc_color(xr_connection_t *conn, uint32_t colormap,
                           uint16_t red, uint16_t green, uint16_t blue,
                           uint16_t *out_red, uint16_t *out_green,
                           uint16_t *out_blue, uint32_t *out_pixel);
xr_status_t xr_alloc_named_color(xr_connection_t *conn, uint32_t colormap,
                                 const char *name, uint32_t *out_pixel,
                                 xr_rgb_t *out_exact, xr_rgb_t *out_visual);
xr_status_t xr_lookup_color(xr_connection_t *conn, uint32_t colormap,
                            const char *name, xr_rgb_t *out_exact,
                            xr_rgb_t *out_visual);
xr_status_t xr_query_colors(xr_connection_t *conn, uint32_t colormap,
                            const uint32_t *pixels, size_t count,
                            xr_rgb_t *out_colors);
xr_status_t xr_free_colors(xr_connection_t *conn, uint32_t colormap,
                           uint32_t plane_mask, const uint32_t *pixels,
                           size_t count);

/* ------------------------------------------------------------------ fonts */

typedef struct xr_font_info {
    int16_t ascent;
    int16_t descent;
    int16_t min_width;
    int16_t max_width;
    int16_t max_ascent;
    int16_t max_descent;
    uint16_t min_char_or_byte2;
    uint16_t max_char_or_byte2;
    uint16_t default_char;
    uint8_t min_byte1;
    uint8_t max_byte1;
    uint8_t all_chars_exist;
    uint8_t draw_direction;
} xr_font_info_t;

xr_status_t xr_font_open(xr_connection_t *conn, const char *name,
                         xr_font_t *out_font);
xr_status_t xr_font_close(xr_connection_t *conn, xr_font_t font);
xr_status_t xr_font_query(xr_connection_t *conn, xr_font_t font,
                          xr_font_info_t *out_info);
xr_status_t xr_font_text_width8(xr_connection_t *conn, xr_font_t font,
                                const char *text, size_t len,
                                int32_t *out_width);
xr_status_t xr_image_text8(xr_connection_t *conn, xr_drawable_t drawable,
                           xr_gc_t gc, int16_t x, int16_t y,
                           const char *text, size_t len);

/* ------------------------------------------------------------------- SHAPE */

typedef struct xr_shape_version { uint16_t major, minor; } xr_shape_version_t;

xr_status_t xr_shape_query_version(xr_connection_t *conn, int *out_present,
                                   xr_shape_version_t *out_version);
xr_status_t xr_shape_rectangles(xr_connection_t *conn, xr_window_t window,
                                uint8_t kind, uint8_t ordering, uint8_t opcode,
                                int16_t x_offset, int16_t y_offset,
                                const xr_rectangle_t *rects, size_t count);
xr_status_t xr_shape_mask(xr_connection_t *conn, xr_window_t window,
                          uint8_t kind, int16_t x_offset, int16_t y_offset,
                          uint8_t opcode, xr_pixmap_t source);
xr_status_t xr_shape_combine(xr_connection_t *conn, xr_window_t dst,
                             xr_window_t src, uint8_t kind,
                             int16_t x_offset, int16_t y_offset, uint8_t opcode);
xr_status_t xr_shape_offset(xr_connection_t *conn, xr_window_t window,
                            uint8_t kind, int16_t x_offset, int16_t y_offset);
xr_status_t xr_shape_select_input(xr_connection_t *conn, xr_window_t window,
                                  int enable);

typedef struct xr_shape_extents {
    uint8_t bounding_shaped;
    uint8_t clip_shaped;
    xr_rectangle_t bounding;
    xr_rectangle_t clip;
} xr_shape_extents_t;

xr_status_t xr_shape_query_extents(xr_connection_t *conn, xr_window_t window,
                                   xr_shape_extents_t *out_extents);


/* ------------------------------------------------- extended core/WM API */

typedef struct xr_window_create_full {
    uint64_t parent; /* 0 = root, otherwise xr_window_t */
    uint8_t depth;
    uint8_t reserved;
    uint16_t class_hint;
    int16_t x;
    int16_t y;
    uint16_t width;
    uint16_t height;
    uint16_t border_width;
    uint32_t value_mask;
    uint32_t visual;
    const uint32_t *values;
    size_t value_count;
} xr_window_create_full_t;

xr_status_t xr_window_create_full(xr_connection_t *conn,
                                  const xr_window_create_full_t *cfg,
                                  xr_window_t *out_window);
xr_status_t xr_window_change_attributes(xr_connection_t *conn,
                                        xr_window_t window,
                                        uint32_t value_mask,
                                        const uint32_t *values,
                                        size_t value_count);
xr_status_t xr_window_configure_full(xr_connection_t *conn,
                                     xr_window_t window,
                                     uint32_t value_mask,
                                     const uint32_t *values,
                                     size_t value_count);
xr_status_t xr_window_reparent(xr_connection_t *conn, xr_window_t window,
                               xr_window_t parent, int16_t x, int16_t y);

typedef struct xr_window_attrs_full {
    int16_t x;
    int16_t y;
    uint16_t width;
    uint16_t height;
    uint16_t border_width;
    uint8_t depth;
    uint8_t map_state;
    uint8_t class_hint;
    uint8_t bit_gravity;
    uint8_t win_gravity;
    uint8_t backing_store;
    uint8_t override_redirect;
    uint8_t save_under;
    uint8_t map_installed;
    uint8_t reserved;
    uint32_t visual;
    uint32_t colormap;
    uint32_t all_event_masks;
    uint32_t your_event_mask;
    uint16_t do_not_propagate_mask;
    uint32_t backing_planes;
    uint32_t backing_pixel;
} xr_window_attrs_full_t;

xr_status_t xr_window_get_attributes_full(xr_connection_t *conn,
                                          xr_window_t window,
                                          xr_window_attrs_full_t *out_attr);
xr_status_t xr_window_query_tree(xr_connection_t *conn, xr_window_t window,
                                 uint32_t *out_root, uint32_t *out_parent,
                                 uint32_t *children, size_t capacity,
                                 size_t *out_count);
xr_status_t xr_window_translate_coordinates(xr_connection_t *conn,
                                            xr_window_t src, xr_window_t dst,
                                            int16_t src_x, int16_t src_y,
                                            int32_t *out_same_screen,
                                            uint32_t *out_child,
                                            int16_t *out_dst_x,
                                            int16_t *out_dst_y);

typedef struct xr_query_pointer {
    uint8_t same_screen;
    uint8_t reserved;
    uint16_t mask;
    uint32_t root;
    uint32_t child;
    int16_t root_x;
    int16_t root_y;
    int16_t win_x;
    int16_t win_y;
} xr_query_pointer_t;

xr_status_t xr_window_query_pointer(xr_connection_t *conn, xr_window_t window,
                                    xr_query_pointer_t *out_ptr);
xr_status_t xr_send_event(xr_connection_t *conn, xr_window_t destination,
                          int propagate, uint32_t event_mask,
                          const uint8_t *event32);
typedef struct xr_event_ext {
    uint32_t event_type;
    uint32_t window;
    uint32_t root;
    uint32_t parent;
    uint32_t above_sibling;
    uint32_t child;
    int32_t x;
    int32_t y;
    int32_t root_x;
    int32_t root_y;
    uint32_t width;
    uint32_t height;
    uint32_t border_width;
    uint32_t value_mask;
    uint32_t stack_mode;
    uint32_t state;
    uint32_t time;
    uint32_t detail;
    uint32_t mode;
    uint32_t focus;
    uint32_t same_screen;
    uint32_t override_redirect;
    uint32_t place;
    uint32_t keycode;
    uint32_t button;
    uint32_t atom;
    uint32_t request;
    uint32_t first_keycode;
    uint32_t count;
} xr_event_ext_t;
xr_status_t xr_event_extras(xr_connection_t *conn, xr_event_ext_t *out_ext);

xr_status_t xr_set_selection_owner(xr_connection_t *conn, xr_window_t owner,
                                   uint32_t selection, uint32_t time);
xr_status_t xr_get_selection_owner(xr_connection_t *conn, uint32_t selection,
                                   uint32_t *out_owner);
xr_status_t xr_convert_selection(xr_connection_t *conn, xr_window_t requestor,
                                 uint32_t selection, uint32_t target,
                                 uint32_t property, uint32_t time);
xr_status_t xr_save_set_change(xr_connection_t *conn, xr_window_t window,
                               int insert);
xr_status_t xr_grab_key(xr_connection_t *conn, xr_window_t window, uint8_t key,
                        uint16_t modifiers, int owner_events,
                        uint8_t pointer_mode, uint8_t keyboard_mode);
xr_status_t xr_ungrab_key(xr_connection_t *conn, xr_window_t window, uint8_t key,
                          uint16_t modifiers);
xr_status_t xr_grab_button(xr_connection_t *conn, xr_window_t window,
                           uint8_t button, uint16_t modifiers,
                           uint16_t event_mask, int owner_events,
                           uint8_t pointer_mode, uint8_t keyboard_mode,
                           xr_window_t confine_to, uint32_t cursor);
xr_status_t xr_ungrab_button(xr_connection_t *conn, xr_window_t window,
                             uint8_t button, uint16_t modifiers);
xr_status_t xr_allow_events(xr_connection_t *conn, uint8_t mode, uint32_t time);
int xr_grab_keyboard(xr_connection_t *conn, xr_window_t window,
                     int owner_events, uint8_t pointer_mode,
                     uint8_t keyboard_mode, uint32_t time);
xr_status_t xr_ungrab_keyboard(xr_connection_t *conn, uint32_t time);
int xr_grab_pointer(xr_connection_t *conn, xr_window_t window,
                    int owner_events, uint32_t event_mask,
                    uint8_t pointer_mode, uint8_t keyboard_mode,
                    xr_window_t confine_to, uint32_t cursor, uint32_t time);
xr_status_t xr_ungrab_pointer(xr_connection_t *conn, uint32_t time);
xr_status_t xr_cursor_create(xr_connection_t *conn, uint16_t shape,
                             uint64_t *out_cursor, uint32_t *out_raw_id);
xr_status_t xr_cursor_free(xr_connection_t *conn, uint64_t cursor);
xr_status_t xr_font_raw(xr_connection_t *conn, xr_font_t font,
                        uint32_t *out_raw);
xr_status_t xr_pixmap_raw(xr_connection_t *conn, xr_pixmap_t pixmap,
                          uint32_t *out_raw);
xr_status_t xr_keyboard_keysym(xr_connection_t *conn, uint8_t keycode,
                               uint32_t index, uint32_t *out_keysym);
xr_status_t xr_keysym_to_keycode(xr_connection_t *conn, uint32_t keysym,
                                 uint8_t *out_keycode);
xr_status_t xr_modifier_mapping(xr_connection_t *conn, uint8_t *out_per,
                                uint8_t *out_keycodes, size_t capacity,
                                size_t *out_count);
xr_status_t xr_refresh_keyboard_mapping(xr_connection_t *conn);
xr_status_t xr_change_property_mode(xr_connection_t *conn, xr_window_t window,
                                    uint32_t property, uint32_t type,
                                    uint8_t format, uint8_t mode,
                                    const void *data, size_t data_len);
xr_status_t xr_get_property_full(xr_connection_t *conn, xr_window_t window,
                                 uint32_t property, uint32_t type,
                                 uint32_t long_offset, uint32_t long_length,
                                 int delete, uint32_t *out_type,
                                 uint8_t *out_format,
                                 uint32_t *out_bytes_after,
                                 void *buffer, size_t capacity,
                                 size_t *out_len);

xr_status_t xr_xkb_get_repeat(xr_connection_t *conn, uint16_t *out_delay,
                              uint16_t *out_interval);
xr_status_t xr_xkb_set_repeat(xr_connection_t *conn, uint16_t delay,
                              uint16_t interval);
xr_status_t xr_xkb_get_symbols_name(xr_connection_t *conn,
                                    uint32_t *out_symbols);

#ifdef __cplusplus
}
#endif

#endif /* XENUS_RLIB_H */
