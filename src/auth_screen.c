/*
 * XENUS authentication screen - Liquid Glass.
 *
 * A dark, translucent glass panel over a softly blurred copy of the root
 * wallpaper, with gold hairlines, a profile identity block and a password
 * field with an explicit show/hide control.  Everything is drawn with plain
 * Xlib; no compositor, toolkit or image library is required.
 *
 * The screen is presentation only: every credential decision still goes
 * through xenus_auth_verify() / xenus_auth_retry_after_ms() in the core.
 */
#include <xenus/ucore.h>
#include "xenus.h"
#include "auth_screen.h"

#include <X11/keysym.h>
#include <X11/Xutil.h>

#include <ctype.h>
#include <errno.h>
#include <fcntl.h>
#include <pwd.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

#define AUTH_INPUT_MAX 256
#define AVATAR_SRC 96
#define AVATAR_SRC_MAX 4096
#define PROFILE_MAX 128

#define C_TEXT      0xf4f6fbUL
#define C_MUTED     0x9aa3b4UL
#define C_GOLD      0xd8b56aUL
#define C_GOLD_DEEP 0xa9822fUL
#define C_ERROR     0xff7b72UL
#define C_OK        0x7bd88fUL
#define C_GLASS     0x0d1119UL
#define C_FIELD     0x080b12UL

typedef struct {
    int px, py, pw, ph, pr;
    int avatar_cx, avatar_cy, avatar_r;
    int name_y, subtitle_y;
    int field_x, field_y, field_w, field_h;
    int toggle_x, toggle_y, toggle_w, toggle_h;
    int button_x, button_y, button_w, button_h;
    int message_y, footer_y;
} AuthLayout;

static Window auth_window;
static GC auth_gc;
static int active;
static int keyboard_grabbed;
static int pointer_grabbed;

static char password[AUTH_INPUT_MAX];
static size_t password_len;
static int show_password;

static char message[192] = "Enter your password to continue";
static int message_kind;                  /* 0 neutral, 1 error, 2 success */
static int cooldown_message;

static uint64_t opened_ms;
static uint64_t shake_ms;
static uint64_t message_ms;

static int hover_field, hover_toggle, hover_button;
static int anim_field, anim_toggle, anim_button;

static Pixmap backdrop_pm;
static Pixmap glass_pm;
static Pixmap panel_mask;
static Pixmap avatar_pm;
static Pixmap avatar_mask;

static int have_photo;
static uint32_t avatar_src[AVATAR_SRC * AVATAR_SRC];
static char display_name[PROFILE_MAX] = "XENUS User";
static unsigned long backdrop_avg = 0x10151eUL;

static int glass_x, glass_y, glass_w, glass_h;

/* ------------------------------------------------------------- utilities -- */

static void secure_wipe(void *ptr, size_t len)
{
    volatile unsigned char *p = (volatile unsigned char *)ptr;

    while (len--)
        *p++ = 0;
}

static uint64_t auth_now_ms(void)
{
    struct timespec ts;

    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0)
        return (uint64_t)time(NULL) * 1000ULL;

    return (uint64_t)ts.tv_sec * 1000ULL + (uint64_t)ts.tv_nsec / 1000000ULL;
}

static int clamp_int(int v, int lo, int hi)
{
    return v < lo ? lo : (v > hi ? hi : v);
}

static unsigned long blend(unsigned long a, unsigned long b, int pct)
{
    int r1 = (int)((a >> 16) & 0xff), g1 = (int)((a >> 8) & 0xff);
    int b1 = (int)(a & 0xff);
    int r2 = (int)((b >> 16) & 0xff), g2 = (int)((b >> 8) & 0xff);
    int b2 = (int)(b & 0xff);

    pct = clamp_int(pct, 0, 100);
    return (unsigned long)((r1 * (100 - pct) + r2 * pct) / 100) << 16 |
           (unsigned long)((g1 * (100 - pct) + g2 * pct) / 100) << 8 |
           (unsigned long)((b1 * (100 - pct) + b2 * pct) / 100);
}

static void set_fg(unsigned long color)
{
    XSetForeground(sc.dpy, auth_gc, color);
}

static void round_fill(Drawable d, int x, int y, int w, int h, int r,
                       unsigned long color)
{
    if (w <= 0 || h <= 0)
        return;

    r = clamp_int(r, 1, (w < h ? w : h) / 2);

    set_fg(color);
    XFillRectangle(sc.dpy, d, auth_gc, x + r, y,
                   (unsigned)(w - 2 * r), (unsigned)h);
    XFillRectangle(sc.dpy, d, auth_gc, x, y + r,
                   (unsigned)w, (unsigned)(h - 2 * r));
    XFillArc(sc.dpy, d, auth_gc, x, y,
             (unsigned)(2 * r), (unsigned)(2 * r), 0, 360 * 64);
    XFillArc(sc.dpy, d, auth_gc, x + w - 2 * r, y,
             (unsigned)(2 * r), (unsigned)(2 * r), 0, 360 * 64);
    XFillArc(sc.dpy, d, auth_gc, x, y + h - 2 * r,
             (unsigned)(2 * r), (unsigned)(2 * r), 0, 360 * 64);
    XFillArc(sc.dpy, d, auth_gc, x + w - 2 * r, y + h - 2 * r,
             (unsigned)(2 * r), (unsigned)(2 * r), 0, 360 * 64);
}

static void round_outline(Drawable d, int x, int y, int w, int h, int r,
                          unsigned long color)
{
    if (w <= 0 || h <= 0)
        return;

    r = clamp_int(r, 1, (w < h ? w : h) / 2);
    set_fg(color);

    XDrawLine(sc.dpy, d, auth_gc, x + r, y, x + w - r - 1, y);
    XDrawLine(sc.dpy, d, auth_gc, x + r, y + h - 1,
              x + w - r - 1, y + h - 1);
    XDrawLine(sc.dpy, d, auth_gc, x, y + r, x, y + h - r - 1);
    XDrawLine(sc.dpy, d, auth_gc, x + w - 1, y + r,
              x + w - 1, y + h - r - 1);

    XDrawArc(sc.dpy, d, auth_gc, x, y,
             (unsigned)(2 * r), (unsigned)(2 * r), 90 * 64, 90 * 64);
    XDrawArc(sc.dpy, d, auth_gc, x + w - 2 * r, y,
             (unsigned)(2 * r), (unsigned)(2 * r), 0, 90 * 64);
    XDrawArc(sc.dpy, d, auth_gc, x, y + h - 2 * r,
             (unsigned)(2 * r), (unsigned)(2 * r), 180 * 64, 90 * 64);
    XDrawArc(sc.dpy, d, auth_gc, x + w - 2 * r, y + h - 2 * r,
             (unsigned)(2 * r), (unsigned)(2 * r), 270 * 64, 90 * 64);
}

static int text_w(XFontStruct *font, const char *text)
{
    if (!font || !text)
        return 0;
    return XTextWidth(font, text, (int)strlen(text));
}

static void text_center(Drawable d, XFontStruct *font, int cx, int baseline,
                        unsigned long color, const char *text)
{
    if (!font || !text)
        return;

    set_fg(color);
    XSetFont(sc.dpy, auth_gc, font->fid);
    XDrawString(sc.dpy, d, auth_gc, cx - text_w(font, text) / 2,
                baseline, text, (int)strlen(text));
}

static void text_left(Drawable d, XFontStruct *font, int x, int baseline,
                      unsigned long color, const char *text)
{
    if (!font || !text)
        return;

    set_fg(color);
    XSetFont(sc.dpy, auth_gc, font->fid);
    XDrawString(sc.dpy, d, auth_gc, x, baseline, text, (int)strlen(text));
}

