/*
 * XENUS native multimedia windows (Image Viewer, Video Player, Music Player).
 *
 * Pure Xlib presentation on top of the Rust xenus-media engine:
 *   - Image Viewer: decoded BGRA frame uploaded with XPutImage (no feh);
 *   - Video Player: FFmpeg raw BGRA frames from the Rust engine + PulseAudio;
 *   - Music Player: FFmpeg -> PulseAudio (Termux OpenSL_ES_sink) with the
 *     shared XENUS black/gold visual language and real transport controls.
 *
 * Windows are override-redirect internal apps registered with the taskbar,
 * focused through focus_track(), and ticked from the existing single poll
 * loop. No external player is spawned and no extra thread is created.
 */
#include "xenus.h"
#include <xenus/media.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#define MEDIA_N 3
#define MEDIA_TITLE 34
#define MEDIA_FOOTER 28
#define MEDIA_CTRL 58
#define MEDIA_IMAGE_W 920
#define MEDIA_IMAGE_H 640
#define MEDIA_VIDEO_W 960
#define MEDIA_VIDEO_H 640
#define MEDIA_MUSIC_W 860
#define MEDIA_MUSIC_H 560

#define MEDIA_GOLD 0xe3b04bUL
#define MEDIA_GOLD_DIM 0x6e5524UL
#define MEDIA_INK 0x08090bUL
#define MEDIA_PANEL 0x121419UL
#define MEDIA_MUTED 0x8a919eUL
#define MEDIA_BLUE 0x4da3ffUL
#define MEDIA_GREEN 0x4dd98aUL
#define MEDIA_RED 0xff5f57UL

typedef struct {
    Window win;
    Pixmap backbuf;             /* offscreen double buffer, presented atomically */
    int back_w, back_h;
    int kind;                   /* XENUS_MEDIA_KIND_* */
    int app_type;               /* TASK_APP_IMAGE/VIDEO/MUSIC */
    int visible;
    int maximized;
    int hover;                  /* traffic-light hover index or -1 */
    int hover_ctrl;             /* 0 none, 1 play, 2 seek */
    int x, y, w, h;
    int rx, ry, rw, rh;
    char path[1024];
    char title[NAME_MAX_LEN];
    char status[256];
    XenusMediaInfo info;
    int probed;

    /* Image Viewer */
    unsigned char *img_bgra;
    int img_w, img_h;
    int img_req_w, img_req_h;

    /* Video/Music */
    int play_active;
    int state;                  /* XENUS_MEDIA_PLAY_* */
    double last_pos;
    double duration;
    unsigned char *frame_buf;
    size_t frame_cap;
    int frame_w, frame_h;
    uint64_t frame_serial;
} MediaWin;

static MediaWin mw[MEDIA_N];
static int media_inited;
static int play_owner = -1;

static const char *kind_name(int kind)
{
    switch (kind) {
    case XENUS_MEDIA_KIND_IMAGE: return "Image Viewer";
    case XENUS_MEDIA_KIND_VIDEO: return "Video Player";
    case XENUS_MEDIA_KIND_AUDIO: return "Music Player";
    default: return "Media";
    }
}

static const char *base_name(const char *p)
{
    const char *s;

    if (!p || !*p)
        return "No file";
    s = strrchr(p, '/');
    return s ? s + 1 : p;
}

static int index_for_kind_file(int fkind)
{
    if (fkind == F_KIND_IMAGE)
        return 0;
    if (fkind == F_KIND_VIDEO)
        return 1;
    if (fkind == F_KIND_AUDIO)
        return 2;
    return -1;
}

static int index_for_app_type(int app_type)
{
    switch (app_type) {
    case TASK_APP_IMAGE: return 0;
    case TASK_APP_VIDEO: return 1;
    case TASK_APP_MUSIC: return 2;
    default: return -1;
    }
}

static void media_init_state(void)
{
    int i;

    if (media_inited)
        return;
    memset(mw, 0, sizeof(mw));
    for (i = 0; i < MEDIA_N; i++) {
        mw[i].kind = i + 1;     /* IMAGE=1, VIDEO=2, AUDIO=3 */
        mw[i].app_type = TASK_APP_IMAGE + i;
        mw[i].hover = -1;
        mw[i].hover_ctrl = 0;
        mw[i].state = XENUS_MEDIA_PLAY_STOPPED;
    }
    media_inited = 1;
}

static void media_free_image(MediaWin *m)
{
    if (m->img_bgra) {
        xenus_media_image_free(m->img_bgra, m->img_w, m->img_h);
        m->img_bgra = NULL;
    }
    m->img_w = m->img_h = 0;
    m->img_req_w = m->img_req_h = 0;
}

static void media_format_time(double sec, char *out, size_t n)
{
    long total;
    int mnt, rem;

    if (sec < 0 || sec != sec) /* negative or NaN */
        sec = 0;
    total = (long)sec;
    mnt = (int)(total / 60);
    rem = (int)(total % 60);
    snprintf(out, n, "%d:%02d", mnt, rem);
}

static void put_bgra(Drawable dst, const unsigned char *data, int w, int h,
                     int x, int y)
{
    XImage *img;

    if (!dst || !data || w <= 0 || h <= 0 || sc.depth < 24)
        return;
    img = XCreateImage(sc.dpy, sc.visual, (unsigned int)sc.depth, ZPixmap,
                       0, (char *)data, (unsigned int)w, (unsigned int)h,
                       32, w * 4);
    if (!img)
        return;
    XPutImage(sc.dpy, dst, sc.gc, img, 0, 0, x, y,
              (unsigned int)w, (unsigned int)h);
    img->data = NULL;           /* buffer is owned by Rust or MediaWin */
    XDestroyImage(img);
}

