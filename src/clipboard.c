/*
 * XENUS - clipboard selection owner and history surface.
 *
 * Real X11 CLIPBOARD support: XENUS owns the selection while it holds
 * copied text, serves TARGETS/UTF8_STRING/TEXT/XA_STRING requests and keeps
 * a bounded history.  Paste reads any owner through a short-lived second
 * connection, so a stalled application cannot block the shell.
 */
#include "xenus.h"

#include <xenus/clipboard.h>

#include <errno.h>
#include <poll.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

#define CL_W      380
#define CL_H      430
#define CL_TITLE  34
#define CL_PAD    14
#define CL_CARD_H 56
#define CL_GAP    8
#define CL_READ_TIMEOUT_MS 400

enum {
    CL_ID_CLEAR = 300,
    CL_ID_CLOSE,
    CL_ID_FIRST_ENTRY = 400
};

typedef struct {
    int x, y, w, h;
    int id;
} ClHit;

static Window cl_win;
static int cl_open;
static int cl_x, cl_y;
static int cl_hover = -1;
static int cl_off;
static ClHit cl_hits[32];
static int cl_nhits;
static char cl_status[96] = " ";

static Window cl_owner_win;
static Atom a_clipboard, a_primary, a_targets, a_utf8, a_text, a_sel_prop;
static int cl_owned;
static char cl_cached[XENUS_CLIP_MAX];
static int cl_cached_len;

static char cl_hist[XENUS_CLIP_HISTORY][XENUS_CLIP_MAX];
static uint64_t cl_hist_time[XENUS_CLIP_HISTORY];
static int cl_hist_n;

static Display *cl_paste_dpy;
static Window cl_paste_win;

static void cl_draw(void);

/* ---------------------------------------------------------- utilities -- */

static uint64_t cl_now_ms(void)
{
    struct timespec ts;

    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0)
        return 0;
    return (uint64_t)ts.tv_sec * 1000u + (uint64_t)ts.tv_nsec / 1000000u;
}

static void cl_age(uint64_t then_ms, char *buf, size_t size)
{
    uint64_t now = cl_now_ms();
    unsigned long age = now > then_ms ? (unsigned long)((now - then_ms) / 1000u)
                                      : 0;

    if (age < 60)
        snprintf(buf, size, "%lus", age);
    else if (age < 3600)
        snprintf(buf, size, "%lum", age / 60);
    else
        snprintf(buf, size, "%luh", age / 3600);
}

static int cl_is_ascii(const char *s)
{
    for (; *s; s++)
        if ((unsigned char)*s > 0x7f)
            return 0;
    return 1;
}

/* ------------------------------------------------------------ history -- */

static void cl_hist_push(const char *text, size_t len)
{
    int i;

    if (!text || len == 0)
        return;
    if (len >= XENUS_CLIP_MAX)
        len = XENUS_CLIP_MAX - 1;
    if (cl_hist_n > 0 && strncmp(cl_hist[0], text, len) == 0 &&
        cl_hist[0][len] == '\0')
        return;                 /* same text on top: no duplicate entry */
    if (cl_hist_n < XENUS_CLIP_HISTORY)
        cl_hist_n++;
    for (i = cl_hist_n - 1; i > 0; i--) {
        memcpy(cl_hist[i], cl_hist[i - 1], XENUS_CLIP_MAX);
        cl_hist_time[i] = cl_hist_time[i - 1];
    }
    memcpy(cl_hist[0], text, len);
    cl_hist[0][len] = '\0';
    cl_hist_time[0] = cl_now_ms();
}

int clipboard_count(void)
{
    return cl_hist_n;
}

const char *clipboard_entry(int index)
{
    if (index < 0 || index >= cl_hist_n)
        return "";
    return cl_hist[index];
}

void clipboard_clear_history(void)
{
    memset(cl_hist, 0, sizeof(cl_hist));
    memset(cl_hist_time, 0, sizeof(cl_hist_time));
    cl_hist_n = 0;
    if (cl_open)
        cl_draw();
}