static void fit_text_font(char *dst, size_t size, const char *src,
                          XFontStruct *font, int max_w)
{
    size_t n = 0;

    if (!dst || size == 0)
        return;

    if (!src || !font) {
        dst[0] = '\0';
        return;
    }

    while (src[n] && n + 1 < size) {
        dst[n] = src[n];
        dst[n + 1] = '\0';
        if (XTextWidth(font, dst, (int)(n + 1)) > max_w)
            break;
        n++;
    }

    dst[n] = '\0';
}

static void fit_message(char *dst, size_t size, const char *src, int max_w)
{
    fit_text_font(dst, size, src, sc.font, max_w);
}

/* ---------------------------------------------------------------- layout -- */

static void auth_layout(AuthLayout *l)
{
    int pw, ph, pad, r, ar;

    memset(l, 0, sizeof(*l));

    pw = sc.sw - 56;
    if (pw > 420) pw = 420;
    if (pw < 300) pw = sc.sw - 24;
    if (pw < 220) pw = sc.sw - 8;

    ph = sc.sh - 80;
    if (ph > 540) ph = 540;
    if (ph < 400) ph = sc.sh - 32;
    if (ph < 340) ph = sc.sh - 12;

    l->pw = pw;
    l->ph = ph;
    l->px = (sc.sw - pw) / 2;
    l->py = (sc.sh - ph) / 2;
    r = pw < 320 ? 22 : 28;
    l->pr = r;

    pad = pw < 320 ? 24 : 34;
    if (pad * 2 > pw - 80)
        pad = 24;
    ar = ph >= 480 ? 48 : (ph >= 410 ? 40 : 32);

    l->avatar_cx = sc.sw / 2;
    l->avatar_cy = l->py + 42 + ar;
    l->avatar_r = ar;

    l->name_y = l->avatar_cy + ar + 34;
    l->subtitle_y = l->name_y + 24;

    l->field_x = l->px + pad;
    l->field_y = l->subtitle_y + 34;
    l->field_w = pw - 2 * pad;
    l->field_h = 50;

    l->toggle_w = 40;
    l->toggle_h = 38;
    l->toggle_x = l->field_x + l->field_w - l->toggle_w - 6;
    l->toggle_y = l->field_y + (l->field_h - l->toggle_h) / 2;

    l->button_x = l->field_x;
    l->button_y = l->field_y + 70;
    l->button_w = l->field_w;
    l->button_h = 48;

    l->message_y = l->button_y + l->button_h + 28;
    l->footer_y = l->py + ph - 22;
}

static void shift_layout(AuthLayout *l, int dy)
{
    l->py += dy;
    l->avatar_cy += dy;
    l->name_y += dy;
    l->subtitle_y += dy;
    l->field_y += dy;
    l->toggle_y += dy;
    l->button_y += dy;
    l->message_y += dy;
    l->footer_y += dy;
}

/* ---------------------------------------------------------------- masks -- */

static Pixmap make_round_mask(int w, int h, int r)
{
    Pixmap pm;
    GC gc;

    if (w <= 0 || h <= 0)
        return None;

    pm = XCreatePixmap(sc.dpy, auth_window, (unsigned)w, (unsigned)h, 1);
    if (pm == None)
        return None;

    gc = XCreateGC(sc.dpy, pm, 0, NULL);
    if (!gc) {
        XFreePixmap(sc.dpy, pm);
        return None;
    }

    XSetForeground(sc.dpy, gc, 0);
    XFillRectangle(sc.dpy, pm, gc, 0, 0, (unsigned)w, (unsigned)h);

    r = clamp_int(r, 1, (w < h ? w : h) / 2);
    XSetForeground(sc.dpy, gc, 1);
    XFillRectangle(sc.dpy, pm, gc, r, 0,
                   (unsigned)(w - 2 * r), (unsigned)h);
    XFillRectangle(sc.dpy, pm, gc, 0, r,
                   (unsigned)w, (unsigned)(h - 2 * r));
    XFillArc(sc.dpy, pm, gc, 0, 0,
             (unsigned)(2 * r), (unsigned)(2 * r), 0, 360 * 64);
    XFillArc(sc.dpy, pm, gc, w - 2 * r, 0,
             (unsigned)(2 * r), (unsigned)(2 * r), 0, 360 * 64);
    XFillArc(sc.dpy, pm, gc, 0, h - 2 * r,
             (unsigned)(2 * r), (unsigned)(2 * r), 0, 360 * 64);
    XFillArc(sc.dpy, pm, gc, w - 2 * r, h - 2 * r,
             (unsigned)(2 * r), (unsigned)(2 * r), 0, 360 * 64);

    XFreeGC(sc.dpy, gc);
    return pm;
}

static Pixmap make_circle_mask(int diameter)
{
    Pixmap pm;
    GC gc;

    pm = XCreatePixmap(sc.dpy, auth_window,
                       (unsigned)diameter, (unsigned)diameter, 1);
    if (pm == None)
        return None;

    gc = XCreateGC(sc.dpy, pm, 0, NULL);
    if (!gc) {
        XFreePixmap(sc.dpy, pm);
        return None;
    }

    XSetForeground(sc.dpy, gc, 0);
    XFillRectangle(sc.dpy, pm, gc, 0, 0,
                   (unsigned)diameter, (unsigned)diameter);
    XSetForeground(sc.dpy, gc, 1);
    XFillArc(sc.dpy, pm, gc, 0, 0,
             (unsigned)diameter, (unsigned)diameter, 0, 360 * 64);
    XFreeGC(sc.dpy, gc);
    return pm;
}

/* ------------------------------------------------------------- backdrop -- */

static void blur_rgb(uint32_t *px, int w, int h)
{
    uint32_t *tmp;
    int pass, y, x;

    tmp = malloc((size_t)w * (size_t)h * sizeof(uint32_t));
    if (!tmp)
        return;

    for (pass = 0; pass < 2; pass++) {
        for (y = 0; y < h; y++) {
            for (x = 0; x < w; x++) {
                int rr = 0, gg = 0, bb = 0, cnt = 0;
                int yy, xx;

                for (yy = y - 1; yy <= y + 1; yy++) {
                    if (yy < 0 || yy >= h)
                        continue;
                    for (xx = x - 1; xx <= x + 1; xx++) {
                        uint32_t p;

                        if (xx < 0 || xx >= w)
                            continue;
                        p = px[yy * w + xx];
                        rr += (int)((p >> 16) & 0xff);
                        gg += (int)((p >> 8) & 0xff);
                        bb += (int)(p & 0xff);
                        cnt++;
                    }
                }

                tmp[y * w + x] =
                    (uint32_t)((rr / cnt) << 16 |
                               (gg / cnt) << 8 |
                               (bb / cnt));
            }
        }
        memcpy(px, tmp, (size_t)w * (size_t)h * sizeof(uint32_t));
    }

    free(tmp);
}