static void media_free_backbuffer(MediaWin *m)
{
    if (m->backbuf) {
        if (sc.dpy)
            XFreePixmap(sc.dpy, m->backbuf);
        m->backbuf = None;
    }
    m->back_w = m->back_h = 0;
}

/*
 * All drawing goes to an offscreen pixmap the size of the window, then one
 * XCopyArea presents the finished frame. Drawing the background fill, chrome
 * and video frame directly to the window exposed intermediate all-black
 * surfaces (especially at 25fps) and caused visible flicker/tearing.
 */
static Drawable media_draw_target(MediaWin *m)
{
    if (m->backbuf && m->back_w == m->w && m->back_h == m->h)
        return m->backbuf;
    media_free_backbuffer(m);
    if (m->w > 0 && m->h > 0) {
        m->backbuf = XCreatePixmap(sc.dpy, m->win, (unsigned int)m->w,
                                  (unsigned int)m->h,
                                  (unsigned int)sc.depth);
        if (m->backbuf) {
            m->back_w = m->w;
            m->back_h = m->h;
            return m->backbuf;
        }
    }
    return m->win;              /* safe fallback if the server denies pixmap */
}

static void content_rect(const MediaWin *m, int *x, int *y, int *w, int *h)
{
    int top = MEDIA_TITLE;
    int bottom = (m->kind == XENUS_MEDIA_KIND_IMAGE) ? MEDIA_FOOTER : MEDIA_CTRL;

    *x = 0;
    *y = top;
    *w = m->w;
    *h = m->h - top - bottom;
    if (*h < 40)
        *h = 40;
}

static void ctrl_geometry(const MediaWin *m, int *play_x, int *play_y,
                          int *bar_x, int *bar_y, int *bar_w)
{
    *play_x = 32;
    *play_y = m->h - MEDIA_CTRL / 2;
    *bar_x = 66;
    *bar_y = m->h - 34;
    *bar_w = m->w - 66 - 24;
    if (*bar_w < 40)
        *bar_w = 40;
}

static void media_draw_image_area(MediaWin *m, Drawable dst)
{
    int cx, cy, cw, ch;

    content_rect(m, &cx, &cy, &cw, &ch);
    if (m->img_bgra && m->img_w > 0 && m->img_h > 0) {
        int dx = cx + (cw - m->img_w) / 2;
        int dy = cy + (ch - m->img_h) / 2;

        if (dx < cx) dx = cx;
        if (dy < cy) dy = cy;
        put_bgra(dst, m->img_bgra, m->img_w, m->img_h, dx, dy);
    } else {
        const char *msg = m->status[0] ? m->status : "Loading image...";

        XSetForeground(sc.dpy, sc.gc, MEDIA_MUTED);
        draw_text(dst, 24, cy + ch / 2, MEDIA_MUTED, msg);
    }
    /* Footer with filename + dimensions + codec. */
    XSetForeground(sc.dpy, sc.gc, cfg.col_panel_bg);
    XFillRectangle(sc.dpy, dst, sc.gc, 0, m->h - MEDIA_FOOTER,
                   m->w, MEDIA_FOOTER);
    XSetForeground(sc.dpy, sc.gc, cfg.col_border_unfocus);
    XDrawLine(sc.dpy, dst, sc.gc, 0, m->h - MEDIA_FOOTER,
              m->w, m->h - MEDIA_FOOTER);

    {
        char left[256], right[160];

        if (m->img_bgra)
            snprintf(left, sizeof(left), "%.180s   %dx%d   fit",
                     base_name(m->path), m->img_w, m->img_h);
        else
            snprintf(left, sizeof(left), "%.180s", base_name(m->path));
        snprintf(right, sizeof(right), "%s",
                 m->info.video_codec[0] ? m->info.video_codec : "image");
        draw_text_small(dst, 12, m->h - 10, cfg.col_title_fg, left);
        draw_text_small(dst, m->w - 12 - text_width_small(right),
                        m->h - 10, MEDIA_MUTED, right);
    }
}