/* ----------------------------------------------------------- selection -- */

int clipboard_init(void)
{
    XSetWindowAttributes wa;

    a_clipboard = XInternAtom(sc.dpy, "CLIPBOARD", False);
    a_primary = XInternAtom(sc.dpy, "PRIMARY", False);
    a_targets = XInternAtom(sc.dpy, "TARGETS", False);
    a_utf8 = XInternAtom(sc.dpy, "UTF8_STRING", False);
    a_text = XInternAtom(sc.dpy, "TEXT", False);
    a_sel_prop = XInternAtom(sc.dpy, "XENUS_SELECTION", False);

    wa.event_mask = PropertyChangeMask;
    wa.override_redirect = True;
    cl_owner_win = XCreateWindow(sc.dpy, sc.root, -10, -10, 1, 1, 0,
                                 CopyFromParent, InputOnly, CopyFromParent,
                                 CWEventMask | CWOverrideRedirect, &wa);
    if (cl_owner_win == None)
        return -1;
    return 0;
}

void clipboard_shutdown(void)
{
    if (cl_owned && cl_owner_win != None)
        XSetSelectionOwner(sc.dpy, a_clipboard, None, CurrentTime);
    cl_owned = 0;
    cl_cached[0] = '\0';
    cl_cached_len = 0;
    if (cl_owner_win != None) {
        XDestroyWindow(sc.dpy, cl_owner_win);
        cl_owner_win = None;
    }
    if (cl_paste_dpy) {
        XDestroyWindow(cl_paste_dpy, cl_paste_win);
        XCloseDisplay(cl_paste_dpy);
        cl_paste_dpy = NULL;
        cl_paste_win = None;
    }
}

static void cl_send_notify(XSelectionRequestEvent *req, Atom property)
{
    XSelectionEvent ev;

    memset(&ev, 0, sizeof(ev));
    ev.type = SelectionNotify;
    ev.display = req->display;
    ev.requestor = req->requestor;
    ev.selection = req->selection;
    ev.target = req->target;
    ev.property = property;
    ev.time = req->time;
    XSendEvent(sc.dpy, req->requestor, False, NoEventMask, (XEvent *)&ev);
    XFlush(sc.dpy);
}

static int cl_handle_request(XSelectionRequestEvent *req)
{
    Atom property = req->property != None ? req->property : req->target;
    const char *data = cl_cached;
    unsigned long len = (unsigned long)cl_cached_len;
    Atom prop_type;
    int format = 8;

    if (req->selection != a_clipboard || req->owner != cl_owner_win)
        return 0;

    if (req->target == a_targets) {
        Atom targets[4];

        targets[0] = a_targets;
        targets[1] = a_utf8;
        targets[2] = a_text;
        targets[3] = XA_STRING;
        XChangeProperty(sc.dpy, req->requestor, property, XA_ATOM, 32,
                        PropModeReplace, (unsigned char *)targets, 4);
        cl_send_notify(req, property);
        return 1;
    }
    if (req->target == a_utf8 || req->target == a_text) {
        prop_type = req->target;
    } else if (req->target == XA_STRING) {
        if (!cl_is_ascii(data)) {
            cl_send_notify(req, None);
            return 1;
        }
        prop_type = XA_STRING;
    } else {
        cl_send_notify(req, None);
        return 1;
    }
    XChangeProperty(sc.dpy, req->requestor, property, prop_type, format,
                    PropModeReplace, (const unsigned char *)data,
                    (int)len);
    cl_send_notify(req, property);
    return 1;
}

int clipboard_handle_event(XEvent *ev)
{
    if (!ev)
        return 0;
    if (ev->type == SelectionRequest) {
        cl_handle_request(&ev->xselectionrequest);
        return 1;
    }
    if (ev->type == SelectionClear && ev->xselectionclear.window ==
            cl_owner_win && ev->xselectionclear.selection == a_clipboard) {
        cl_owned = 0;
        cl_cached[0] = '\0';
        cl_cached_len = 0;
        return 1;
    }
    return 0;
}