static void fill_generated_grid(uint32_t *grid, int gw, int gh,
                                unsigned long top, unsigned long bottom)
{
    int x, y;

    for (y = 0; y < gh; y++) {
        int pct = gh > 1 ? y * 100 / (gh - 1) : 0;
        unsigned long row = blend(top, bottom, pct);

        for (x = 0; x < gw; x++)
            grid[y * gw + x] = (uint32_t)row;
    }

    /* Two soft bokeh pools keep the fallback from looking flat. */
    {
        static const struct {
            int cx, cy, rad, strength;
            unsigned long colour;
        } glows[] = {
            { 78, 20, 34, 26, 0x3d6f9eUL },
            { 24, 82, 30, 20, 0x6b4f9aUL },
            { 50, 50, 44, 12, 0x8a6a32UL }
        };
        unsigned int gi;

        for (gi = 0; gi < sizeof(glows) / sizeof(glows[0]); gi++) {
            int cx = gw * glows[gi].cx / 100;
            int cy = gh * glows[gi].cy / 100;

            for (y = 0; y < gh; y++) {
                for (x = 0; x < gw; x++) {
                    int dx = x - cx, dy = y - cy;
                    int d2 = dx * dx + dy * dy;
                    int rad2 = glows[gi].rad * glows[gi].rad;
                    int pct;

                    if (d2 >= rad2)
                        continue;
                    pct = glows[gi].strength *
                          (rad2 - d2) / rad2;
                    grid[y * gw + x] = (uint32_t)blend(
                        grid[y * gw + x], glows[gi].colour, pct);
                }
            }
        }
    }
}

static void build_backdrop(void)
{
    int gw, gh, block, x, y;
    uint32_t *grid;
    XImage *root = NULL;
    Pixmap pm;
    GC gc;
    long sr = 0, sg = 0, sb = 0, samples = 0;

    block = sc.sw > 0 ? (sc.sw + 127) / 128 : 8;
    if (block < 4)
        block = 4;
    gw = (sc.sw + block - 1) / block;
    gh = (sc.sh + block - 1) / block;
    if (gw < 1 || gh < 1)
        return;

    grid = malloc((size_t)gw * (size_t)gh * sizeof(uint32_t));
    if (!grid)
        return;

    root = XGetImage(sc.dpy, sc.root, 0, 0,
                     (unsigned)sc.sw, (unsigned)sc.sh,
                     AllPlanes, ZPixmap);

    if (root) {
        for (y = 0; y < gh; y++) {
            int sy = y * block + block / 2;

            if (sy >= sc.sh)
                sy = sc.sh - 1;
            for (x = 0; x < gw; x++) {
                int sx = x * block + block / 2;

                if (sx >= sc.sw)
                    sx = sc.sw - 1;
                grid[y * gw + x] = (uint32_t)XGetPixel(root, sx, sy);
            }
        }
        XDestroyImage(root);
        blur_rgb(grid, gw, gh);
    } else {
        fill_generated_grid(grid, gw, gh,
                            cfg.col_wallpaper_top,
                            cfg.col_wallpaper_bottom);
    }

    /* Darken, add a gentle vignette and a faint gold wash near the centre. */
    for (y = 0; y < gh; y++) {
        for (x = 0; x < gw; x++) {
            unsigned long c = grid[y * gw + x];
            int dx = (2 * x - gw) * 100 / (gw > 1 ? gw : 1);
            int dy = (2 * y - gh) * 100 / (gh > 1 ? gh : 1);
            int vig = (dx * dx + dy * dy) / 260;

            c = blend(c, 0x060810UL, 54);
            c = blend(c, 0x000000UL, clamp_int(vig, 0, 40));
            grid[y * gw + x] = (uint32_t)c;

            sr += (long)((c >> 16) & 0xff);
            sg += (long)((c >> 8) & 0xff);
            sb += (long)(c & 0xff);
            samples++;
        }
    }

    if (samples > 0) {
        backdrop_avg = (unsigned long)(sr / samples) << 16 |
                       (unsigned long)(sg / samples) << 8 |
                       (unsigned long)(sb / samples);
    }

    pm = XCreatePixmap(sc.dpy, auth_window,
                       (unsigned)sc.sw, (unsigned)sc.sh,
                       (unsigned)sc.depth);
    if (pm == None) {
        free(grid);
        return;
    }

    gc = XCreateGC(sc.dpy, pm, 0, NULL);
    if (!gc) {
        XFreePixmap(sc.dpy, pm);
        free(grid);
        return;
    }

    for (y = 0; y < gh; y++) {
        int y0 = y * block;
        int y1 = y0 + block;

        if (y1 > sc.sh)
            y1 = sc.sh;
        for (x = 0; x < gw; x++) {
            int x0 = x * block;
            int x1 = x0 + block;

            if (x1 > sc.sw)
                x1 = sc.sw;
            XSetForeground(sc.dpy, gc, grid[y * gw + x]);
            XFillRectangle(sc.dpy, pm, gc, x0, y0,
                           (unsigned)(x1 - x0), (unsigned)(y1 - y0));
        }
    }

    XFreeGC(sc.dpy, gc);
    free(grid);
    backdrop_pm = pm;
}

static void build_glass(const AuthLayout *l)
{
    XImage *src = NULL;
    XImage *dst;
    GC gc = auth_gc;
    int x, y, half;

    if (!backdrop_pm || l->pw <= 0 || l->ph <= 0)
        return;

    glass_x = l->px;
    glass_y = l->py;
    glass_w = l->pw;
    glass_h = l->ph;

    glass_pm = XCreatePixmap(sc.dpy, auth_window,
                             (unsigned)l->pw, (unsigned)l->ph,
                             (unsigned)sc.depth);
    if (glass_pm == None)
        return;

    if (backdrop_pm != None) {
        src = XGetImage(sc.dpy, backdrop_pm, l->px, l->py,
                        (unsigned)l->pw, (unsigned)l->ph,
                        AllPlanes, ZPixmap);
    }

    dst = XCreateImage(sc.dpy, DefaultVisual(sc.dpy, sc.screen),
                       (unsigned)sc.depth, ZPixmap, 0, NULL,
                       (unsigned)l->pw, (unsigned)l->ph, 32, 0);
    if (!dst) {
        if (src)
            XDestroyImage(src);
        return;
    }

    dst->data = calloc((size_t)dst->bytes_per_line * (size_t)l->ph, 1);
    if (!dst->data) {
        XDestroyImage(dst);
        if (src)
            XDestroyImage(src);
        return;
    }

    half = l->ph / 2;
    for (y = 0; y < l->ph; y++) {
        for (x = 0; x < l->pw; x++) {
            unsigned long c = src ? (unsigned long)XGetPixel(src, x, y)
                                  : backdrop_avg;

            c = blend(c, C_GLASS, 60);
            if (y < half) {
                c = blend(c, 0x2b3550,
                          (half - y) * 11 / (half > 0 ? half : 1));
            } else {
                c = blend(c, 0x04060b,
                          (y - half) * 9 /
                          (l->ph - half > 0 ? l->ph - half : 1));
            }
            XPutPixel(dst, x, y, c);
        }
    }

    XPutImage(sc.dpy, glass_pm, gc, dst, 0, 0, 0, 0,
              (unsigned)l->pw, (unsigned)l->ph);
    XDestroyImage(dst);
    if (src)
        XDestroyImage(src);

    /* A broad, very soft diagonal reflection, clipped to the panel. */
    if (panel_mask != None) {
        XSetClipMask(sc.dpy, gc, panel_mask);
        XSetClipOrigin(sc.dpy, gc, 0, 0);
        for (y = 0; y < 5; y++) {
            unsigned long c = blend(C_TEXT, C_GLASS, 92 - y * 2);
            int xx = -l->ph / 2 + y * 26;

            set_fg(c);
            XFillRectangle(sc.dpy, glass_pm, gc,
                           xx, 0,
                           (unsigned)(l->pw / 5),
                           (unsigned)l->ph);
        }
        XSetClipMask(sc.dpy, gc, None);
    }
}

/* --------------------------------------------------------------- profile -- */