static void media_draw_media_controls(MediaWin *m, Drawable dst,
                                      const char *extra)
{
    int px, py, bx, by, bw;
    int st = m->state;
    double pos = (play_owner >= 0 && &mw[play_owner] == m)
                     ? xenus_media_play_position() : 0.0;
    double dur = m->duration > 0 ? m->duration : (m->info.duration > 0
                                                     ? m->info.duration : 0.0);
    int frac = dur > 0 ? (int)(100.0 * pos / dur) : 0;
    char tbuf[64], dbuf[64];

    if (frac < 0) frac = 0;
    if (frac > 100) frac = 100;
    ctrl_geometry(m, &px, &py, &bx, &by, &bw);

    XSetForeground(sc.dpy, sc.gc, cfg.col_panel_bg);
    XFillRectangle(sc.dpy, dst, sc.gc, 0, m->h - MEDIA_CTRL,
                   m->w, MEDIA_CTRL);
    XSetForeground(sc.dpy, sc.gc, cfg.col_border_unfocus);
    XDrawLine(sc.dpy, dst, sc.gc, 0, m->h - MEDIA_CTRL,
              m->w, m->h - MEDIA_CTRL);

    /* Progress rail + active gold segment. */
    XSetForeground(sc.dpy, sc.gc, 0x262a33UL);
    ui_round_fill(dst, bx, by, bw, 6, 3, 0x262a33UL);
    if (frac > 0)
        ui_round_fill(dst, bx, by, bw * frac / 100, 6, 3, MEDIA_GOLD);
    {
        int knob_x = bx + bw * frac / 100;

        XSetForeground(sc.dpy, sc.gc, MEDIA_GOLD);
        XFillArc(sc.dpy, dst, sc.gc, knob_x - 5, by - 2, 10, 10,
                 0, 360 * 64);
    }

    /* Play/pause button. */
    {
        unsigned long bg = (st == XENUS_MEDIA_PLAY_PLAYING) ? MEDIA_GOLD
                                                          : 0x2a2d36UL;
        unsigned long fg = (st == XENUS_MEDIA_PLAY_PLAYING) ? MEDIA_INK
                                                          : MEDIA_GOLD;

        XSetForeground(sc.dpy, sc.gc, bg);
        XFillArc(sc.dpy, dst, sc.gc, px - 17, py - 17, 34, 34, 0, 360 * 64);
        XSetForeground(sc.dpy, sc.gc, fg);
        if (st == XENUS_MEDIA_PLAY_PLAYING) {
            XFillRectangle(sc.dpy, dst, sc.gc, px - 6, py - 8, 4, 16);
            XFillRectangle(sc.dpy, dst, sc.gc, px + 2, py - 8, 4, 16);
        } else {
            XPoint tri[4] = {
                { (short)(px - 4), (short)(py - 8) },
                { (short)(px - 4), (short)(py + 8) },
                { (short)(px + 8), (short)py },
                { (short)(px - 4), (short)(py - 8) }
            };
            XFillPolygon(sc.dpy, dst, sc.gc, tri, 3, Convex,
                         CoordModeOrigin);
            (void)tri[3];
        }
    }

    media_format_time(pos, tbuf, sizeof(tbuf));
    media_format_time(dur, dbuf, sizeof(dbuf));
    {
        char info[128];

        snprintf(info, sizeof(info), "%.31s / %.31s", tbuf, dbuf);
        draw_text_small(dst, bx, m->h - 17, cfg.col_title_fg, info);
        if (extra && *extra) {
            int tw = text_width_small(extra);
            draw_text_small(dst, m->w - 16 - tw, m->h - 17,
                            st == XENUS_MEDIA_PLAY_ERROR ? MEDIA_RED
                                                         : MEDIA_MUTED,
                            extra);
        }
    }
}

static void media_draw_video(MediaWin *m, Drawable dst)
{
    int cx, cy, cw, ch;
    const char *extra = "";

    content_rect(m, &cx, &cy, &cw, &ch);
    XSetForeground(sc.dpy, sc.gc, MEDIA_INK);
    XFillRectangle(sc.dpy, dst, sc.gc, cx, cy, cw, ch);
    if (m->frame_buf && m->frame_w > 0 && m->frame_h > 0) {
        int dx = cx + (cw - m->frame_w) / 2;
        int dy = cy + (ch - m->frame_h) / 2;

        if (dx < cx) dx = cx;
        if (dy < cy) dy = cy;
        put_bgra(dst, m->frame_buf, m->frame_w, m->frame_h, dx, dy);
    } else {
        const char *msg = m->status[0] ? m->status : "Preparing video...";
        draw_text(dst, 24, cy + ch / 2, MEDIA_MUTED, msg);
    }
    if (m->state == XENUS_MEDIA_PLAY_PAUSED)
        extra = "Paused";
    else if (m->state == XENUS_MEDIA_PLAY_ENDED)
        extra = "Finished - press Space to replay";
    else if (m->state == XENUS_MEDIA_PLAY_ERROR)
        extra = m->status[0] ? m->status : "Playback error";
    else if (m->state == XENUS_MEDIA_PLAY_PLAYING &&
             xenus_media_play_audio_muted())
        extra = "Audio unavailable - muted";
    media_draw_media_controls(m, dst, extra);
}