int clipboard_copy(const char *text)
{
    size_t len;

    if (!text)
        return -1;
    len = strlen(text);
    if (len >= XENUS_CLIP_MAX)
        len = XENUS_CLIP_MAX - 1;
    if (cl_owner_win == None)
        return -1;
    memcpy(cl_cached, text, len);
    cl_cached[len] = '\0';
    cl_cached_len = (int)len;
    XSetSelectionOwner(sc.dpy, a_clipboard, cl_owner_win, CurrentTime);
    if (XGetSelectionOwner(sc.dpy, a_clipboard) != cl_owner_win) {
        cl_owned = 0;
        snprintf(cl_status, sizeof(cl_status), "selection ownership lost");
        return -1;
    }
    cl_owned = 1;
    cl_hist_push(cl_cached, len);
    XFlush(sc.dpy);
    return 0;
}

/* --------------------------------------------------------------- paste -- */

static int cl_ensure_conn(void)
{
    if (cl_paste_dpy)
        return 0;
    cl_paste_dpy = XOpenDisplay(NULL);
    if (!cl_paste_dpy)
        return -1;
    cl_paste_win = XCreateSimpleWindow(cl_paste_dpy,
                                       DefaultRootWindow(cl_paste_dpy),
                                       -1, -1, 1, 1, 0, 0, 0);
    if (cl_paste_win == None) {
        XCloseDisplay(cl_paste_dpy);
        cl_paste_dpy = NULL;
        return -1;
    }
    return 0;
}

static int cl_convert(Atom selection, Atom target, char *out, size_t size)
{
    XEvent ev;
    struct pollfd pfd;
    uint64_t deadline;
    Atom prop = a_sel_prop;
    int found = 0;

    if (cl_ensure_conn() != 0)
        return -1;
    XConvertSelection(cl_paste_dpy, selection, target, prop, cl_paste_win,
                      CurrentTime);
    XFlush(cl_paste_dpy);

    pfd.fd = ConnectionNumber(cl_paste_dpy);
    pfd.events = POLLIN;
    deadline = cl_now_ms() + CL_READ_TIMEOUT_MS;

    while (cl_now_ms() < deadline) {
        int wait = (int)(deadline - cl_now_ms());

        if (!XPending(cl_paste_dpy)) {
            int rc = poll(&pfd, 1, wait > 0 ? wait : 0);

            if (rc < 0 && errno != EINTR)
                return -1;
            if (rc == 0)
                break;
            if (rc < 0)
                continue;
        }
        while (XPending(cl_paste_dpy)) {
            XNextEvent(cl_paste_dpy, &ev);
            if (ev.type == SelectionNotify &&
                ev.xselection.requestor == cl_paste_win &&
                ev.xselection.selection == selection) {
                found = 1;
                break;
            }
        }
        if (found)
            break;
    }
    if (!found)
        return -2;

    if (ev.xselection.property == None)
        return -3;
    {
        Atom type = None;
        int format = 0;
        unsigned long nitems = 0, after = 0;
        unsigned char *data = NULL;
        long max = (long)(size > 4 ? size / 4 + 4 : 2);
        int rc;

        rc = XGetWindowProperty(cl_paste_dpy, cl_paste_win,
                                ev.xselection.property, 0, max, True,
                                AnyPropertyType, &type, &format, &nitems,
                                &after, &data);
        if (rc != Success || !data)
            return -1;
        if (format == 8) {
            size_t n = nitems < size - 1 ? nitems : size - 1;

            memcpy(out, data, n);
            out[n] = '\0';
        } else {
            nitems = 0;
        }
        XFree(data);
        if (format != 8)
            return -3;
        return (int)nitems;
    }
}

int clipboard_read(char *out, size_t size, int primary)
{
    int rc;

    if (!out || size < 2)
        return -1;
    out[0] = '\0';
    rc = cl_convert(primary ? a_primary : a_clipboard, a_utf8, out, size);
    if (rc == -3 || rc == -2)
        rc = cl_convert(primary ? a_primary : a_clipboard, XA_STRING, out,
                        size);
    if (rc < 0)
        out[0] = '\0';
    return rc;
}