static void sanitize_name(const char *src, char *dst, size_t size)
{
    size_t n = 0;

    if (!dst || size == 0)
        return;

    if (!src)
        src = "";

    while (*src && n + 1 < size) {
        unsigned char c = (unsigned char)*src++;

        if (c < 32 || c > 126)
            continue;
        dst[n++] = (char)c;
    }
    dst[n] = '\0';

    while (n > 0 && isspace((unsigned char)dst[n - 1]))
        dst[--n] = '\0';

    if (n == 0) {
        const char *fallback = "XENUS User";

        while (*fallback && n + 1 < size)
            dst[n++] = *fallback++;
        dst[n] = '\0';
    }
}

static void default_identity(void)
{
    struct passwd *pw = getpwuid(getuid());
    const char *name = NULL;

    if (pw) {
        if (pw->pw_gecos && pw->pw_gecos[0]) {
            static char gecos[PROFILE_MAX];
            const char *comma = strchr(pw->pw_gecos, ',');
            size_t len = comma ? (size_t)(comma - pw->pw_gecos)
                               : strlen(pw->pw_gecos);

            if (len >= sizeof(gecos))
                len = sizeof(gecos) - 1;
            memcpy(gecos, pw->pw_gecos, len);
            gecos[len] = '\0';
            name = gecos;
        } else {
            name = pw->pw_name;
        }
    }

    sanitize_name(name, display_name, sizeof(display_name));
}

static void trim_value(char *s)
{
    char *start = s;
    size_t len;

    while (*start && isspace((unsigned char)*start))
        start++;
    if (start != s)
        memmove(s, start, strlen(start) + 1);

    len = strlen(s);
    while (len > 0 && isspace((unsigned char)s[len - 1]))
        s[--len] = '\0';
}

static int load_ppm(const char *path)
{
    FILE *f;
    char tok[32];
    int w, h, maxv, c, x, y;
    unsigned char *raw = NULL;
    int rc = -1;

    f = fopen(path, "rb");
    if (!f)
        return -1;

#define PPM_TOKEN(dst, cap)                                                   \
    do {                                                                      \
        int ch;                                                               \
        size_t ti = 0;                                                        \
        for (;;) {                                                            \
            ch = fgetc(f);                                                    \
            if (ch == '#') {                                                  \
                while (ch != '\n' && ch != EOF)                               \
                    ch = fgetc(f);                                            \
                continue;                                                     \
            }                                                                 \
            if (ch == EOF || !isspace((unsigned char)ch))                     \
                break;                                                        \
        }                                                                     \
        while (ch != EOF && !isspace((unsigned char)ch) &&                    \
               ti + 1 < (cap)) {                                              \
            (dst)[ti++] = (char)ch;                                           \
            ch = fgetc(f);                                                    \
        }                                                                     \
        (dst)[ti] = '\0';                                                     \
        if (ch == EOF && ti == 0)                                             \
            goto out;                                                         \
    } while (0)

    PPM_TOKEN(tok, sizeof(tok));
    if (strcmp(tok, "P6") != 0)
        goto out;

    PPM_TOKEN(tok, sizeof(tok));
    w = atoi(tok);
    PPM_TOKEN(tok, sizeof(tok));
    h = atoi(tok);
    PPM_TOKEN(tok, sizeof(tok));
    maxv = atoi(tok);

    if (w <= 0 || h <= 0 || w > AVATAR_SRC_MAX || h > AVATAR_SRC_MAX ||
        (long long)w * h > 16000000LL || maxv <= 0 || maxv > 255)
        goto out;

    c = fgetc(f);
    if (c == EOF)
        goto out;

    raw = malloc((size_t)w * (size_t)h * 3);
    if (!raw)
        goto out;
    if (fread(raw, 3, (size_t)w * (size_t)h, f) !=
        (size_t)w * (size_t)h)
        goto out;

    for (y = 0; y < AVATAR_SRC; y++) {
        int sy = y * h / AVATAR_SRC;
        for (x = 0; x < AVATAR_SRC; x++) {
            int sx = x * w / AVATAR_SRC;
            unsigned char *p = raw + ((size_t)sy * (size_t)w +
                                      (size_t)sx) * 3;
            int r = p[0] * 255 / maxv;
            int g = p[1] * 255 / maxv;
            int b = p[2] * 255 / maxv;

            avatar_src[y * AVATAR_SRC + x] =
                (uint32_t)r << 16 | (uint32_t)g << 8 | (uint32_t)b;
        }
    }
    rc = 0;

#undef PPM_TOKEN

out:
    if (raw)
        free(raw);
    fclose(f);
    return rc;
}

static uint16_t le16(const unsigned char *p)
{
    return (uint16_t)(p[0] | ((uint16_t)p[1] << 8));
}

static uint32_t le32(const unsigned char *p)
{
    return (uint32_t)p[0] | ((uint32_t)p[1] << 8) |
           ((uint32_t)p[2] << 16) | ((uint32_t)p[3] << 24);
}

static int load_bmp(const char *path)
{
    FILE *f;
    struct stat st;
    unsigned char hdr[54];
    unsigned char *raw = NULL;
    int w, h, rows, bpp, x, y;
    uint32_t off, dib, comp;
    size_t stride, need;
    int topdown, rc = -1;

    f = fopen(path, "rb");
    if (!f)
        return -1;

    if (fstat(fileno(f), &st) != 0 || !S_ISREG(st.st_mode) ||
        st.st_size < 54 || st.st_size > 64 * 1024 * 1024)
        goto out;

    if (fread(hdr, 1, sizeof(hdr), f) != sizeof(hdr))
        goto out;
    if (hdr[0] != 'B' || hdr[1] != 'M')
        goto out;

    off = le32(hdr + 10);
    dib = le32(hdr + 14);
    w = (int)le32(hdr + 18);
    h = (int)le32(hdr + 22);
    bpp = (int)le16(hdr + 28);
    comp = le32(hdr + 30);

    if (dib < 40 || w <= 0 || w > AVATAR_SRC_MAX ||
        (bpp != 24 && bpp != 32) || comp != 0 || h == 0 ||
        h < -AVATAR_SRC_MAX || h > AVATAR_SRC_MAX)
        goto out;

    topdown = h < 0;
    rows = h < 0 ? -h : h;
    if ((long long)w * rows > 16000000LL)
        goto out;

    stride = ((size_t)w * (size_t)bpp + 31) / 32 * 4;
    need = (size_t)rows * stride;
    if (off < 54 || (off_t)(off + need) > st.st_size)
        goto out;

    raw = malloc(need);
    if (!raw)
        goto out;
    if (fseek(f, (long)off, SEEK_SET) != 0)
        goto out;
    if (fread(raw, 1, need, f) != need)
        goto out;

    for (y = 0; y < AVATAR_SRC; y++) {
        int sy = y * rows / AVATAR_SRC;
        int src_row = topdown ? sy : rows - 1 - sy;
        for (x = 0; x < AVATAR_SRC; x++) {
            int sx = x * w / AVATAR_SRC;
            unsigned char *p = raw + (size_t)src_row * stride +
                               (size_t)sx * (size_t)(bpp / 8);

            avatar_src[y * AVATAR_SRC + x] =
                (uint32_t)p[2] << 16 | (uint32_t)p[1] << 8 |
                (uint32_t)p[0];
        }
    }
    rc = 0;

out:
    if (raw)
        free(raw);
    fclose(f);
    return rc;
}