static void media_draw_music(MediaWin *m, Drawable dst)
{
    int cx, cy, cw, ch;
    int art, ax, ay;
    int i, bars = 18;
    const char *extra = "";
    double pos = (play_owner >= 0 && &mw[play_owner] == m)
                     ? xenus_media_play_position() : 0.0;

    content_rect(m, &cx, &cy, &cw, &ch);
    XSetForeground(sc.dpy, sc.gc, MEDIA_INK);
    XFillRectangle(sc.dpy, dst, sc.gc, cx, cy, cw, ch);

    art = ch - 48;
    if (art > 320) art = 320;
    if (art < 120) art = 120;
    ax = 36;
    ay = cy + (ch - art) / 2;
    ui_round_fill(dst, ax, ay, art, art, 14, MEDIA_PANEL);
    ui_round_outline(dst, ax, ay, art, art, 14, MEDIA_GOLD_DIM);
    /* Deterministic waveform bars: progress lights the gold portion. */
    {
        int mid = ay + art / 2;
        int inner_w = art - 36;
        int step = inner_w / bars;
        int bar_w = step > 3 ? step - 3 : 2;
        int played = m->duration > 0
                         ? (int)((double)bars * pos / m->duration) : 0;

        if (played < 0) played = 0;
        if (played > bars) played = bars;
        for (i = 0; i < bars; i++) {
            int phase = (int)((pos * 3.0 + i * 0.7) * 4.0);
            int mag = 14 + ((i * 37 + (phase & 31) * 5) % (art / 3));
            int bh = mag * 2;

            if (bh > art - 32) bh = art - 32;
            XSetForeground(sc.dpy, sc.gc,
                           (m->state == XENUS_MEDIA_PLAY_PLAYING &&
                            i < played) ? MEDIA_GOLD : 0x333844UL);
            ui_round_fill(dst, ax + 18 + i * step,
                          mid - bh / 2, bar_w, bh,
                          bar_w > 3 ? 2 : 1,
                          (m->state == XENUS_MEDIA_PLAY_PLAYING &&
                           i < played) ? MEDIA_GOLD : 0x333844UL);
        }
    }

    /* Title, path and metadata to the right of the artwork. */
    {
        int tx = ax + art + 32;
        int tw = m->w - tx - 30;
        char fit[256];

        if (tw < 160) tw = 160;
        XSetForeground(sc.dpy, sc.gc, MEDIA_GOLD);
        draw_text_small(dst, tx, ay + 22, MEDIA_GOLD, "NOW PLAYING");
        snprintf(fit, sizeof(fit), "%.240s",
                 m->path[0] ? base_name(m->path) : "No track selected");
        fit_text(fit, sizeof(fit), fit, tw);
        draw_text_bold(dst, tx, ay + 48, cfg.col_title_fg, fit);
        if (m->info.audio_codec[0]) {
            char meta[256];

            snprintf(meta, sizeof(meta), "%s   %s   %s",
                     m->info.audio_codec,
                     m->info.duration > 0 ? "audio" : "audio",
                     m->info.has_audio ? "PulseAudio" : "no audio");
            fit_text(meta, sizeof(meta), meta, tw);
            draw_text_small(dst, tx, ay + 70, MEDIA_MUTED, meta);
        }
        if (m->path[0]) {
            char pbuf[512];

            snprintf(pbuf, sizeof(pbuf), "%.500s", m->path);
            fit_text(pbuf, sizeof(pbuf), pbuf, tw);
            draw_text_small(dst, tx, ay + 94, MEDIA_MUTED, pbuf);
        }
        if (m->status[0] && m->state == XENUS_MEDIA_PLAY_ERROR) {
            char ebuf[256];

            snprintf(ebuf, sizeof(ebuf), "%s", m->status);
            fit_text(ebuf, sizeof(ebuf), ebuf, tw);
            draw_text_small(dst, tx, ay + 124, MEDIA_RED, ebuf);
        }
    }

    if (m->state == XENUS_MEDIA_PLAY_PAUSED)
        extra = "Paused";
    else if (m->state == XENUS_MEDIA_PLAY_ENDED)
        extra = "Finished - Space replays";
    else if (m->state == XENUS_MEDIA_PLAY_ERROR)
        extra = "Playback error";
    else if (m->state == XENUS_MEDIA_PLAY_PLAYING)
        extra = "PulseAudio / Termux";
    media_draw_media_controls(m, dst, extra);
}

static void media_draw(MediaWin *m)
{
    char title[NAME_MAX_LEN], fit[NAME_MAX_LEN];
    Drawable dst;

    if (!m->win || !sc.dpy || m->w <= 0 || m->h <= 0)
        return;
    dst = media_draw_target(m);
    XSetForeground(sc.dpy, sc.gc, cfg.col_background);
    XFillRectangle(sc.dpy, dst, sc.gc, 0, 0, m->w, m->h);

    /* Title bar, matching Text Editor / File Manager chrome. */
    XSetForeground(sc.dpy, sc.gc, cfg.col_title_bg);
    XFillRectangle(sc.dpy, dst, sc.gc, 0, 0, m->w, MEDIA_TITLE);
    ui_draw_traffic(dst, 14, MEDIA_TITLE / 2, 1, m->hover,
                    m->maximized, cfg.col_title_bg);
    if (m->path[0])
        snprintf(title, sizeof(title), "%.31s - %.100s", kind_name(m->kind),
                 base_name(m->path));
    else
        snprintf(title, sizeof(title), "%.31s", kind_name(m->kind));
    snprintf(fit, sizeof(fit), "%s", title);
    fit_text(fit, sizeof(fit), fit, m->w - 150);
    draw_text_bold(dst, (m->w - text_width_bold(fit)) / 2, 22,
                   cfg.col_title_fg, fit);
    XSetForeground(sc.dpy, sc.gc, cfg.col_border_unfocus);
    XDrawLine(sc.dpy, dst, sc.gc, 0, MEDIA_TITLE, m->w, MEDIA_TITLE);

    if (m->kind == XENUS_MEDIA_KIND_IMAGE)
        media_draw_image_area(m, dst);
    else if (m->kind == XENUS_MEDIA_KIND_VIDEO)
        media_draw_video(m, dst);
    else
        media_draw_music(m, dst);

    XSetForeground(sc.dpy, sc.gc, MEDIA_GOLD);
    XDrawRectangle(sc.dpy, dst, sc.gc, 0, 0, m->w - 1, m->h - 1);
    if (dst != m->win)
        XCopyArea(sc.dpy, dst, m->win, sc.gc, 0, 0,
                  (unsigned int)m->w, (unsigned int)m->h, 0, 0);
}