int clipboard_paste_primary(char *out, size_t size)
{
    return clipboard_read(out, size, 1);
}

int clipboard_paste(char *out, size_t size)
{
    int rc;
    int owner_is_us;

    if (!out || size < 2)
        return -1;
    owner_is_us = cl_owned && cl_owner_win != None &&
                  XGetSelectionOwner(sc.dpy, a_clipboard) == cl_owner_win;
    if (cl_owned && !owner_is_us) {
        /* Another client took the selection; stop serving stale text. */
        cl_owned = 0;
        cl_cached[0] = '\0';
        cl_cached_len = 0;
    }
    if (owner_is_us && cl_cached_len > 0) {
        size_t n = (size_t)cl_cached_len < size - 1 ? (size_t)cl_cached_len
                                                    : size - 1;

        memcpy(out, cl_cached, n);
        out[n] = '\0';
        return (int)n;
    }
    rc = clipboard_read(out, size, 0);
    if (rc > 0)
        return rc;
    rc = clipboard_read(out, size, 1);
    return rc;
}

/* ------------------------------------------------------------ history surface */

static unsigned long cl_surface(void)
{
    return ui_mix(cfg.col_panel_bg, cfg.theme ? 0x000000UL : 0xffffffUL, 8);
}

static unsigned long cl_surface_hi(void)
{
    return ui_mix(cfg.col_panel_bg, cfg.theme ? 0x000000UL : 0xffffffUL, 16);
}

static unsigned long cl_line(void)
{
    return ui_mix(cfg.col_panel_bg, cfg.theme ? 0x000000UL : 0xffffffUL, 22);
}

static unsigned long cl_muted(void)
{
    return ui_dim(cfg.col_panel_fg, cfg.col_panel_bg);
}

static void cl_hit(int x, int y, int w, int h, int id)
{
    if (cl_nhits >= (int)(sizeof(cl_hits) / sizeof(cl_hits[0])))
        return;
    cl_hits[cl_nhits].x = x;
    cl_hits[cl_nhits].y = y;
    cl_hits[cl_nhits].w = w;
    cl_hits[cl_nhits].h = h;
    cl_hits[cl_nhits].id = id;
    cl_nhits++;
}

static const ClHit *cl_hit_at(int x, int y)
{
    int i;

    for (i = 0; i < cl_nhits; i++)
        if (x >= cl_hits[i].x && x < cl_hits[i].x + cl_hits[i].w &&
            y >= cl_hits[i].y && y < cl_hits[i].y + cl_hits[i].h)
            return &cl_hits[i];
    return NULL;
}

static void cl_flatten(const char *in, char *out, size_t size)
{
    size_t i, o = 0;

    for (i = 0; in[i] && o + 1 < size; i++) {
        char c = in[i];

        out[o++] = (c == '\n' || c == '\r' || c == '\t') ? ' ' : c;
    }
    out[o] = '\0';
    if (o == 0)
        snprintf(out, size, "(empty)");
}