static int load_xbm(const char *path)
{
    unsigned char *bits = NULL;
    unsigned int uw = 0, uh = 0;
    int hx = 0, hy = 0;
    int w, h, x, y, bytes;

    if (XReadBitmapFileData(path, &uw, &uh, &bits, &hx, &hy) !=
        BitmapSuccess)
        return -1;

    if (uw == 0 || uh == 0 || uw > AVATAR_SRC_MAX ||
        uh > AVATAR_SRC_MAX) {
        if (bits)
            XFree(bits);
        return -1;
    }

    w = (int)uw;
    h = (int)uh;
    bytes = (w + 7) / 8;
    for (y = 0; y < AVATAR_SRC; y++) {
        int sy = y * h / AVATAR_SRC;
        for (x = 0; x < AVATAR_SRC; x++) {
            int sx = x * w / AVATAR_SRC;
            int on = bits[(size_t)sy * (size_t)bytes +
                          (size_t)(sx / 8)] &
                     (1 << (sx % 8));

            avatar_src[y * AVATAR_SRC + x] =
                on ? 0xe4e9f2UL : 0x161b26UL;
        }
    }

    XFree(bits);
    (void)hx;
    (void)hy;
    return 0;
}

static int load_photo(const char *path)
{
    unsigned char sig[2];
    FILE *f;
    int rc = -1;

    if (!path || !*path)
        return -1;

    f = fopen(path, "rb");
    if (!f)
        return -1;
    if (fread(sig, 1, 2, f) != 2) {
        fclose(f);
        return -1;
    }
    fclose(f);

    if (sig[0] == 'P' && sig[1] == '6')
        rc = load_ppm(path);
    else if (sig[0] == 'B' && sig[1] == 'M')
        rc = load_bmp(path);
    else
        rc = load_xbm(path);

    if (rc == 0)
        have_photo = 1;
    return rc;
}

static void load_profile(void)
{
    const char *home = getenv("HOME");
    char profile[520];
    char avatar[520] = "";
    char name[PROFILE_MAX] = "";
    FILE *f;

    default_identity();

    if (!home || !*home)
        return;

    snprintf(profile, sizeof(profile), "%s/.config/xenus/profile", home);
    f = fopen(profile, "r");
    if (f) {
        char line[512];

        while (fgets(line, sizeof(line), f)) {
            char *v;

            line[strcspn(line, "\r\n")] = '\0';
            if (strncmp(line, "display_name=", 13) == 0) {
                size_t n;

                v = line + 13;
                trim_value(v);
                n = strlen(v);
                if (n >= sizeof(name))
                    n = sizeof(name) - 1;
                memcpy(name, v, n);
                name[n] = '\0';
            } else if (strncmp(line, "avatar=", 7) == 0) {
                v = line + 7;
                trim_value(v);
                snprintf(avatar, sizeof(avatar), "%s", v);
            }
        }
        fclose(f);
    }

    if (name[0])
        sanitize_name(name, display_name, sizeof(display_name));

    if (avatar[0]) {
        char resolved[600];

        if (avatar[0] == '~' && avatar[1] == '/')
            snprintf(resolved, sizeof(resolved), "%s/%s",
                     home, avatar + 2);
        else if (avatar[0] == '/')
            snprintf(resolved, sizeof(resolved), "%s", avatar);
        else
            snprintf(resolved, sizeof(resolved), "%s/.config/xenus/%s",
                     home, avatar);

        if (load_photo(resolved) == 0)
            return;
    }

    {
        static const char *const candidates[] = {
            "avatar.ppm", "avatar.bmp", "avatar.xbm"
        };
        unsigned int i;

        for (i = 0; i < sizeof(candidates) / sizeof(candidates[0]); i++) {
            char path[600];

            snprintf(path, sizeof(path), "%s/.config/xenus/%s", home,
                     candidates[i]);
            if (load_photo(path) == 0)
                return;
        }
    }

    {
        char face[520];

        snprintf(face, sizeof(face), "%s/.face", home);
        (void)load_photo(face);
    }
}

/* --------------------------------------------------------------- avatar -- */

static void build_avatar_mask(const AuthLayout *l)
{
    avatar_mask = make_circle_mask(l->avatar_r * 2);
}

static void build_avatar_pixmap(const AuthLayout *l)
{
    int size = l->avatar_r * 2;
    XImage *img;
    int x, y;

    if (!have_photo || size <= 0)
        return;

    avatar_pm = XCreatePixmap(sc.dpy, auth_window,
                              (unsigned)size, (unsigned)size,
                              (unsigned)sc.depth);
    if (avatar_pm == None)
        return;

    img = XCreateImage(sc.dpy, DefaultVisual(sc.dpy, sc.screen),
                       (unsigned)sc.depth, ZPixmap, 0, NULL,
                       (unsigned)size, (unsigned)size, 32, 0);
    if (!img) {
        XFreePixmap(sc.dpy, avatar_pm);
        avatar_pm = None;
        return;
    }

    img->data = calloc((size_t)img->bytes_per_line * (size_t)size, 1);
    if (!img->data) {
        XDestroyImage(img);
        XFreePixmap(sc.dpy, avatar_pm);
        avatar_pm = None;
        return;
    }

    for (y = 0; y < size; y++) {
        int sy = y * AVATAR_SRC / size;
        for (x = 0; x < size; x++) {
            int sx = x * AVATAR_SRC / size;

            XPutPixel(img, x, y, avatar_src[sy * AVATAR_SRC + sx]);
        }
    }

    XPutImage(sc.dpy, avatar_pm, auth_gc, img, 0, 0, 0, 0,
              (unsigned)size, (unsigned)size);
    XDestroyImage(img);
}

static void draw_avatar_generic(const AuthLayout *l)
{
    int x = l->avatar_cx - l->avatar_r;
    int y = l->avatar_cy - l->avatar_r;
    int size = l->avatar_r * 2;
    int row;

    if (avatar_mask != None) {
        XSetClipMask(sc.dpy, auth_gc, avatar_mask);
        XSetClipOrigin(sc.dpy, auth_gc, x, y);
    }

    for (row = 0; row < size; row++) {
        int pct = row * 100 / (size > 1 ? size - 1 : 1);
        unsigned long c = blend(0x2a3450, 0x111722, pct);

        set_fg(c);
        XDrawLine(sc.dpy, auth_window, auth_gc, x, y + row,
                  x + size - 1, y + row);
    }

    /* Contact-style head and shoulders. */
    set_fg(0xcfd8e8UL);
    XFillArc(sc.dpy, auth_window, auth_gc,
             l->avatar_cx - l->avatar_r * 34 / 100,
             l->avatar_cy - l->avatar_r * 48 / 100,
             (unsigned)(l->avatar_r * 68 / 100),
             (unsigned)(l->avatar_r * 68 / 100), 0, 360 * 64);
    XFillArc(sc.dpy, auth_window, auth_gc,
             l->avatar_cx - l->avatar_r * 80 / 100,
             l->avatar_cy + l->avatar_r * 8 / 100,
             (unsigned)(l->avatar_r * 160 / 100),
             (unsigned)(l->avatar_r * 120 / 100), 0, 360 * 64);

    XSetClipMask(sc.dpy, auth_gc, None);
}

static void draw_avatar(const AuthLayout *l, uint64_t now)
{
    int x = l->avatar_cx - l->avatar_r;
    int y = l->avatar_cy - l->avatar_r;
    int size = l->avatar_r * 2;
    unsigned long ring = blend(C_GOLD, 0xffffffUL, 10);
    int angle;

    if (have_photo && avatar_pm != None && avatar_mask != None) {
        XSetClipMask(sc.dpy, auth_gc, avatar_mask);
        XSetClipOrigin(sc.dpy, auth_gc, x, y);
        XCopyArea(sc.dpy, avatar_pm, auth_window, auth_gc,
                  0, 0, (unsigned)size, (unsigned)size,
                  x, y);
        XSetClipMask(sc.dpy, auth_gc, None);
    } else {
        draw_avatar_generic(l);
    }

    /* Gold ring with a slow specular arc while the panel is settling. */
    set_fg(blend(C_GOLD_DEEP, C_GOLD, 64));
    XDrawArc(sc.dpy, auth_window, auth_gc,
             x - 1, y - 1, (unsigned)(size + 2),
             (unsigned)(size + 2), 0, 360 * 64);
    set_fg(ring);
    angle = (int)((now - opened_ms) / 9) % 360;
    XDrawArc(sc.dpy, auth_window, auth_gc,
             x - 1, y - 1, (unsigned)(size + 2),
             (unsigned)(size + 2), angle * 64, 70 * 64);
}

