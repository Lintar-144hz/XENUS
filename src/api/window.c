/*
 * XENUS App API - top-level window creation and interaction.
 *
 * Stage 8 migration: this module uses the XENUS Rlib C ABI directly and no
 * longer includes or calls libX11.  The connection is private to this API;
 * the public App API and behavior are unchanged.
 */
#include <xenus/event.h>
#include <xenus/window.h>

#include "internal.h"
#include <xenus_rlib.h>

#include <stdio.h>
#include <string.h>

#define WIN_POOL 8
#define WIN_TITLE_LEN 128

/* Core X11 event mask bits used by the App API window module. */
#define API_EXPOSURE_MASK        (1ul << 15)
#define API_KEY_PRESS_MASK       (1ul << 0)
#define API_KEY_RELEASE_MASK     (1ul << 1)
#define API_BUTTON_PRESS_MASK    (1ul << 2)
#define API_BUTTON_RELEASE_MASK  (1ul << 3)
#define API_STRUCTURE_MASK       (1ul << 17)

struct xenus_window {
    int used;
    xr_window_t id;
    int x, y;
    unsigned int width, height;
    char title[WIN_TITLE_LEN];
    uint32_t wm_delete;
};

static xr_connection_t *api_conn;
static struct xenus_window win_pool[WIN_POOL];

/* ------------------------------------------------------------- display -- */

static void log_rlib_error(const char *where)
{
    const char *msg = xr_last_error();
    xenus_logf(XENUS_LOG_WARN, "window: %s: %s", where,
               msg && *msg ? msg : "Rlib error");
}

static void drain_async_errors(void)
{
    xr_server_error_t err;

    if (!api_conn)
        return;
    while (xr_take_error(api_conn, &err) > 0) {
        xenus_logf(XENUS_LOG_WARN,
                   "window: X error %u (major %u, minor %u, sequence %u)",
                   (unsigned)err.error_code, (unsigned)err.major_opcode,
                   (unsigned)err.minor_opcode, (unsigned)err.sequence);
    }
}

int xenus_api_open_display(void)
{
    if (api_conn)
        return XENUS_OK;
    api_conn = xr_connection_open(NULL);
    if (!api_conn)
        return XENUS_ERR_DISPLAY;
    return XENUS_OK;
}

void xenus_api_close_display(void)
{
    if (!api_conn)
        return;
    memset(win_pool, 0, sizeof(win_pool));   /* closing frees the windows */
    xr_connection_close(api_conn);
    api_conn = NULL;
}

int xenus_api_has_display(void)
{
    return api_conn != NULL;
}

/* -------------------------------------------------------------- window -- */

static struct xenus_window *find_slot(void)
{
    int i;

    for (i = 0; i < WIN_POOL; i++) {
        if (!win_pool[i].used)
            return &win_pool[i];
    }
    return NULL;
}

static struct xenus_window *window_of(xr_window_t id)
{
    int i;

    if (id == XR_INVALID_HANDLE)
        return NULL;
    for (i = 0; i < WIN_POOL; i++) {
        if (win_pool[i].used && win_pool[i].id == id)
            return &win_pool[i];
    }
    return NULL;
}

static int check_win(const xenus_window_t *w)
{
    if (!w || !w->used)
        return XENUS_ERR_ARG;
    if (!api_conn)
        return XENUS_ERR_DISPLAY;
    return XENUS_OK;
}