static void media_destroy(MediaWin *m)
{
    Window old = m->win;
    int idx = (int)(m - mw);

    if (play_owner == idx) {
        xenus_media_play_stop();
        play_owner = -1;
    }
    m->play_active = 0;
    m->state = XENUS_MEDIA_PLAY_STOPPED;
    media_free_image(m);
    media_free_backbuffer(m);
    if (m->frame_buf) {
        free(m->frame_buf);
        m->frame_buf = NULL;
    }
    m->frame_cap = 0;
    m->frame_w = m->frame_h = 0;
    m->visible = 0;
    m->win = None;
    m->path[0] = '\0';
    m->status[0] = '\0';
    m->probed = 0;
    if (!old)
        return;
    focus_drop(old);
    taskbar_unregister(old);
    XDestroyWindow(sc.dpy, old);
    panel_update();
}

static void media_hide(MediaWin *m)
{
    if (!m->win || !m->visible)
        return;
    m->visible = 0;
    XUnmapWindow(sc.dpy, m->win);
    media_free_backbuffer(m);
    taskbar_set_hidden(m->win, 1);
    focus_drop(m->win);
    panel_update();
}

static void media_show(MediaWin *m)
{
    if (!m->win)
        return;
    m->visible = 1;
    XMapRaised(sc.dpy, m->win);
    XSetInputFocus(sc.dpy, m->win, RevertToPointerRoot, CurrentTime);
    focus_track(m->win);
    taskbar_set_hidden(m->win, 0);
    panel_update();
    media_draw(m);
}

static void media_close(MediaWin *m)
{
    media_destroy(m);
}

static void media_toggle_maximize(MediaWin *m)
{
    int sw = DisplayWidth(sc.dpy, DefaultScreen(sc.dpy));
    int sh = DisplayHeight(sc.dpy, DefaultScreen(sc.dpy));

    m->hover = -1;
    if (!m->maximized) {
        m->rx = m->x;
        m->ry = m->y;
        m->rw = m->w;
        m->rh = m->h;
        m->x = 0;
        m->y = 0;
        m->w = sw;
        m->h = sh;
        m->maximized = 1;
    } else {
        m->x = m->rx;
        m->y = m->ry;
        m->w = m->rw;
        m->h = m->rh;
        m->maximized = 0;
    }
    XMoveResizeWindow(sc.dpy, m->win, m->x, m->y,
                      (unsigned int)m->w, (unsigned int)m->h);
    if (m->kind == XENUS_MEDIA_KIND_IMAGE && m->path[0] && m->probed) {
        int cx, cy, cw, ch;

        content_rect(m, &cx, &cy, &cw, &ch);
        media_free_image(m);
        xenus_media_image_load(m->path, cw - 24, ch - 24,
                               &m->img_bgra, &m->img_w, &m->img_h);
        if (!m->img_bgra) {
            snprintf(m->status, sizeof(m->status), "%s",
                     xenus_media_last_error());
        }
    }
    media_draw(m);
}

static int media_create_window(MediaWin *m)
{
    XSetWindowAttributes attr;
    int sw = DisplayWidth(sc.dpy, DefaultScreen(sc.dpy));
    int sh = DisplayHeight(sc.dpy, DefaultScreen(sc.dpy));
    int dw = MEDIA_IMAGE_W, dh = MEDIA_IMAGE_H;

    if (m->kind == XENUS_MEDIA_KIND_VIDEO) {
        dw = MEDIA_VIDEO_W;
        dh = MEDIA_VIDEO_H;
    } else if (m->kind == XENUS_MEDIA_KIND_AUDIO) {
        dw = MEDIA_MUSIC_W;
        dh = MEDIA_MUSIC_H;
    }
    if (dw > sw - 40) dw = sw - 40;
    if (dh > sh - 80) dh = sh - 80;
    if (dw < 360) dw = sw > 360 ? 360 : sw;
    if (dh < 280) dh = sh > 280 ? 280 : sh;
    m->w = dw;
    m->h = dh;
    m->x = (sw - dw) / 2;
    m->y = (sh - dh) / 2;
    if (m->x < 0) m->x = 0;
    if (m->y < 0) m->y = 0;
    m->rx = m->x;
    m->ry = m->y;
    m->rw = m->w;
    m->rh = m->h;
    m->maximized = 0;

    memset(&attr, 0, sizeof(attr));
    attr.override_redirect = True;
    attr.background_pixel = cfg.col_background;
    attr.event_mask = ExposureMask | KeyPressMask |
                      ButtonPressMask | PointerMotionMask |
                      StructureNotifyMask;
    m->win = XCreateWindow(sc.dpy, sc.root, m->x, m->y,
                           (unsigned int)m->w, (unsigned int)m->h,
                           1, CopyFromParent, InputOutput, CopyFromParent,
                           CWOverrideRedirect | CWBackPixel | CWEventMask,
                           &attr);
    if (m->win)
        taskbar_register(m->win, m->app_type, kind_name(m->kind));
    return m->win != None;
}

static void media_stop_owner(int idx, const char *status)
{
    if (play_owner != idx)
        return;
    xenus_media_play_stop();
    play_owner = -1;
    mw[idx].play_active = 0;
    mw[idx].state = XENUS_MEDIA_PLAY_STOPPED;
    snprintf(mw[idx].status, sizeof(mw[idx].status), "%s",
             status ? status : "");
}