/* ----------------------------------------------------------------- icons -- */

static void draw_lock_icon(int cx, int cy, unsigned long color)
{
    set_fg(color);
    XDrawArc(sc.dpy, auth_window, auth_gc,
             cx - 5, cy - 10, 10, 11, 0, 180 * 64);
    XDrawRectangle(sc.dpy, auth_window, auth_gc,
                   cx - 7, cy - 4, 14, 12);
    XDrawLine(sc.dpy, auth_window, auth_gc, cx, cy + 1, cx, cy + 4);
}

static void draw_eye_icon(int cx, int cy, int off, unsigned long color)
{
    set_fg(color);
    XDrawArc(sc.dpy, auth_window, auth_gc,
             cx - 9, cy - 5, 18, 11, 0, 360 * 64);
    XFillArc(sc.dpy, auth_window, auth_gc,
             cx - 3, cy - 3, 6, 6, 0, 360 * 64);

    if (off) {
        XDrawLine(sc.dpy, auth_window, auth_gc,
                  cx - 9, cy + 6, cx + 9, cy - 6);
    }
}

static void draw_chevron(int x, int cy, unsigned long color)
{
    set_fg(color);
    XDrawLine(sc.dpy, auth_window, auth_gc, x, cy - 4, x + 5, cy);
    XDrawLine(sc.dpy, auth_window, auth_gc, x + 5, cy, x, cy + 4);
}

/* -------------------------------------------------------------- animation -- */

static int intro_progress(uint64_t now)
{
    uint64_t elapsed = now - opened_ms;
    int p, inv;

    if (elapsed >= 560)
        return 100;

    p = (int)(elapsed * 100 / 560);
    inv = 100 - p;
    return 100 - inv * inv * inv / 10000;
}

static int shake_offset(uint64_t now)
{
    uint64_t elapsed;
    int amp, dir;

    if (!shake_ms)
        return 0;

    elapsed = now - shake_ms;
    if (elapsed >= 420)
        return 0;

    amp = 10 - (int)(elapsed * 10 / 420);
    dir = ((int)(elapsed / 34) % 2) ? 1 : -1;
    return amp * dir;
}

static void step_toward(int *value, int target)
{
    if (*value < target) {
        *value += 12;
        if (*value > target)
            *value = target;
    } else if (*value > target) {
        *value -= 12;
        if (*value < target)
            *value = target;
    }
}

static int auth_caret_on(uint64_t now)
{
    return ((now / 530) % 2) == 0;
}

static void set_message(int kind, const char *fmt, ...)
{
    va_list ap;

    va_start(ap, fmt);
    vsnprintf(message, sizeof(message), fmt, ap);
    va_end(ap);
    message_kind = kind;
    message_ms = auth_now_ms();
    cooldown_message = 0;
}

/* ------------------------------------------------------------------ draw -- */

static void draw_field(const AuthLayout *l)
{
    int radius = 13;
    int cy = l->field_y + l->field_h / 2;
    int text_x = l->field_x + 46;
    int text_max = l->toggle_x - text_x - 10;
    unsigned long edge, text_color, fill;
    char shown[AUTH_INPUT_MAX];
    size_t n = password_len;

    fill = blend(C_FIELD, 0x28324a, 10 + anim_field * 8 / 100);
    edge = anim_field > 0
         ? blend(C_GOLD_DEEP, C_GOLD, 50 + anim_field / 2)
         : blend(C_GLASS, 0xffffffUL, 18);

    round_fill(auth_window, l->field_x, l->field_y,
               l->field_w, l->field_h, radius, fill);
    round_outline(auth_window, l->field_x, l->field_y,
                  l->field_w, l->field_h, radius, edge);

    /* top inner sheen */
    set_fg(blend(fill, 0xffffffUL, 7));
    XDrawLine(sc.dpy, auth_window, auth_gc,
              l->field_x + radius, l->field_y + 1,
              l->field_x + l->field_w - radius - 1,
              l->field_y + 1);

    draw_lock_icon(l->field_x + 24, cy,
                   n ? blend(C_GOLD, C_TEXT, 40) : C_MUTED);

    if (n >= sizeof(shown))
        n = sizeof(shown) - 1;

    if (show_password) {
        memcpy(shown, password, n);
        shown[n] = '\0';
    } else {
        memset(shown, '*', n);
        shown[n] = '\0';
    }

    if (text_max < 20)
        text_max = 20;

    if (n == 0) {
        text_left(auth_window, sc.font, text_x,
                  l->field_y + (l->field_h + sc.font_ascent -
                                sc.font_descent) / 2,
                  C_MUTED, "Password");
    } else {
        char fitted[AUTH_INPUT_MAX];

        fit_text_font(fitted, sizeof(fitted), shown, sc.font, text_max);
        text_color = show_password ? C_TEXT : blend(C_TEXT, C_GOLD, 12);
        text_left(auth_window, sc.font, text_x,
                  l->field_y + (l->field_h + sc.font_ascent -
                                sc.font_descent) / 2,
                  text_color, fitted);

        if (auth_caret_on(auth_now_ms())) {
            int caret_x = text_x + text_w(sc.font, fitted) + 1;

            if (caret_x < l->toggle_x - 4) {
                set_fg(C_GOLD);
                XDrawLine(sc.dpy, auth_window, auth_gc,
                          caret_x, l->field_y + 14,
                          caret_x, l->field_y + l->field_h - 14);
            }
        }
    }

    if (anim_toggle > 0 || hover_toggle) {
        unsigned long hb = blend(fill, 0xffffffUL,
                                 6 + anim_toggle * 8 / 100);

        round_fill(auth_window, l->toggle_x, l->toggle_y,
                   l->toggle_w, l->toggle_h, 9, hb);
    }

    draw_eye_icon(l->toggle_x + l->toggle_w / 2,
                  cy, show_password,
                  hover_toggle ? C_GOLD : blend(C_MUTED, C_TEXT, 40));
}

static void draw_button(const AuthLayout *l)
{
    int radius = 13;
    unsigned long top, bottom;
    int cy = l->button_y + l->button_h / 2;
    const char *label = "Unlock";
    int label_w = text_w(sc.font_bold, label);
    int total = label_w + 18;
    int start = l->button_x + (l->button_w - total) / 2;

    top = blend(0xc9a24aUL, 0xe6c87aUL, 35 + anim_button * 55 / 100);
    bottom = blend(0x9e7729UL, 0xc39a45UL, 20 + anim_button * 55 / 100);

    /* Two-tone fill approximated with stacked rounded bands. */
    round_fill(auth_window, l->button_x, l->button_y,
               l->button_w, l->button_h, radius, top);
    round_fill(auth_window, l->button_x, l->button_y + l->button_h / 2,
               l->button_w, l->button_h / 2, radius, bottom);

    round_outline(auth_window, l->button_x, l->button_y,
                  l->button_w, l->button_h, radius,
                  blend(top, 0xffffffUL, 30));
    set_fg(blend(top, 0xffffffUL, 40));
    XDrawLine(sc.dpy, auth_window, auth_gc,
              l->button_x + radius, l->button_y + 1,
              l->button_x + l->button_w - radius - 1,
              l->button_y + 1);

    text_left(auth_window, sc.font_bold, start,
              cy + (sc.font_bold_ascent - sc.font_bold_descent) / 2,
              0x1a1408UL, label);
    draw_chevron(start + label_w + 7, cy, 0x1a1408UL);
}