int xenus_window_create(const xenus_window_attrs_t *attrs, xenus_window_t **out)
{
    static const xenus_window_attrs_t defaults = {
        XENUS_WINDOW_AUTO, XENUS_WINDOW_AUTO, 640, 400,
        "XENUS application", 0, 0x1c1f26UL
    };
    const xenus_window_attrs_t *a = attrs ? attrs : &defaults;
    xr_screen_info_t screen;
    xr_window_config_t cfg;
    struct xenus_window *w;
    xr_window_t created = XR_INVALID_HANDLE;
    int pos_x = 0;
    int pos_y = 0;
    int st;

    if (!out)
        return XENUS_ERR_ARG;
    *out = NULL;
    if (a->width == 0 || a->height == 0)
        return XENUS_ERR_ARG;

    st = xenus_api_open_display();
    if (st != XENUS_OK)
        return st;

    w = find_slot();
    if (!w)
        return XENUS_ERR_FULL;

    memset(&screen, 0, sizeof(screen));
    if (xr_get_screen_info(api_conn, &screen) != XR_OK) {
        log_rlib_error("screen info");
        return XENUS_ERR;
    }

    if (a->x != XENUS_WINDOW_AUTO)
        pos_x = a->x;
    if (a->y != XENUS_WINDOW_AUTO)
        pos_y = a->y;

    memset(&cfg, 0, sizeof(cfg));
    cfg.depth = 0;                    /* CopyFromParent */
    cfg.override_redirect = a->override_redirect ? 1u : 0u;
    cfg.has_override_redirect = 1;
    cfg.x = (int16_t)pos_x;
    cfg.y = (int16_t)pos_y;
    cfg.width = (uint16_t)a->width;
    cfg.height = (uint16_t)a->height;
    cfg.border_width = 0;
    cfg.class_hint = 1;               /* InputOutput */
    cfg.visual = 0;                   /* CopyFromParent */
    cfg.background_pixel = a->background ? a->background : 0x1c1f26UL;
    cfg.has_background = 1;
    cfg.event_mask = API_EXPOSURE_MASK | API_KEY_PRESS_MASK |
                     API_KEY_RELEASE_MASK | API_BUTTON_PRESS_MASK |
                     API_BUTTON_RELEASE_MASK | API_STRUCTURE_MASK;
    cfg.has_event_mask = 1;

    if (xr_window_create(api_conn, &cfg, &created) != XR_OK) {
        log_rlib_error("create window");
        return XENUS_ERR;
    }

    memset(w, 0, sizeof(*w));
    w->id = created;
    w->used = 1;
    w->width = a->width;
    w->height = a->height;

    {
        int16_t gx = 0, gy = 0;
        uint16_t gw = 0, gh = 0, gb = 0;
        uint8_t gd = 0;

        if (xr_window_get_geometry(api_conn, w->id, &gx, &gy, &gw, &gh,
                                   &gb, &gd) == XR_OK) {
            w->x = gx;
            w->y = gy;
            w->width = gw;
            w->height = gh;
        } else {
            w->x = (a->x == XENUS_WINDOW_AUTO) ? 0 : a->x;
            w->y = (a->y == XENUS_WINDOW_AUTO) ? 0 : a->y;
        }
    }

    {
        uint32_t atom = 0;

        if (xr_intern_atom(api_conn, "WM_DELETE_WINDOW", 0, &atom) == XR_OK) {
            w->wm_delete = atom;
            if (!a->override_redirect &&
                xr_window_set_wm_delete(api_conn, w->id) != XR_OK)
                log_rlib_error("set WM protocols");
        } else {
            log_rlib_error("intern WM_DELETE_WINDOW");
        }
    }

    xenus_window_set_title(w, a->title ? a->title : "XENUS application");
    (void)xr_connection_flush(api_conn);
    drain_async_errors();

    *out = w;
    return XENUS_OK;
}

void xenus_window_destroy(xenus_window_t *w)
{
    if (!w || !w->used)
        return;
    if (api_conn) {
        (void)xr_window_unmap(api_conn, w->id);
        (void)xr_window_destroy(api_conn, w->id);
        (void)xr_connection_flush(api_conn);
        drain_async_errors();
    }
    memset(w, 0, sizeof(*w));
}

int xenus_window_show(xenus_window_t *w)
{
    int st = check_win(w);

    if (st != XENUS_OK)
        return st;
    if (xr_window_map(api_conn, w->id) != XR_OK ||
        xr_window_raise(api_conn, w->id) != XR_OK ||
        xr_connection_flush(api_conn) != XR_OK) {
        log_rlib_error("show window");
        return XENUS_ERR;
    }
    drain_async_errors();
    return XENUS_OK;
}

int xenus_window_hide(xenus_window_t *w)
{
    int st = check_win(w);

    if (st != XENUS_OK)
        return st;
    if (xr_window_unmap(api_conn, w->id) != XR_OK ||
        xr_connection_flush(api_conn) != XR_OK) {
        log_rlib_error("hide window");
        return XENUS_ERR;
    }
    drain_async_errors();
    return XENUS_OK;
}

int xenus_window_set_title(xenus_window_t *w, const char *title)
{
    int st = check_win(w);

    if (st != XENUS_OK)
        return st;
    if (!title)
        return XENUS_ERR_ARG;
    snprintf(w->title, sizeof(w->title), "%s", title);
    if (xr_window_set_title(api_conn, w->id, w->title) != XR_OK ||
        xr_connection_flush(api_conn) != XR_OK) {
        log_rlib_error("set title");
        return XENUS_ERR;
    }
    drain_async_errors();
    return XENUS_OK;
}