static void cl_draw(void)
{
    int x = CL_PAD;
    int y = CL_TITLE + 10;
    int w = CL_W - 2 * CL_PAD;
    int rows = (CL_H - y - 52) / (CL_CARD_H + CL_GAP);
    int i;

    if (!cl_win)
        return;
    cl_nhits = 0;
    if (rows < 1)
        rows = 1;
    if (cl_off > cl_hist_n - rows)
        cl_off = cl_hist_n - rows;
    if (cl_off < 0)
        cl_off = 0;

    XSetForeground(sc.dpy, sc.gc, cfg.col_panel_bg);
    XFillRectangle(sc.dpy, cl_win, sc.gc, 0, 0, CL_W, CL_H);
    XSetForeground(sc.dpy, sc.gc, cl_surface());
    XFillRectangle(sc.dpy, cl_win, sc.gc, 0, 0, CL_W, CL_TITLE);
    ui_draw_traffic(cl_win, 12, CL_TITLE / 2, 1, -1, 0, cfg.col_panel_bg);
    draw_text_bold(cl_win, 76, (CL_TITLE + sc.font_ascent -
                                sc.font_descent) / 2,
                   cfg.col_panel_fg, "Clipboard");

    if (cl_hist_n == 0) {
        ui_round_fill(cl_win, x, y, w, 120, 13, cl_surface());
        ui_round_outline(cl_win, x, y, w, 120, 13, cl_line());
        {
            const char *s = "Clipboard history is empty";
            int tw = text_width(s);

            draw_text(cl_win, (CL_W - tw) / 2, y + 56, cfg.col_panel_fg, s);
            s = "Copied text appears here and in CLIPBOARD.";
            tw = text_width_small(s);
            draw_text_small(cl_win, (CL_W - tw) / 2, y + 78, cl_muted(), s);
        }
    } else {
        for (i = 0; i < rows && i < cl_hist_n; i++) {
            int idx = cl_off + i;
            int cy = y + i * (CL_CARD_H + CL_GAP);
            char flat[XENUS_CLIP_MAX];
            char age[24];

            cl_flatten(cl_hist[idx], flat, sizeof(flat));
            ui_round_fill(cl_win, x, cy, w, CL_CARD_H, 11,
                          cl_hover == CL_ID_FIRST_ENTRY + idx
                              ? cl_surface_hi() : cl_surface());
            ui_round_outline(cl_win, x, cy, w, CL_CARD_H, 11, cl_line());
            cl_age(cl_hist_time[idx], age, sizeof(age));
            draw_text_small(cl_win, x + 12, cy + 18, cl_muted(), age);
            draw_text_clip(cl_win, x + 46, x + w - 12, cy + 19,
                           cfg.col_panel_fg, flat);
            draw_text_small(cl_win, x + 12, cy + 40, cl_muted(),
                            "click to copy again");
            cl_hit(x, cy, w, CL_CARD_H, CL_ID_FIRST_ENTRY + idx);
        }
    }

    if (cl_hover == CL_ID_CLEAR)
        ui_round_fill(cl_win, x, CL_H - 42, 128, 30, 8, cl_surface_hi());
    draw_text(cl_win, x + 2, CL_H - 22, cfg.col_panel_fg, "Clear history");
    cl_hit(x, CL_H - 42, 128, 30, CL_ID_CLEAR);
    if (cl_hist_n > rows)
        draw_text_small(cl_win, x + 140, CL_H - 22, cl_muted(),
                        "scroll for older");
    if (cl_status[0] != ' ')
        draw_text_small(cl_win, x + 240, CL_H - 22, ui_yellow(), cl_status);
    XFlush(sc.dpy);
}

static void cl_action(int id)
{
    if (id == CL_ID_CLEAR) {
        clipboard_clear_history();
        snprintf(cl_status, sizeof(cl_status), "Cleared");
    } else if (id == CL_ID_CLOSE) {
        clipboard_hide();
        return;
    } else if (id >= CL_ID_FIRST_ENTRY &&
               id < CL_ID_FIRST_ENTRY + cl_hist_n) {
        if (clipboard_copy(clipboard_entry(id - CL_ID_FIRST_ENTRY)) == 0)
            snprintf(cl_status, sizeof(cl_status), "Copied");
        else
            snprintf(cl_status, sizeof(cl_status), "Copy failed");
    }
    cl_draw();
}