static void draw_panel_shadow(const AuthLayout *l)
{
    unsigned long dark = blend(backdrop_avg, 0x000000UL, 55);

    round_fill(auth_window, l->px - 12, l->py + 8,
               l->pw + 24, l->ph + 20, l->pr + 10,
               blend(dark, backdrop_avg, 45));
    round_fill(auth_window, l->px - 6, l->py + 5,
               l->pw + 12, l->ph + 12, l->pr + 5,
               blend(dark, backdrop_avg, 25));
    round_fill(auth_window, l->px - 2, l->py + 3,
               l->pw + 4, l->ph + 5, l->pr + 2, dark);
}

static void draw_panel(const AuthLayout *l)
{
    unsigned long rim;

    draw_panel_shadow(l);

    if (glass_pm != None && panel_mask != None) {
        XSetClipMask(sc.dpy, auth_gc, panel_mask);
        XSetClipOrigin(sc.dpy, auth_gc, l->px, l->py);
        XCopyArea(sc.dpy, glass_pm, auth_window, auth_gc,
                  0, 0, (unsigned)l->pw, (unsigned)l->ph,
                  l->px, l->py);
        XSetClipMask(sc.dpy, auth_gc, None);
    } else {
        round_fill(auth_window, l->px, l->py, l->pw, l->ph,
                   l->pr, blend(backdrop_avg, C_GLASS, 60));
    }

    rim = blend(C_GLASS, 0xffffffUL, 26);
    round_outline(auth_window, l->px, l->py, l->pw, l->ph,
                  l->pr, rim);
    round_outline(auth_window, l->px + 1, l->py + 1,
                  l->pw - 2, l->ph - 2, l->pr - 1,
                  blend(rim, C_GLASS, 55));

    /* Warm top hairline + a very short gold accent above the identity. */
    set_fg(blend(C_GOLD, 0xffffffUL, 18));
    XDrawLine(sc.dpy, auth_window, auth_gc,
              l->px + l->pr + 18, l->py + 18,
              l->px + l->pw - l->pr - 18, l->py + 18);
    set_fg(blend(C_GOLD_DEEP, C_GOLD, 70));
    XDrawLine(sc.dpy, auth_window, auth_gc,
              l->avatar_cx - 34, l->py + 26,
              l->avatar_cx + 34, l->py + 26);
}

static void draw_identity(const AuthLayout *l, uint64_t now)
{
    char fitted[PROFILE_MAX];

    fit_text_font(fitted, sizeof(fitted), display_name, sc.font_bold,
                  l->pw - 56);
    text_center(auth_window, sc.font_bold, l->avatar_cx,
                l->name_y, C_TEXT, fitted);
    text_center(auth_window, sc.font, l->avatar_cx,
                l->subtitle_y, C_MUTED, "Welcome back to XENUS");

    draw_avatar(l, now);
}

void auth_screen_draw(void)
{
    AuthLayout l;
    uint64_t now;
    int intro, dy, msg_pct;
    unsigned long msg_color;
    int shake;

    if (!active || !auth_window)
        return;

    now = auth_now_ms();
    auth_layout(&l);
    intro = intro_progress(now);
    dy = (100 - intro) * 18 / 100;
    shake = shake_offset(now);
    shift_layout(&l, dy + shake);

    XSetClipMask(sc.dpy, auth_gc, None);

    if (backdrop_pm != None) {
        XCopyArea(sc.dpy, backdrop_pm, auth_window, auth_gc,
                  0, 0, (unsigned)sc.sw, (unsigned)sc.sh, 0, 0);
    } else {
        set_fg(cfg.col_background);
        XFillRectangle(sc.dpy, auth_window, auth_gc,
                       0, 0, (unsigned)sc.sw, (unsigned)sc.sh);
    }

    draw_panel(&l);
    draw_identity(&l, now);

    draw_field(&l);
    draw_button(&l);

    if (cooldown_message) {
        int wait = xenus_auth_retry_after_ms();

        if (wait > 0) {
            int sec = (wait + 999) / 1000;

            snprintf(message, sizeof(message),
                     "Too many attempts. Try again in %d s.",
                     sec < 1 ? 1 : sec);
            message_kind = 1;
        } else {
            cooldown_message = 0;
        }
    }

    msg_pct = 100;
    if (message_ms) {
        uint64_t elapsed = now - message_ms;

        if (elapsed < 180)
            msg_pct = (int)(elapsed * 100 / 180);
    }

    switch (message_kind) {
    case 1:
        msg_color = C_ERROR;
        break;
    case 2:
        msg_color = C_OK;
        break;
    default:
        msg_color = blend(C_MUTED, C_TEXT, 35);
        break;
    }
    msg_color = blend(C_GLASS, msg_color, msg_pct);

    {
        char fitted[192];

        fit_message(fitted, sizeof(fitted), message, l.pw - 48);
        text_center(auth_window, sc.font, sc.sw / 2,
                    l.message_y, msg_color, fitted);
    }

    text_center(auth_window, sc.font, sc.sw / 2,
                l.footer_y, blend(C_MUTED, C_GLASS, 35),
                "Protected by XENUS  -  yescrypt verifier");

    XFlush(sc.dpy);
}

/* ------------------------------------------------------------- input ---- */

static void wipe_input(void)
{
    secure_wipe(password, sizeof(password));
    password_len = 0;
}

static void update_cooldown_message(void)
{
    int wait = xenus_auth_retry_after_ms();

    if (wait > 0) {
        int sec = (wait + 999) / 1000;

        if (sec < 1)
            sec = 1;
        snprintf(message, sizeof(message),
                 "Too many attempts. Try again in %d s.", sec);
        message_kind = 1;
        cooldown_message = 1;
        message_ms = auth_now_ms();
    }
}

static void auth_submit(void)
{
    int wait;

    if (password_len == 0) {
        set_message(0, "Enter your password to continue");
        shake_ms = auth_now_ms();
        return;
    }

    wait = xenus_auth_retry_after_ms();
    if (wait > 0) {
        update_cooldown_message();
        auth_screen_draw();
        return;
    }

    password[password_len] = '\0';

    if (xenus_auth_verify(password) == 0) {
        wipe_input();
        auth_screen_close();
        return;
    }

    wipe_input();

    wait = xenus_auth_retry_after_ms();
    if (wait > 0) {
        update_cooldown_message();
    } else {
        set_message(1, "Incorrect password. Please try again.");
    }

    shake_ms = auth_now_ms();
    auth_screen_draw();
}

static int inside(int x, int y, int rx, int ry, int rw, int rh)
{
    return x >= rx && x < rx + rw && y >= ry && y < ry + rh;
}

static void handle_key(XKeyEvent *ev)
{
    KeySym key;
    char input[32];
    int len;

    len = XLookupString(ev, input, sizeof(input), &key, NULL);

    if (key == XK_BackSpace) {
        if (password_len > 0)
            password[--password_len] = '\0';
    } else if (key == XK_Return || key == XK_KP_Enter) {
        auth_submit();
        return;
    } else if (key == XK_Escape) {
        /* Login cannot be dismissed. */
    } else if ((ev->state & ControlMask) && key == XK_u) {
        wipe_input();
        set_message(0, "Password field cleared");
    } else if ((ev->state & ControlMask) && key == XK_h) {
        show_password = !show_password;
    } else if (len > 0 &&
               password_len + (size_t)len < sizeof(password) - 1) {
        int i;

        for (i = 0; i < len; i++) {
            unsigned char c = (unsigned char)input[i];

            if (c >= 32 && c <= 126) {
                password[password_len++] = (char)c;
                message_ms = 0;
            }
        }
        password[password_len] = '\0';
    }

    auth_screen_draw();
}