static int media_start_playback(MediaWin *m)
{
    int idx = (int)(m - mw);
    int cx, cy, cw, ch;

    if (play_owner >= 0 && play_owner != idx)
        media_stop_owner(play_owner, "Stopped");
    if (play_owner == idx)
        media_stop_owner(idx, "");
    if (!m->path[0]) {
        snprintf(m->status, sizeof(m->status),
                 "Open a file from Files or the Desktop");
        return 0;
    }
    content_rect(m, &cx, &cy, &cw, &ch);
    media_free_image(m);
    m->frame_serial = 0;
    m->frame_w = m->frame_h = 0;
    m->last_pos = 0;
    if (xenus_media_play_start(m->path, m->kind, cw - 16, ch - 16) != 0) {
        m->play_active = 0;
        m->state = XENUS_MEDIA_PLAY_ERROR;
        snprintf(m->status, sizeof(m->status), "%s",
                 xenus_media_last_error());
        if (m->visible)
            media_draw(m);
        return 0;
    }
    play_owner = idx;
    m->play_active = 1;
    m->state = XENUS_MEDIA_PLAY_PLAYING;
    m->duration = xenus_media_play_duration();
    m->status[0] = '\0';
    if (m->visible)
        media_draw(m);
    return 1;
}

static void media_toggle_play(MediaWin *m)
{
    int idx = (int)(m - mw);
    int st = (play_owner == idx) ? xenus_media_play_state()
                                 : XENUS_MEDIA_PLAY_STOPPED;

    if (play_owner != idx || st == XENUS_MEDIA_PLAY_STOPPED ||
        st == XENUS_MEDIA_PLAY_ENDED || st == XENUS_MEDIA_PLAY_ERROR) {
        media_start_playback(m);
        return;
    }
    if (st == XENUS_MEDIA_PLAY_PAUSED) {
        xenus_media_play_toggle_pause();
    } else if (st == XENUS_MEDIA_PLAY_PLAYING) {
        xenus_media_play_toggle_pause();
    }
    m->state = xenus_media_play_state();
    if (m->visible)
        media_draw(m);
}

static void media_seek_fraction(MediaWin *m, double frac)
{
    int idx = (int)(m - mw);
    double dur;

    if (play_owner != idx)
        return;
    dur = m->duration > 0 ? m->duration : xenus_media_play_duration();
    if (dur <= 0)
        return;
    if (frac < 0) frac = 0;
    if (frac > 1) frac = 1;
    if (xenus_media_play_seek(frac * dur) != 0) {
        snprintf(m->status, sizeof(m->status), "%s",
                 xenus_media_last_error());
        m->state = XENUS_MEDIA_PLAY_ERROR;
        m->play_active = 0;
        play_owner = -1;
    } else {
        m->state = xenus_media_play_state();
    }
    if (m->visible)
        media_draw(m);
}

static void media_load_image_window(MediaWin *m)
{
    int cx, cy, cw, ch;

    content_rect(m, &cx, &cy, &cw, &ch);
    media_free_image(m);
    if (xenus_media_image_load(m->path, cw - 24, ch - 24,
                               &m->img_bgra, &m->img_w, &m->img_h) != 0) {
        snprintf(m->status, sizeof(m->status), "%s",
                 xenus_media_last_error());
        return;
    }
    m->img_req_w = cw;
    m->img_req_h = ch;
    m->status[0] = '\0';
}

int media_ui_open(const char *path, int fkind)
{
    int idx = index_for_kind_file(fkind);
    MediaWin *m;
    char title[NAME_MAX_LEN];

    if (idx < 0 || !sc.dpy)
        return 0;
    media_init_state();
    m = &mw[idx];

    /* Empty invocation from the desktop/launcher gives the player a real
     * window with guidance instead of spawning anything external. */
    if (!path || !*path) {
        if (!m->win && !media_create_window(m))
            return 0;
        media_stop_owner(idx, "");
        media_free_image(m);
        m->path[0] = '\0';
        m->probed = 0;
        m->state = XENUS_MEDIA_PLAY_STOPPED;
        snprintf(m->status, sizeof(m->status),
                 "Open a %s file from Files or the Desktop",
                 m->kind == XENUS_MEDIA_KIND_IMAGE ? "image" :
                 m->kind == XENUS_MEDIA_KIND_VIDEO ? "video" : "music");
        media_show(m);
        return 1;
    }

    if (!m->win && !media_create_window(m))
        return 0;
    if (play_owner == idx)
        media_stop_owner(idx, "");
    media_free_image(m);
    m->frame_serial = 0;
    m->frame_w = m->frame_h = 0;
    m->play_active = 0;
    m->state = XENUS_MEDIA_PLAY_STOPPED;
    m->duration = 0;
    m->last_pos = 0;
    m->status[0] = '\0';
    snprintf(m->path, sizeof(m->path), "%s", path);
    memset(&m->info, 0, sizeof(m->info));
    m->probed = 0;

    snprintf(title, sizeof(title), "%s - %s", kind_name(m->kind),
             base_name(path));
    snprintf(m->title, sizeof(m->title), "%s", title);
    taskbar_register(m->win, m->app_type, m->title);
    media_show(m);

    if (xenus_media_probe(path, &m->info) != 0) {
        snprintf(m->status, sizeof(m->status), "%s",
                 m->info.error[0] ? m->info.error
                                  : "Unsupported or unreadable media");
        m->state = XENUS_MEDIA_PLAY_ERROR;
        if (m->visible)
            media_draw(m);
        return 1;
    }
    m->probed = 1;
    m->duration = m->info.duration;
    if (m->kind == XENUS_MEDIA_KIND_IMAGE) {
        media_load_image_window(m);
    } else {
        media_start_playback(m);
    }
    if (m->visible)
        media_draw(m);
    return 1;
}