int xenus_window_set_size(xenus_window_t *w, unsigned int width,
                         unsigned int height)
{
    int st = check_win(w);

    if (st != XENUS_OK)
        return st;
    if (width == 0 || height == 0 || width > 0xffffu || height > 0xffffu)
        return XENUS_ERR_ARG;
    if (xr_window_configure(api_conn, w->id, 0, 0, 0, 0, 1, (uint16_t)width,
                            1, (uint16_t)height, 0, 0) != XR_OK ||
        xr_connection_flush(api_conn) != XR_OK) {
        log_rlib_error("resize window");
        return XENUS_ERR;
    }
    w->width = width;
    w->height = height;
    drain_async_errors();
    return XENUS_OK;
}

int xenus_window_set_background(xenus_window_t *w, unsigned long color)
{
    int st = check_win(w);

    if (st != XENUS_OK)
        return st;
    if (color > 0xfffffffful)
        return XENUS_ERR_ARG;
    if (xr_window_set_background(api_conn, w->id, (uint32_t)color) != XR_OK ||
        xr_connection_flush(api_conn) != XR_OK) {
        log_rlib_error("set background");
        return XENUS_ERR;
    }
    drain_async_errors();
    return XENUS_OK;
}

unsigned long xenus_window_id(const xenus_window_t *w)
{
    uint32_t id;

    if (!w || !w->used || !api_conn)
        return 0;
    id = xr_window_id(api_conn, w->id);
    return (unsigned long)id;
}

/* ------------------------------------------------------- event mapping -- */

static int translate(const xr_event_t *xev, xenus_window_t *target,
                     xenus_event_t *out)
{
    memset(out, 0, sizeof(*out));
    out->window = target;
    out->time_ms = xenus_event_now_ms();

    switch (xev->type) {
    case 12: /* Expose */
        if (xev->count != 0)
            return 0;                       /* only the last one */
        out->type = XENUS_EVENT_WINDOW_EXPOSE;
        out->width = xev->width;
        out->height = xev->height;
        out->code = xev->count;
        return 1;
    case 22: /* ConfigureNotify */
        out->type = XENUS_EVENT_WINDOW_CONFIGURE;
        out->x = xev->x;
        out->y = xev->y;
        out->width = xev->width;
        out->height = xev->height;
        return 1;
    case 2:  /* KeyPress */
    case 3:  /* KeyRelease */
        out->type = XENUS_EVENT_WINDOW_KEY;
        out->code = xev->keysym;
        out->state = xev->state;
        out->x = xev->x;
        out->y = xev->y;
        return 1;
    case 4:  /* ButtonPress */
    case 5:  /* ButtonRelease */
        out->type = XENUS_EVENT_WINDOW_BUTTON;
        out->code = xev->detail;
        out->state = xev->state;
        out->x = xev->x;
        out->y = xev->y;
        return 1;
    case 33: /* ClientMessage */
        if (target->wm_delete == 0 ||
            xev->atom != target->wm_delete ||
            (uint32_t)xev->data[0] != target->wm_delete)
            return 0;
        out->type = XENUS_EVENT_WINDOW_CLOSE;
        snprintf(out->text, sizeof(out->text), "wm-delete");
        return 1;
    default:
        return 0;
    }
}

int xenus_window_process_events(xenus_window_t *w, int max_events)
{
    int posted = 0;

    if (!w || !w->used)
        return XENUS_ERR_ARG;
    if (!api_conn)
        return XENUS_ERR_DISPLAY;
    if (max_events <= 0)
        max_events = 64;

    drain_async_errors();
    while (posted < max_events) {
        xr_event_t xev;
        xenus_event_t ev;
        xenus_window_t *target;
        int rc;

        memset(&xev, 0, sizeof(xev));
        rc = xr_poll_event(api_conn, &xev);
        if (rc < 0) {
            log_rlib_error("poll event");
            break;
        }
        if (rc == 0)
            break;
        target = window_of(xev.window_handle);
        if (!target)
            continue;
        if (translate(&xev, target, &ev) == 0)
            continue;
        if (xenus_event_post(&ev) == XENUS_OK)
            posted++;
    }
    drain_async_errors();
    return posted;
}