/* ------------------------------------------------------------- lifecycle -- */

static void free_surfaces(void)
{
    if (backdrop_pm != None) {
        XFreePixmap(sc.dpy, backdrop_pm);
        backdrop_pm = None;
    }
    if (glass_pm != None) {
        XFreePixmap(sc.dpy, glass_pm);
        glass_pm = None;
    }
    if (panel_mask != None) {
        XFreePixmap(sc.dpy, panel_mask);
        panel_mask = None;
    }
    if (avatar_pm != None) {
        XFreePixmap(sc.dpy, avatar_pm);
        avatar_pm = None;
    }
    if (avatar_mask != None) {
        XFreePixmap(sc.dpy, avatar_mask);
        avatar_mask = None;
    }
}

int auth_screen_open(void)
{
    XSetWindowAttributes attr;
    AuthLayout l;
    int grab;

    if (active)
        return 0;

    memset(&attr, 0, sizeof(attr));
    attr.override_redirect = True;
    attr.background_pixel = cfg.col_background;
    attr.event_mask = ExposureMask | KeyPressMask |
                      ButtonPressMask | PointerMotionMask |
                      LeaveWindowMask | StructureNotifyMask;

    auth_window = XCreateWindow(
        sc.dpy, sc.root,
        0, 0, (unsigned)sc.sw, (unsigned)sc.sh,
        0, CopyFromParent, InputOutput, CopyFromParent,
        CWOverrideRedirect | CWBackPixel | CWEventMask,
        &attr);

    if (!auth_window)
        return -1;

    auth_gc = XCreateGC(sc.dpy, auth_window, 0, NULL);
    if (!auth_gc) {
        XDestroyWindow(sc.dpy, auth_window);
        auth_window = None;
        return -1;
    }

    wipe_input();
    show_password = 0;
    hover_field = hover_toggle = hover_button = 0;
    anim_field = anim_toggle = anim_button = 0;
    have_photo = 0;
    memset(avatar_src, 0, sizeof(avatar_src));
    shake_ms = 0;
    message_ms = 0;
    cooldown_message = 0;
    message_kind = 0;
    snprintf(message, sizeof(message), "Enter your password to continue");

    auth_layout(&l);

    load_profile();
    build_backdrop();
    panel_mask = make_round_mask(l.pw, l.ph, l.pr);
    build_avatar_mask(&l);
    build_avatar_pixmap(&l);
    build_glass(&l);

    opened_ms = auth_now_ms();
    active = 1;

    XMapRaised(sc.dpy, auth_window);
    XSetInputFocus(sc.dpy, auth_window, RevertToParent, CurrentTime);
    XSync(sc.dpy, False);

    grab = XGrabKeyboard(sc.dpy, auth_window, True,
                         GrabModeAsync, GrabModeAsync, CurrentTime);
    if (grab != GrabSuccess) {
        auth_screen_close();
        return -1;
    }
    keyboard_grabbed = 1;

    grab = XGrabPointer(sc.dpy, auth_window, True,
                        ButtonPressMask | ButtonReleaseMask |
                        PointerMotionMask | LeaveWindowMask,
                        GrabModeAsync, GrabModeAsync,
                        auth_window, None, CurrentTime);
    if (grab != GrabSuccess) {
        auth_screen_close();
        return -1;
    }
    pointer_grabbed = 1;

    auth_screen_draw();
    XFlush(sc.dpy);
    return 0;
}

void auth_screen_close(void)
{
    if (keyboard_grabbed)
        XUngrabKeyboard(sc.dpy, CurrentTime);
    if (pointer_grabbed)
        XUngrabPointer(sc.dpy, CurrentTime);

    keyboard_grabbed = 0;
    pointer_grabbed = 0;

    wipe_input();
    secure_wipe(display_name, sizeof(display_name));
    active = 0;

    free_surfaces();

    if (auth_gc)
        XFreeGC(sc.dpy, auth_gc);
    if (auth_window)
        XDestroyWindow(sc.dpy, auth_window);

    auth_gc = NULL;
    auth_window = None;
    XFlush(sc.dpy);
}

int auth_screen_active(void)
{
    return active;
}

void auth_screen_tick(void)
{
    uint64_t now;
    int before;

    if (!active)
        return;

    now = auth_now_ms();
    before = anim_field + anim_toggle + anim_button;

    step_toward(&anim_field, hover_field ? 100 : 0);
    step_toward(&anim_toggle, hover_toggle ? 100 : 0);
    step_toward(&anim_button, hover_button ? 100 : 0);

    if (anim_field + anim_toggle + anim_button != before ||
        now - opened_ms < 3600 || password_len > 0 ||
        (shake_ms && now - shake_ms < 420) ||
        (message_ms && now - message_ms < 400) ||
        cooldown_message) {
        auth_screen_draw();
    }
}

int auth_screen_timeout_ms(void)
{
    uint64_t now;
    int wait;

    if (!active)
        return -1;

    now = auth_now_ms();

    if (now - opened_ms < 560)
        return 16;
    if (now - opened_ms < 3600)
        return 33;
    if (shake_ms && now - shake_ms < 420)
        return 16;
    if (anim_field != (hover_field ? 100 : 0) ||
        anim_toggle != (hover_toggle ? 100 : 0) ||
        anim_button != (hover_button ? 100 : 0))
        return 16;
    if (message_ms && now - message_ms < 400)
        return 16;

    wait = xenus_auth_retry_after_ms();
    if (wait > 0)
        return wait < 250 ? wait : 250;

    return 530 - (int)(now % 530);
}

int auth_screen_handle_event(XEvent *ev)
{
    AuthLayout l;

    if (!active || !ev)
        return 0;

    auth_layout(&l);

    if (ev->type == Expose) {
        if (ev->xexpose.window == auth_window)
            auth_screen_draw();
        return 1;
    }

    if (ev->type == KeyPress) {
        handle_key(&ev->xkey);
        return 1;
    }

    if (ev->type == ButtonPress) {
        int x = ev->xbutton.x;
        int y = ev->xbutton.y;

        if (inside(x, y, l.toggle_x, l.toggle_y,
                   l.toggle_w, l.toggle_h)) {
            show_password = !show_password;
            auth_screen_draw();
        } else if (inside(x, y, l.button_x, l.button_y,
                          l.button_w, l.button_h)) {
            auth_submit();
        } else if (inside(x, y, l.field_x, l.field_y,
                          l.field_w, l.field_h)) {
            hover_field = 1;
            auth_screen_draw();
        }
        return 1;
    }

    if (ev->type == MotionNotify) {
        int x = ev->xmotion.x;
        int y = ev->xmotion.y;
        int nf = inside(x, y, l.field_x, l.field_y,
                        l.field_w, l.field_h);
        int nt = inside(x, y, l.toggle_x, l.toggle_y,
                        l.toggle_w, l.toggle_h);
        int nb = inside(x, y, l.button_x, l.button_y,
                        l.button_w, l.button_h);

        if (nt) {
            nf = 0;
            nb = 0;
        }
        if (nb)
            nf = 0;

        if (nf != hover_field || nt != hover_toggle || nb != hover_button) {
            hover_field = nf;
            hover_toggle = nt;
            hover_button = nb;
            auth_screen_draw();
        }
        return 1;
    }

    if (ev->type == LeaveNotify) {
        if (hover_field || hover_toggle || hover_button) {
            hover_field = hover_toggle = hover_button = 0;
            auth_screen_draw();
        }
        return 1;
    }

    return 1;
}