static void media_tick(void)
{
    if (!media_inited)
        return;
    xenus_media_tick();
    if (play_owner < 0)
        return;
    {
        int idx = play_owner;
        MediaWin *m = &mw[idx];
        int st;

        if (!m->play_active || !m->win) {
            play_owner = -1;
            return;
        }
        st = xenus_media_play_state();
        if (st != m->state) {
            m->state = st;
            if (st == XENUS_MEDIA_PLAY_ENDED) {
                snprintf(m->status, sizeof(m->status), "Finished");
            } else if (st == XENUS_MEDIA_PLAY_ERROR) {
                snprintf(m->status, sizeof(m->status), "%s",
                         xenus_media_last_error());
            } else if (st == XENUS_MEDIA_PLAY_PLAYING) {
                m->status[0] = '\0';
            }
            if (m->visible)
                media_draw(m);
        }
        if (m->kind == XENUS_MEDIA_KIND_VIDEO &&
            st == XENUS_MEDIA_PLAY_PLAYING) {
            int fw = 0, fh = 0;
            uint64_t ser = 0;
            const unsigned char *fp = xenus_media_frame(&fw, &fh, &ser);

            if (fp && fw > 0 && fh > 0 && ser != m->frame_serial) {
                size_t need = (size_t)fw * (size_t)fh * 4;

                if (need > m->frame_cap) {
                    unsigned char *nb = realloc(m->frame_buf, need);

                    if (nb) {
                        m->frame_buf = nb;
                        m->frame_cap = need;
                    }
                }
                if (m->frame_buf && m->frame_cap >= need) {
                    memcpy(m->frame_buf, fp, need);
                    m->frame_w = fw;
                    m->frame_h = fh;
                    m->frame_serial = ser;
                    if (m->visible)
                        media_draw(m);
                }
            }
        } else if (m->kind == XENUS_MEDIA_KIND_AUDIO &&
                   st == XENUS_MEDIA_PLAY_PLAYING) {
            double pos = xenus_media_play_position();
            double diff = pos - m->last_pos;

            if (diff > 0.08 || diff < -0.08) {
                m->last_pos = pos;
                if (m->visible)
                    media_draw(m);
            }
        }
    }
}

int media_ui_expose(XExposeEvent *ev)
{
    int i;

    if (!media_inited)
        return 0;
    for (i = 0; i < MEDIA_N; i++) {
        if (mw[i].win && ev->window == mw[i].win) {
            if (ev->count == 0)
                media_draw(&mw[i]);
            return 1;
        }
    }
    return 0;
}

int media_ui_configure(XConfigureEvent *ev)
{
    int i;

    if (!media_inited || !ev)
        return 0;
    for (i = 0; i < MEDIA_N; i++) {
        MediaWin *m = &mw[i];
        int resized;

        if (!m->win || ev->window != m->win)
            continue;
        resized = ev->width != m->w || ev->height != m->h;
        m->x = ev->x;
        m->y = ev->y;
        m->w = ev->width;
        m->h = ev->height;
        if (resized) {
            media_free_backbuffer(m);
            if (m->visible)
                media_draw(m);
        }
        return 1;
    }
    return 0;
}

int media_ui_button(XButtonEvent *ev)
{
    int i;

    if (!media_inited)
        return 0;
    for (i = 0; i < MEDIA_N; i++) {
        MediaWin *m = &mw[i];

        if (!m->win || ev->window != m->win)
            continue;
        if (ev->button != Button1)
            return 1;
        focus_track(m->win);
        if (ev->y < MEDIA_TITLE) {
            if (ev->x >= 8 && ev->x < 8 + 3 * 21) {
                int light = (int)(ev->x - 8) / 21;

                if (light == UI_LIGHT_CLOSE)
                    media_close(m);
                else if (light == UI_LIGHT_MIN)
                    media_hide(m);
                else if (light == UI_LIGHT_MAX)
                    media_toggle_maximize(m);
            } else {
                selfdrag_window(m->win, ev, &m->x, &m->y, m->w, m->h);
                if (m->kind == XENUS_MEDIA_KIND_IMAGE && m->visible) {
                    /* Geometry may have changed by the drag; expose redraws. */
                }
            }
            return 1;
        }
        if (m->kind == XENUS_MEDIA_KIND_IMAGE)
            return 1;
        if (ev->y >= m->h - MEDIA_CTRL) {
            int px, py, bx, by, bw;

            ctrl_geometry(m, &px, &py, &bx, &by, &bw);
            if (ev->x <= 58 && ev->y >= m->h - MEDIA_CTRL + 6) {
                m->hover_ctrl = 1;
                media_toggle_play(m);
            } else if (ev->x >= bx - 6 && ev->x <= bx + bw + 6) {
                double frac = (double)(ev->x - bx) / (double)bw;

                media_seek_fraction(m, frac);
            }
            return 1;
        }
        return 1;
    }
    return 0;
}

int media_ui_motion(XMotionEvent *ev)
{
    int i;

    if (!media_inited)
        return 0;
    for (i = 0; i < MEDIA_N; i++) {
        MediaWin *m = &mw[i];
        int hover = -1;
        int ctrl = 0;

        if (!m->win || ev->window != m->win)
            continue;
        if (ev->y < MEDIA_TITLE && ev->x >= 8 && ev->x < 8 + 3 * 21)
            hover = (int)(ev->x - 8) / 21;
        if (m->kind != XENUS_MEDIA_KIND_IMAGE &&
            ev->y >= m->h - MEDIA_CTRL) {
            if (ev->x <= 58)
                ctrl = 1;
            else
                ctrl = 2;
        }
        if (hover != m->hover || ctrl != m->hover_ctrl) {
            m->hover = hover;
            m->hover_ctrl = ctrl;
            if (m->visible)
                media_draw(m);
        }
        return 1;
    }
    return 0;
}