void clipboard_show(void)
{
    if (!cl_win) {
        XSetWindowAttributes wa;

        wa.override_redirect = True;
        wa.background_pixel = cfg.col_panel_bg;
        wa.event_mask = ExposureMask | ButtonPressMask | PointerMotionMask |
                        ButtonReleaseMask | KeyPressMask;
        cl_x = sc.sw - CL_W - 14;
        if (cl_x < 8)
            cl_x = 8;
        cl_y = reserve_top() + 6;
        if (cl_y + CL_H > sc.sh - reserve_bottom() - 6)
            cl_y = sc.sh - reserve_bottom() - CL_H - 6;
        if (cl_y < reserve_top())
            cl_y = reserve_top();
        cl_win = XCreateWindow(sc.dpy, sc.root, cl_x, cl_y, CL_W, CL_H, 0,
                               CopyFromParent, InputOutput, CopyFromParent,
                               CWOverrideRedirect | CWBackPixel | CWEventMask,
                               &wa);
        XStoreName(sc.dpy, cl_win, "XENUS Clipboard");
        ui_shape_round(cl_win, CL_W, CL_H, 16);
    }
    cl_open = 1;
    cl_hover = -1;
    cl_off = 0;
    cl_status[0] = ' ';
    XMapRaised(sc.dpy, cl_win);
    focus_track(cl_win);
    panel_update();
    XFlush(sc.dpy);
    cl_draw();
}

void clipboard_hide(void)
{
    if (!cl_open)
        return;
    cl_open = 0;
    focus_drop(cl_win);
    if (sc.focused && !sc.focused->minimized)
        focus_track(sc.focused->win);
    XUnmapWindow(sc.dpy, cl_win);
    XFlush(sc.dpy);
    panel_update();
}

void clipboard_toggle(void)
{
    if (cl_open)
        clipboard_hide();
    else
        clipboard_show();
}

int clipboard_open(void)
{
    return cl_open;
}

Window clipboard_window(void)
{
    return cl_win;
}

void clipboard_cleanup(void)
{
    if (cl_win != None) {
        XDestroyWindow(sc.dpy, cl_win);
        cl_win = None;
    }
    cl_open = 0;
}

int clipboard_expose(XExposeEvent *ev)
{
    if (!cl_win || ev->window != cl_win)
        return 0;
    if (ev->count == 0)
        cl_draw();
    return 1;
}

int clipboard_motion(XMotionEvent *ev)
{
    int found = -1;
    const ClHit *h;

    if (!cl_open || ev->window != cl_win)
        return 0;
    h = cl_hit_at((int)ev->x, (int)ev->y);
    if (h)
        found = h->id;
    if (found != cl_hover) {
        cl_hover = found;
        cl_draw();
    }
    return 1;
}

int clipboard_button(XButtonEvent *ev)
{
    const ClHit *h;
    int x, y;

    if (!cl_open || ev->window != cl_win)
        return 0;
    focus_track(cl_win);
    if (ev->button == Button4 || ev->button == Button5) {
        if (ev->button == Button4)
            cl_off--;
        else
            cl_off++;
        if (cl_off < 0)
            cl_off = 0;
        cl_draw();
        return 1;
    }
    if (ev->button != Button1)
        return 1;

    x = (int)ev->x;
    y = (int)ev->y;
    if (y < CL_TITLE) {
        int cell = 21;
        int left = 6;

        if (x >= left && x < left + 3 * cell) {
            int light = (x - left) / cell;

            if (light == UI_LIGHT_CLOSE || light == UI_LIGHT_MIN)
                clipboard_hide();
        } else {
            selfdrag_window(cl_win, ev, &cl_x, &cl_y, CL_W, CL_H);
        }
        return 1;
    }
    h = cl_hit_at(x, y);
    if (h)
        cl_action(h->id);
    return 1;
}

void clipboard_key(XKeyEvent *ev)
{
    char tmp[8];
    KeySym sym = NoSymbol;

    if (!cl_open)
        return;
    XLookupString(ev, tmp, sizeof(tmp) - 1, &sym, NULL);
    if (sym == XK_Escape)
        clipboard_hide();
    else if (sym == XK_Delete)
        cl_action(CL_ID_CLEAR);
    else if (sym == XK_Up || sym == XK_Down) {
        cl_off += sym == XK_Down ? 1 : -1;
        if (cl_off < 0)
            cl_off = 0;
        cl_draw();
    }
}