void media_ui_key(XKeyEvent *ev)
{
    int i;

    if (!media_inited)
        return;
    for (i = 0; i < MEDIA_N; i++) {
        MediaWin *m = &mw[i];
        KeySym sym;
        char ch[16];
        int len;

        if (!m->win || ev->window != m->win)
            continue;
        len = XLookupString(ev, ch, sizeof(ch), &sym, NULL);
        (void)len;
        if ((ev->state & ControlMask) && (sym == XK_q || sym == XK_Q ||
                                          sym == XK_w || sym == XK_W)) {
            media_close(m);
            return;
        }
        if ((ev->state & ControlMask) && (sym == XK_f || sym == XK_F)) {
            media_toggle_maximize(m);
            return;
        }
        switch (sym) {
        case XK_Escape:
        case XK_q:
        case XK_Q:
            media_close(m);
            return;
        case XK_f:
        case XK_F:
        case XK_F11:
            media_toggle_maximize(m);
            return;
        case XK_space:
        case XK_p:
        case XK_P:
            if (m->kind != XENUS_MEDIA_KIND_IMAGE)
                media_toggle_play(m);
            return;
        case XK_r:
        case XK_R:
            if (m->kind != XENUS_MEDIA_KIND_IMAGE)
                media_toggle_play(m);
            return;
        case XK_Left:
            if (m->kind != XENUS_MEDIA_KIND_IMAGE && play_owner == i) {
                double pos = xenus_media_play_position() - 5.0;
                if (pos < 0) pos = 0;
                if (xenus_media_play_seek(pos) == 0) {
                    m->state = xenus_media_play_state();
                    if (m->visible) media_draw(m);
                }
            }
            return;
        case XK_Right:
            if (m->kind != XENUS_MEDIA_KIND_IMAGE && play_owner == i) {
                double dur = m->duration > 0 ? m->duration
                                             : xenus_media_play_duration();
                double pos = xenus_media_play_position() + 5.0;
                if (dur > 0 && pos > dur) pos = dur;
                if (xenus_media_play_seek(pos) == 0) {
                    m->state = xenus_media_play_state();
                    if (m->visible) media_draw(m);
                }
            }
            return;
        case XK_Home:
            if (m->kind != XENUS_MEDIA_KIND_IMAGE && play_owner == i) {
                if (xenus_media_play_seek(0.0) == 0) {
                    m->state = xenus_media_play_state();
                    if (m->visible) media_draw(m);
                }
            }
            return;
        default:
            break;
        }
        return;
    }
}

int media_ui_close_window(Window w)
{
    int i;

    if (!media_inited || !w)
        return 0;
    for (i = 0; i < MEDIA_N; i++) {
        if (mw[i].win == w) {
            media_close(&mw[i]);
            return 1;
        }
    }
    return 0;
}

int media_ui_hide_window(Window w)
{
    int i;

    if (!media_inited || !w)
        return 0;
    for (i = 0; i < MEDIA_N; i++) {
        if (mw[i].win == w) {
            media_hide(&mw[i]);
            return 1;
        }
    }
    return 0;
}

void media_ui_show_type(int app_type)
{
    int idx = index_for_app_type(app_type);

    if (media_inited && idx >= 0 && mw[idx].win)
        media_show(&mw[idx]);
}

void media_ui_hide_type(int app_type)
{
    int idx = index_for_app_type(app_type);

    if (media_inited && idx >= 0 && mw[idx].win)
        media_hide(&mw[idx]);
}

void media_ui_close_type(int app_type)
{
    int idx = index_for_app_type(app_type);

    if (media_inited && idx >= 0 && mw[idx].win)
        media_close(&mw[idx]);
}

int media_ui_visible_count(void)
{
    int i, n = 0;

    if (!media_inited)
        return 0;
    for (i = 0; i < MEDIA_N; i++)
        if (mw[i].win && mw[i].visible)
            n++;
    return n;
}

int media_ui_hide_for_desktop(void)
{
    int i, mask = 0;

    if (!media_inited)
        return 0;
    for (i = 0; i < MEDIA_N; i++) {
        if (mw[i].win && mw[i].visible) {
            mask |= 1 << i;
            media_hide(&mw[i]);
        }
    }
    return mask;
}

void media_ui_restore_for_desktop(int mask)
{
    int i;

    if (!media_inited)
        return;
    for (i = 0; i < MEDIA_N; i++)
        if ((mask & (1 << i)) && mw[i].win)
            media_show(&mw[i]);
}

int media_ui_poll_fd(void)
{
    if (!media_inited || play_owner < 0)
        return -1;
    return xenus_media_poll_fd();
}

int media_ui_timeout_ms(void)
{
    if (!media_inited || play_owner < 0)
        return -1;
    return xenus_media_timeout_ms();
}

void media_ui_tick(void)
{
    media_tick();
}

void media_ui_cleanup(void)
{
    int i;

    if (!media_inited)
        return;
    if (play_owner >= 0) {
        xenus_media_play_stop();
        play_owner = -1;
    }
    for (i = 0; i < MEDIA_N; i++) {
        if (mw[i].win)
            media_destroy(&mw[i]);
    }
    media_inited = 0;
}
