/*
 * XENUS Settings - the standalone desktop configuration window.
 *
 * Phase 1 supplied the window lifecycle and ten-category navigation.
 * Phase 3 makes Personalization and Desktop real: dark/light themes, local
 * wallpaper selection with a live desktop preview, menu bar/taskbar
 * preferences and dock motion.  Every control changes the running shell and
 * persists through the Phase 2 Config Manager into the shared user config.
 *
 * The window follows the same self-drawn, override-redirect pattern as the
 * System Center, Control Center and Notification Center: lazy creation,
 * reuse, map/unmap, focus tracking and explicit cleanup.
 */
#include "xenus.h"
#include "settings_prefs.h"
#include "graphics/graphics_engine.h"
#include <xenus/session.h>

#include <xenus/android_api.h>
#include <xenus/config_channels.h>
#include <xenus/panel_modules.h>
#include <xenus/security.h>
#include <xenus/status.h>
#include <xenus/ucore.h>
#include <xenus/wallpaper.h>

#include <X11/XKBlib.h>
#include <dirent.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

#define ST_W        820
#define ST_H        600
#define ST_TITLE    36
#define ST_SIDE     210
#define ST_PAD      22
#define ST_ROW_H    34
#define ST_ROW_GAP  4
#define ST_MAX_HITS 64
#define ST_WALL_MAX 32
#define ST_WALL_ROWS 4

enum {
    ST_ID_CATEGORY = 100,
    ST_ID_THEME_DARK = 200,
    ST_ID_THEME_LIGHT,
    ST_ID_WALL_PREV,
    ST_ID_WALL_NEXT,
    ST_ID_WALL_ITEM_BASE = 210,
    ST_ID_WALL_PREVIEW = 220,
    ST_ID_WALL_APPLY,
    ST_ID_WALL_CLEAR,
    ST_ID_PANEL_MINUS = 230,
    ST_ID_PANEL_PLUS,
    ST_ID_CLOCK,
    ST_ID_TRAY,
    ST_ID_ANIM,
    ST_ID_DESKTOP_APPS,
    ST_ID_INPUT_DELAY_MINUS = 240,
    ST_ID_INPUT_DELAY_PLUS,
    ST_ID_INPUT_RATE_MINUS,
    ST_ID_INPUT_RATE_PLUS,
    ST_ID_INPUT_APPLY,
    ST_ID_SOUND_MINUS,
    ST_ID_SOUND_PLUS,
    ST_ID_SOUND_MUTE,
    ST_ID_APPS_REFRESH,
    ST_ID_SESSION_RESTART,
    ST_ID_SESSION_SHUTDOWN,
    ST_ID_SEC_CONFIRM,
    ST_ID_SEC_RESTORE,
    ST_ID_SEC_AUTOSTART,
    ST_ID_OPEN_SECURITY,
    ST_ID_OPEN_SYSTEM,
    ST_ID_DISPLAY_MODE_BASE = 270,
    ST_ID_NET_REFRESH = 280,
    ST_ID_SOUND_DETECT = 281,
    ST_ID_GOV_BASE = 290,
    ST_ID_GRAPHICS_BASE = 300,
    ST_ID_ANDROID_REFRESH = 320,
    ST_ID_ANDROID_BATTERY,
    ST_ID_ANDROID_VOLUME,
    ST_ID_ANDROID_VIBRATE,
    ST_ID_ANDROID_POLICY_BASE = 330
};

enum {
    ST_PAGE_PERSONALIZATION = 0,
    ST_PAGE_DISPLAY,
    ST_PAGE_DESKTOP,
    ST_PAGE_INPUT,
    ST_PAGE_SOUND,
    ST_PAGE_APPLICATIONS,
    ST_PAGE_SYSTEM,
    ST_PAGE_POWERNET,
    ST_PAGE_SECURITY,
    ST_PAGE_ANDROID,
    ST_PAGE_ABOUT,
    ST_PAGE_COUNT
};

typedef struct {
    int x, y, w, h;
    int id;
} StHit;

static Window st_win;
static int st_open;
static int st_x, st_y;
static int st_page;
static int st_hover = -1;
static StHit st_hits[ST_MAX_HITS];
static int st_nhits;
static char st_status[200];
static char st_android_msg[200];

static const int st_android_sensitive[] = {
    XENUS_ANDROID_SVC_MICROPHONE,
    XENUS_ANDROID_SVC_LOCATION,
    XENUS_ANDROID_SVC_CAMERA_INFO,
    XENUS_ANDROID_SVC_CAMERA_PHOTO,
    XENUS_ANDROID_SVC_SENSORS,
    XENUS_ANDROID_SVC_CLIPBOARD_READ,
    XENUS_ANDROID_SVC_WIFI_INFO,
    XENUS_ANDROID_SVC_WIFI_SCAN,
    XENUS_ANDROID_SVC_TELEPHONY_INFO
};
#define ST_ANDROID_SENSITIVE_COUNT \
    ((int)(sizeof(st_android_sensitive) / sizeof(st_android_sensitive[0])))

static char st_wall_path[ST_WALL_MAX][512];
static char st_wall_name[ST_WALL_MAX][128];
static int st_wall_count;
static int st_wall_sel;
static int st_wall_page;

static const char *const st_page_names[ST_PAGE_COUNT] = {
    "Personalization",
    "Display",
    "Desktop",
    "Input",
    "Sound",
    "Applications",
    "System",
    "Power & Network",
    "Security",
    "Android Integration",
    "About"
};

static const char *const st_page_blurbs[ST_PAGE_COUNT] = {
    "Theme and wallpaper.",
    "Resolution and scaling controls will live here.",
    "Menu bar, taskbar and shell motion.",
    "Keyboard, pointer and shortcut controls will live here.",
    "Volume and audio device controls will live here.",
    "Installed applications and startup entries will live here.",
    "System information and UCore status will live here.",
    "Live network interfaces, battery and CPU power state.",
    "Authentication and security controls will live here.",
    "Android storage and integration controls will live here.",
    "Version and project information will live here."
};

static void st_draw(void);

static unsigned long st_surface(void)
{
    return ui_mix(cfg.col_panel_bg, cfg.theme ? 0x000000UL : 0xffffffUL, 8);
}

static unsigned long st_surface_hi(void)
{
    return ui_mix(cfg.col_panel_bg, cfg.theme ? 0x000000UL : 0xffffffUL, 15);
}

static unsigned long st_sidebar_bg(void)
{
    return ui_mix(cfg.col_panel_bg, cfg.theme ? 0x000000UL : 0xffffffUL, 4);
}

static unsigned long st_line(void)
{
    return ui_mix(cfg.col_panel_bg, cfg.theme ? 0x000000UL : 0xffffffUL, 20);
}

static unsigned long st_muted(void)
{
    return ui_dim(cfg.col_panel_fg, cfg.col_panel_bg);
}

static void st_text(int x, int y, const char *s, unsigned long c)
{
    draw_text(st_win, x, y, c, s);
}

static void st_small(int x, int y, const char *s, unsigned long c)
{
    draw_text_small(st_win, x, y, c, s);
}

static void st_bold(int x, int y, const char *s, unsigned long c)
{
    draw_text_bold(st_win, x, y, c, s);
}

static void st_clip(int x, int max_x, int y, unsigned long c, const char *s)
{
    draw_text_clip(st_win, x, max_x, y, c, s);
}

static void st_small_clip(int x, int max_x, int y, unsigned long c,
                          const char *s)
{
    draw_text_clip_font(st_win, sc.font_small, x, max_x, y, c, s);
}

static void st_hit(int x, int y, int w, int h, int id)
{
    if (st_nhits >= ST_MAX_HITS)
        return;
    st_hits[st_nhits].x = x;
    st_hits[st_nhits].y = y;
    st_hits[st_nhits].w = w;
    st_hits[st_nhits].h = h;
    st_hits[st_nhits].id = id;
    st_nhits++;
}

static const StHit *st_hit_at(int x, int y)
{
    int i;

    for (i = 0; i < st_nhits; i++)
        if (x >= st_hits[i].x && x < st_hits[i].x + st_hits[i].w &&
            y >= st_hits[i].y && y < st_hits[i].y + st_hits[i].h)
            return &st_hits[i];
    return NULL;
}

static void st_card(int x, int y, int w, int h)
{
    ui_round_fill(st_win, x, y, w, h, 12, st_surface());
    ui_round_outline(st_win, x, y, w, h, 12, st_line());
}

static void st_icon(int page, int cx, int cy, int size, unsigned long fg)
{
    switch (page) {
    case ST_PAGE_PERSONALIZATION:
        ui_draw_sun(st_win, cx, cy, size, fg);
        break;
    case ST_PAGE_DISPLAY:
        ui_draw_chip(st_win, cx, cy, size, fg);
        break;
    case ST_PAGE_DESKTOP:
        ui_draw_house(st_win, cx, cy, size, fg);
        break;
    case ST_PAGE_INPUT:
        ui_draw_sliders(st_win, cx, cy, size, fg);
        break;
    case ST_PAGE_SOUND:
        ui_draw_speaker(st_win, cx, cy, size, fg);
        break;
    case ST_PAGE_APPLICATIONS:
        ui_draw_star(st_win, cx, cy, size, fg);
        break;
    case ST_PAGE_SYSTEM:
        ui_draw_cpu(st_win, cx, cy, size, fg);
        break;
    case ST_PAGE_SECURITY:
        ui_draw_shield(st_win, cx, cy, size, fg);
        break;
    case ST_PAGE_ANDROID:
        ui_draw_chip(st_win, cx, cy, size, fg);
        break;
    default:
        ui_draw_gear(st_win, cx, cy, size, fg);
        break;
    }
}

static void st_set_status(const char *msg)
{
    snprintf(st_status, sizeof(st_status), "%s", msg ? msg : "");
}

static void st_error_status(const char *prefix)
{
    const char *err = settings_prefs_error();

    if (err && *err)
        snprintf(st_status, sizeof(st_status), "%s: %.140s", prefix, err);
    else
        snprintf(st_status, sizeof(st_status), "%s", prefix);
    log_msg("settings: %s", st_status);
}

/* ------------------------------------------------------------ wallpaper -- */

static const char *wall_base(const char *path)
{
    const char *slash = strrchr(path, '/');

    return slash && slash[1] ? slash + 1 : path;
}

static int wall_present(const char *path)
{
    int i;

    for (i = 0; i < st_wall_count; i++)
        if (strcmp(st_wall_path[i], path) == 0)
            return i;
    return -1;
}

static void wall_add(const char *path)
{
    struct stat st;

    if (!path || !*path || st_wall_count >= ST_WALL_MAX)
        return;
    if (stat(path, &st) != 0 || !S_ISREG(st.st_mode))
        return;
    if (apps_file_kind(path) != F_KIND_IMAGE)
        return;
    if (wall_present(path) >= 0)
        return;
    snprintf(st_wall_path[st_wall_count], sizeof(st_wall_path[0]), "%s", path);
    snprintf(st_wall_name[st_wall_count], sizeof(st_wall_name[0]), "%s",
             wall_base(path));
    st_wall_count++;
}

static void wall_scan_dir(const char *dir)
{
    DIR *d;
    struct dirent *e;

    if (!dir || !*dir)
        return;
    d = opendir(dir);
    if (!d)
        return;
    while ((e = readdir(d)) != NULL && st_wall_count < ST_WALL_MAX) {
        char path[640];

        if (e->d_name[0] == '.')
            continue;
        snprintf(path, sizeof(path), "%s/%s", dir, e->d_name);
        wall_add(path);
    }
    closedir(d);
}

typedef struct {
    char path[512];
    char name[128];
} WallEntry;

static int wall_cmp(const void *a, const void *b)
{
    const WallEntry *ea = a;
    const WallEntry *eb = b;

    return strcmp(ea->name, eb->name);
}

static void wall_sort(void)
{
    WallEntry entries[ST_WALL_MAX];
    int i;

    for (i = 0; i < st_wall_count; i++) {
        memcpy(entries[i].path, st_wall_path[i], sizeof(entries[i].path));
        memcpy(entries[i].name, st_wall_name[i], sizeof(entries[i].name));
    }
    qsort(entries, (size_t)st_wall_count, sizeof(entries[0]), wall_cmp);
    for (i = 0; i < st_wall_count; i++) {
        memcpy(st_wall_path[i], entries[i].path, sizeof(st_wall_path[i]));
        memcpy(st_wall_name[i], entries[i].name, sizeof(st_wall_name[i]));
    }
}

static void wall_scan(void)
{
    char dir[640];
    const char *home = getenv("HOME");
    const char *data = getenv("XDG_DATA_HOME");
    int i;

    st_wall_count = 0;
    st_wall_sel = 0;
    st_wall_page = 0;
    if (!home || !*home)
        home = "";

    snprintf(dir, sizeof(dir), "%s/Pictures", home);
    wall_scan_dir(dir);
    snprintf(dir, sizeof(dir), "%s/Desktop", home);
    wall_scan_dir(dir);
    if (data && *data)
        snprintf(dir, sizeof(dir), "%s/xenus/backgrounds", data);
    else
        snprintf(dir, sizeof(dir), "%s/.local/share/xenus/backgrounds", home);
    wall_scan_dir(dir);
    wall_scan_dir("/usr/share/backgrounds");
    wall_scan_dir("/usr/share/wallpapers");

    wall_sort();

    /* Keep the active image selectable even when it lives elsewhere. */
    if (cfg.wallpaper[0] && wall_present(cfg.wallpaper) < 0)
        wall_add(cfg.wallpaper);

    if (st_wall_count == 0) {
        st_wall_sel = -1;
        return;
    }
    st_wall_sel = 0;
    for (i = 0; i < st_wall_count; i++) {
        if (cfg.wallpaper[0] && strcmp(st_wall_path[i], cfg.wallpaper) == 0) {
            st_wall_sel = i;
            break;
        }
    }
    st_wall_page = st_wall_sel / ST_WALL_ROWS;
}

static const char *wall_selected(void)
{
    if (st_wall_sel < 0 || st_wall_sel >= st_wall_count)
        return NULL;
    return st_wall_path[st_wall_sel];
}

/* --------------------------------------------------------------- drawing -- */

static void st_title(void)
{
    int baseline = (ST_TITLE + sc.font_ascent - sc.font_descent) / 2;

    XSetForeground(sc.dpy, sc.gc,
                   ui_mix(cfg.col_panel_bg, cfg.theme ? 0x000000UL :
                          0xffffffUL, 5));
    XFillRectangle(sc.dpy, st_win, sc.gc, 0, 0, ST_W, ST_TITLE);
    ui_draw_traffic(st_win, 12, ST_TITLE / 2, 1, -1, 0, cfg.col_panel_bg);
    st_bold(80, baseline, "XENUS Settings", cfg.col_panel_fg);
    st_small(ST_W - 116, baseline, "Phase 3", st_muted());
}

static void st_sidebar(void)
{
    int x = 12;
    int y = ST_TITLE + 18;
    int w = ST_SIDE - 24;
    int i;
    unsigned long bg = st_sidebar_bg();

    ui_round_fill(st_win, 0, ST_TITLE, ST_SIDE, ST_H - ST_TITLE, 0, bg);
    st_small(x + 4, y + 10, "CATEGORIES", st_muted());
    y += 30;

    for (i = 0; i < ST_PAGE_COUNT; i++) {
        int active = i == st_page;
        int hover = st_hover == ST_ID_CATEGORY + i;
        int baseline = y + (ST_ROW_H + sc.font_ascent - sc.font_descent) / 2;
        unsigned long row_bg = active
            ? ui_mix(ui_accent(), bg, cfg.theme ? 22 : 30)
            : hover ? st_surface_hi() : bg;
        unsigned long fg = active || hover ? cfg.col_panel_fg : st_muted();

        ui_round_fill(st_win, x, y, w, ST_ROW_H, 8, row_bg);
        if (active || hover)
            ui_round_outline(st_win, x, y, w, ST_ROW_H, 8,
                             active ? ui_mix(ui_accent(), row_bg, 45)
                                    : st_line());
        if (active)
            ui_round_fill(st_win, x + 1, y + 9, 3, ST_ROW_H - 18, 2,
                          ui_accent());
        ui_round_fill(st_win, x + 16, y + ST_ROW_H / 2 - 2, 5, 5, 3,
                      active ? ui_accent()
                             : ui_mix(bg, cfg.col_panel_fg, 22));
        st_clip(x + 30, x + w - 8, baseline, fg, st_page_names[i]);
        st_hit(x, y, w, ST_ROW_H, ST_ID_CATEGORY + i);
        y += ST_ROW_H + ST_ROW_GAP;
    }

    st_small(x + 4, ST_H - 46, "Phase 3", st_muted());
    st_small(x + 4, ST_H - 30, "Desktop preferences", st_muted());
}

static void st_heading(int x, int y, int w)
{
    char num[40];

    snprintf(num, sizeof(num), "CATEGORY %02d / %02d", st_page + 1,
             ST_PAGE_COUNT);
    st_small(x, y + 10, num, ui_accent());
    st_bold(x, y + 38, st_page_names[st_page], cfg.col_panel_fg);
    if (st_page == ST_PAGE_PERSONALIZATION)
        st_small(x, y + 58, "Desktop preferences · live and persistent",
                 st_muted());
    else if (st_page == ST_PAGE_DESKTOP)
        st_small(x, y + 58, "Menu bar, taskbar and shell motion", st_muted());
    else
        st_small(x, y + 58, "XENUS Settings · Phase 3", st_muted());
    XSetForeground(sc.dpy, sc.gc, st_line());
    XDrawLine(sc.dpy, st_win, sc.gc, x, y + 74, x + w, y + 74);
}

static void st_button(int x, int y, int w, int h, const char *label, int id,
                      int selected, int enabled)
{
    unsigned long bg = selected ? ui_accent()
        : ui_mix(st_surface(), cfg.col_panel_fg, cfg.theme ? 10 : 6);
    unsigned long fg = selected ? 0xffffffUL
        : enabled ? cfg.col_panel_fg : st_muted();
    int baseline = y + (h + sc.font_small_ascent - sc.font_small_descent) / 2;
    int tx = x + (w - text_width_small(label)) / 2;

    ui_round_fill(st_win, x, y, w, h, 8, bg);
    ui_round_outline(st_win, x, y, w, h, 8,
                     selected ? ui_mix(ui_accent(), bg, 48) : st_line());
    st_small(tx, baseline, label, fg);
    if (enabled)
        st_hit(x, y, w, h, id);
}

static void st_toggle_compact(int x, int y, int w, int id, const char *title,
                              int on, int enabled)
{
    int hover = st_hover == id;

    if (hover)
        ui_round_fill(st_win, x - 8, y - 2, w + 16, 28, 7, st_surface_hi());
    st_text(x, y + 17, title, enabled ? cfg.col_panel_fg : st_muted());
    ui_draw_toggle(st_win, x + w - 54, y + 2, 46, 24, on, hover && enabled);
    st_hit(x - 8, y - 2, w + 16, 28, id);
}

static void st_toggle_row(int x, int y, int w, int id, const char *title,
                          const char *detail, int on)
{
    int hover = st_hover == id;
    int baseline = y + 20;

    if (hover)
        ui_round_fill(st_win, x - 8, y - 2, w + 16, 42, 8, st_surface_hi());
    st_text(x, baseline, title, cfg.col_panel_fg);
    st_small(x, y + 35, detail, st_muted());
    ui_draw_toggle(st_win, x + w - 54, y + 7, 46, 24, on, hover);
    st_hit(x - 8, y - 2, w + 16, 42, id);
}

static void st_theme_card(int x, int y, int w)
{
    int bw = 84;
    int bh = 32;

    st_card(x, y, w, 82);
    st_small(x + 20, y + 22, "THEME", st_muted());
    st_small(x + 20, y + 44, "Dark and light palettes across the shell.",
             st_muted());
    st_button(x + w - 20 - 2 * bw - 8, y + 25, bw, bh, "Dark",
              ST_ID_THEME_DARK, !cfg.theme, 1);
    st_button(x + w - 20 - bw, y + 25, bw, bh, "Light",
              ST_ID_THEME_LIGHT, cfg.theme, 1);
}

static void st_wallpaper_card(int x, int y, int w)
{
    int sel = st_wall_sel;
    int i;
    int page_count;
    int first;
    int rows;
    int by = y + 220;
    int bh = 32;
    const char *current = cfg.wallpaper[0] ? cfg.wallpaper
                                           : "Gradient (no image selected)";
    int feh = apps_have("feh");
    int can_apply = sel >= 0 && sel < st_wall_count;

    st_card(x, y, w, 278);
    st_small(x + 20, y + 22, "WALLPAPER", st_muted());
    st_small_clip(x + 20, x + w - 20, y + 42, st_muted(), current);

    page_count = (st_wall_count + ST_WALL_ROWS - 1) / ST_WALL_ROWS;
    if (st_wall_page >= page_count)
        st_wall_page = page_count > 0 ? page_count - 1 : 0;
    first = st_wall_page * ST_WALL_ROWS;
    rows = st_wall_count - first;
    if (rows > ST_WALL_ROWS)
        rows = ST_WALL_ROWS;

    if (st_wall_count == 0) {
        st_text(x + 24, y + 76, "No local images found.", cfg.col_panel_fg);
        st_small(x + 24, y + 94,
                 "Add images to ~/Pictures or ~/Desktop, then reopen Settings.",
                 st_muted());
    } else {
        for (i = 0; i < rows; i++) {
            int idx = first + i;
            int ry = y + 58 + i * 30;
            int active = idx == st_wall_sel;
            int hover = st_hover == ST_ID_WALL_ITEM_BASE + i;

            ui_round_fill(st_win, x + 18, ry, w - 36, 26, 7,
                          active ? ui_mix(ui_accent(), st_surface(),
                                          cfg.theme ? 30 : 40)
                                 : hover ? st_surface_hi() : st_surface());
            if (active || hover)
                ui_round_outline(st_win, x + 18, ry, w - 36, 26, 7,
                                 active ? ui_accent() : st_line());
            ui_round_fill(st_win, x + 28, ry + 10, 6, 6, 3,
                          active ? ui_accent()
                                 : ui_mix(st_surface(), cfg.col_panel_fg, 26));
            st_clip(x + 42, x + w - 28,
                    ry + (26 + sc.font_ascent - sc.font_descent) / 2,
                    active ? cfg.col_panel_fg : st_muted(),
                    st_wall_name[idx]);
            st_hit(x + 18, ry, w - 36, 26, ST_ID_WALL_ITEM_BASE + i);
        }
    }

    if (page_count > 1) {
        char count[32];
        int pcy = y + 196;

        snprintf(count, sizeof(count), "%d / %d", st_wall_page + 1,
                 page_count);
        st_button(x + 20, pcy - 16, 64, 24, "< Prev", ST_ID_WALL_PREV, 0,
                  st_wall_page > 0);
        st_button(x + 92, pcy - 16, 64, 24, "Next >", ST_ID_WALL_NEXT, 0,
                  st_wall_page + 1 < page_count);
        st_small(x + 172, pcy, count, st_muted());
    }

    if (feh && can_apply)
        st_button(x + 20, by, 84, bh, "Preview", ST_ID_WALL_PREVIEW, 0, 1);
    else
        st_button(x + 20, by, 84, bh, "Preview", ST_ID_WALL_PREVIEW, 0, 0);
    st_button(x + 112, by, 84, bh, "Apply", ST_ID_WALL_APPLY, 0,
              can_apply && feh);
    st_button(x + 204, by, 132, bh, "Clear gradient", ST_ID_WALL_CLEAR, 0,
              cfg.wallpaper[0] != '\0');
    if (!feh)
        st_small_clip(x + 348, x + w - 16, by + 20, ui_yellow(),
                      "Install feh to preview and apply images.");
    else if (!can_apply)
        st_small(x + 348, by + 20, "Select an image first.", st_muted());
}

static void st_personalization(int x, int y, int w)
{
    st_theme_card(x, y, w);
    st_wallpaper_card(x, y + 96, w);
}

static void st_desktop(int x, int y, int w)
{
    int h = menubar_h();
    char value[32];

    st_card(x, y, w, 100);
    st_small(x + 20, y + 22, "PANEL", st_muted());
    st_text(x + 20, y + 54, "Menu bar height", cfg.col_panel_fg);
    snprintf(value, sizeof(value), "%d px", h);
    st_bold(x + w - 226, y + 54, value, ui_accent());
    st_small(x + 20, y + 78, "Between 20 and 40 pixels; applied immediately.",
             st_muted());
    st_button(x + w - 20 - 36 - 8 - 36, y + 34, 36, 32, "-",
              ST_ID_PANEL_MINUS, 0, h > 20);
    st_button(x + w - 20 - 36, y + 34, 36, 32, "+", ST_ID_PANEL_PLUS, 0,
              h < 40);

    y += 114;
    st_card(x, y, w, 216);
    st_small(x + 20, y + 22, "TASKBAR & MOTION", st_muted());
    st_toggle_row(x + 20, y + 34, w - 48, ST_ID_CLOCK, "Clock",
                  "Show the current time in the menu bar.", cfg.show_clock);
    st_toggle_row(x + 20, y + 76, w - 48, ST_ID_TRAY, "System tray",
                  "Show quick settings, notifications and security.",
                  cfg.show_tray);
    st_toggle_row(x + 20, y + 118, w - 48, ST_ID_ANIM, "Desktop animations",
                  "Animate dock hover motion when the shell is idle.",
                  cfg.animations);
    st_toggle_row(x + 20, y + 160, w - 48, ST_ID_DESKTOP_APPS,
                  "Desktop application icons",
                  "Show installed applications as desktop shortcuts.",
                  cfg.desktop_apps);
}

static void st_kv(int x, int y, const char *label, const char *value)
{
    st_small(x, y, label, st_muted());
    st_text(x + 170, y, value ? value : "unavailable", cfg.col_panel_fg);
}

static int st_input_cached;
static int st_input_cache_ok;
static int st_input_cache_delay;
static int st_input_cache_rate;
static char st_input_cache_layout[64];

static int st_input_query(int *delay, int *rate, char *layout,
                          size_t layout_size)
{
    XkbDescPtr xkb;
    int ok = 0;

    if (st_input_cached) {
        *delay = st_input_cache_delay;
        *rate = st_input_cache_rate;
        snprintf(layout, layout_size, "%s", st_input_cache_layout);
        return st_input_cache_ok;
    }
    *delay = 250;
    *rate = 25;
    layout[0] = '\0';
    xkb = XkbGetMap(sc.dpy, 0, XkbUseCoreKbd);
    if (!xkb)
        return 0;
    if (XkbGetControls(sc.dpy, XkbRepeatKeysMask, xkb) == Success &&
        xkb->ctrls) {
        *delay = xkb->ctrls->repeat_delay;
        *rate = xkb->ctrls->repeat_interval > 0
                    ? 1000 / xkb->ctrls->repeat_interval
                    : 25;
        ok = 1;
    }
    if (XkbGetNames(sc.dpy, XkbSymbolsNameMask, xkb) == Success &&
        xkb->names && xkb->names->symbols) {
        char *name = XGetAtomName(sc.dpy, xkb->names->symbols);

        if (name) {
            snprintf(layout, layout_size, "%s", name);
            XFree(name);
        }
    }
    XkbFreeKeyboard(xkb, 0, True);
    st_input_cache_ok = ok;
    st_input_cache_delay = *delay;
    st_input_cache_rate = *rate;
    snprintf(st_input_cache_layout, sizeof(st_input_cache_layout), "%s",
             layout);
    st_input_cached = 1;
    return ok;
}

static void st_input_apply(int delay, int rate)
{
    XkbDescPtr xkb = XkbGetMap(sc.dpy, 0, XkbUseCoreKbd);

    if (!xkb)
        return;
    if (XkbGetControls(sc.dpy, XkbRepeatKeysMask, xkb) != Success ||
        !xkb->ctrls) {
        XkbFreeKeyboard(xkb, 0, True);
        return;
    }
    xkb->ctrls->repeat_delay = delay;
    xkb->ctrls->repeat_interval = rate > 0 ? 1000 / rate : 40;
    if (XkbSetControls(sc.dpy, XkbRepeatKeysMask, xkb) == Success) {
        st_input_cache_delay = delay;
        st_input_cache_rate = rate;
        xenus_channels_set_int(XENUS_CH_KEYBOARD, "repeat_delay", delay);
        xenus_channels_set_int(XENUS_CH_KEYBOARD, "repeat_rate", rate);
        xenus_channels_save();
    }
    XkbFreeKeyboard(xkb, 0, True);
    XSync(sc.dpy, False);
}

static void st_display(int x, int y, int w)
{
    char value[160];
    const char *modes[4] = { "Fill", "Fit", "Center", "Stretch" };
    const char *keys[4] = { "fill", "fit", "center", "stretch" };
    static const int gfx_rows[5] = { 0, 1, 3, 4, 5 };
    const char *gfx_titles[5] = {
        "Graphics Engine",
        "Adaptive Wallpaper Resolution",
        "Temporal Upscaling (unavailable)",
        "Motion Tweening at 120 Hz",
        "Motion Frame Pacing"
    };
    char mode[32] = "fill";
    int temporal_ok = graphics_engine_temporal_supported();
    int master = cfg.graphics_engine;
    int gfx_on[6];
    int gfx_enabled[6];
    int i;

    gfx_on[0] = master;
    /* Adaptive resolution and bilinear upscaling are one combined canvas
       feature; half-enabled legacy configs stay off. */
    gfx_on[1] = master && cfg.graphics_adaptive && cfg.graphics_spatial;
    gfx_on[3] = master && temporal_ok && cfg.graphics_temporal;
    gfx_on[4] = master && cfg.graphics_interpolation;
    gfx_on[5] = master && cfg.graphics_pacing;
    gfx_enabled[0] = 1;
    for (i = 1; i < 6; i++)
        gfx_enabled[i] = master && (i != 3 || temporal_ok);

    st_card(x, y, w, 72);
    st_small(x + 20, y + 18, "DETECTED DISPLAY", st_muted());
    snprintf(value, sizeof(value), "%d x %d  |  X screen %s", sc.sw, sc.sh,
             DisplayString(sc.dpy));
    if (xenus_channels_ready()) {
        char primary[64] = "";

        (void)xenus_channels_get_string(XENUS_CH_DISPLAY, "wallpaper_mode",
                                        mode, sizeof(mode));
        if (xenus_channels_get_string(XENUS_CH_DISPLAY, "primary", primary,
                                      sizeof(primary)) == XENUS_OK && *primary) {
            size_t used = strlen(value);

            if (used + 20 < sizeof(value))
                snprintf(value + used, sizeof(value) - used, "  |  %s",
                         primary);
        }
    }
    st_text(x + 20, y + 40, value, cfg.col_panel_fg);
    st_small(x + 20, y + 58,
             "XRandR resolution switching is not linked in this build.",
             ui_yellow());

    y += 78;
    st_card(x, y, w, 84);
    st_small(x + 20, y + 18, "WALLPAPER SCALING", st_muted());
    for (i = 0; i < 4; i++) {
        int bw = (w - 56) / 4 - 6;

        st_button(x + 20 + i * (bw + 6), y + 34, bw, 28, modes[i],
                  ST_ID_DISPLAY_MODE_BASE + i, strcmp(mode, keys[i]) == 0, 1);
    }
    st_small(x + 20, y + 72,
             apps_have("feh") ? "feh detected: preview and apply are available."
                              : "feh not found: image scaling is unavailable.",
             apps_have("feh") ? st_muted() : ui_yellow());

    y += 90;
    st_card(x, y, w, 210);
    st_small(x + 20, y + 18, "GRAPHICS ENGINE", st_muted());
    for (i = 0; i < 5; i++) {
        int gi = gfx_rows[i];

        st_toggle_compact(x + 20, y + 32 + i * 28, w - 48,
                          ST_ID_GRAPHICS_BASE + gi, gfx_titles[i],
                          gfx_on[gi], gfx_enabled[gi]);
    }
    st_small_clip(x + 20, x + w - 20, y + 176, st_muted(),
                  "Wallpaper only: reduced gradient canvas with bilinear "
                  "upscaling.");
    if (!temporal_ok)
        st_small_clip(x + 20, x + w - 20, y + 193, st_muted(),
                      "Motion options affect shell tweens only; temporal "
                      "upscaling needs compositor history.");
}

static void st_input(int x, int y, int w)
{
    int delay = 250, rate = 25;
    char layout[64];
    int live = st_input_query(&delay, &rate, layout, sizeof(layout));
    char value[64];

    st_card(x, y, w, 210);
    st_small(x + 20, y + 22, "KEYBOARD", st_muted());
    snprintf(value, sizeof(value), "%s", layout[0] ? layout : "unavailable");
    st_kv(x + 20, y + 50, "XKB layout", value);
    if (xenus_channels_ready()) {
        char configured[32] = "";

        if (xenus_channels_get_string(XENUS_CH_KEYBOARD, "layout", configured,
                                      sizeof(configured)) == XENUS_OK &&
            *configured && strcmp(configured, layout) != 0) {
            snprintf(value, sizeof(value), "%s (configured)", configured);
            st_kv(x + 20, y + 72, "Configured layout", value);
        }
    }

    snprintf(value, sizeof(value), "%d ms", delay);
    st_kv(x + 20, y + 104, "Repeat delay", value);
    st_button(x + w - 104, y + 90, 32, 24, "-", ST_ID_INPUT_DELAY_MINUS, 0,
              delay > 100);
    st_button(x + w - 64, y + 90, 32, 24, "+", ST_ID_INPUT_DELAY_PLUS, 0,
              delay < 2000);

    snprintf(value, sizeof(value), "%d /s", rate);
    st_kv(x + 20, y + 140, "Repeat rate", value);
    st_button(x + w - 104, y + 126, 32, 24, "-", ST_ID_INPUT_RATE_MINUS, 0,
              rate > 1);
    st_button(x + w - 64, y + 126, 32, 24, "+", ST_ID_INPUT_RATE_PLUS, 0,
              rate < 100);

    if (!live)
        st_small(x + 20, y + 186,
                 "XKB controls are unavailable on this display.", ui_yellow());
    else
        st_small(x + 20, y + 186,
                 "Changes apply immediately and persist in xenus.keyboard.",
                 st_muted());
}

static void st_sound(int x, int y, int w)
{
    xenus_core_hardware_t hw;
    int ok = xenus_core_hardware(&hw, 0) == XENUS_CORE_OK;
    char value[96];

    st_card(x, y, w, 190);
    st_small(x + 20, y + 22, "AUDIO", st_muted());
    if (ok && hw.volume == XENUS_HW_UNKNOWN) {
        st_text(x + 20, y + 58, "Audio state has not been probed yet.",
                cfg.col_panel_fg);
        st_small(x + 20, y + 84,
                 "The host bridge can take a moment; probing is opt-in so "
                 "Settings navigation stays instant.",
                 st_muted());
        st_button(x + 20, y + 116, 140, 32, "Detect audio",
                  ST_ID_SOUND_DETECT, 0, 1);
    } else if (!ok || hw.volume != XENUS_HW_AVAILABLE) {
        st_text(x + 20, y + 58, "No controllable audio device detected.",
                cfg.col_panel_fg);
        st_small(x + 20, y + 84,
                 "XENUS does not fabricate a volume control when the host "
                 "does not expose one.",
                 st_muted());
    } else {
        snprintf(value, sizeof(value), "%d%%%s", hw.volume_percent,
                 hw.muted ? " (muted)" : "");
        st_kv(x + 20, y + 54, "Output volume", value);
        st_button(x + w - 104, y + 40, 32, 24, "-", ST_ID_SOUND_MINUS, 0,
                  hw.volume_controllable && hw.volume_percent > 0);
        st_button(x + w - 64, y + 40, 32, 24, "+", ST_ID_SOUND_PLUS, 0,
                  hw.volume_controllable && hw.volume_percent < 100);
        st_toggle_row(x + 20, y + 78, w - 48, ST_ID_SOUND_MUTE, "Mute output",
                      "Silence all audio while keeping the current level.",
                      hw.muted);
        st_small(x + 20, y + 160, "Backend: UCore hardware probe (no daemon).",
                 st_muted());
    }
}

static void st_applications(int x, int y, int w)
{
    char value[128];
    xenus_core_app_t apps[8];
    int n = xenus_core_apps(apps, 8);

    st_card(x, y, w, 180);
    st_small(x + 20, y + 22, "APPLICATIONS", st_muted());
    snprintf(value, sizeof(value), "%d menu entries", sc.menu_item_count);
    st_kv(x + 20, y + 52, "Installed", value);
    st_kv(x + 20, y + 76, "Default browser",
          apps_browser() && *apps_browser() ? apps_browser() : "not detected");
    snprintf(value, sizeof(value), "%d", n > 0 ? n : 0);
    st_kv(x + 20, y + 100, "UCore app records", value);
    st_button(x + 20, y + 126, 130, 32, "Rescan applications",
              ST_ID_APPS_REFRESH, 0, 1);
    st_small(x + 166, y + 146,
             "Reads XDG desktop entries; external terminals stay supported.",
             st_muted());
}

static const char *st_dns_text(const xenus_status_info_t *st, char *buf,
                               size_t size)
{
    int i;
    size_t used = 0;

    if (!st->dns_count) {
        snprintf(buf, size, "none");
        return buf;
    }
    buf[0] = '\0';
    for (i = 0; i < st->dns_count && used + 2 < size; i++) {
        int n = snprintf(buf + used, size - used, "%s%s",
                         i ? ", " : "", st->dns[i]);

        if (n < 0)
            break;
        used += (size_t)n;
    }
    return buf;
}

static void st_powernet(int x, int y, int w)
{
    const xenus_status_info_t *st = status_snapshot();
    char value[200];
    char dns[200];
    int i;

    st_card(x, y, w, 186);
    st_small(x + 20, y + 22, "NETWORK", st_muted());
    st_button(x + w - 120, y + 12, 100, 26, "Refresh",
              ST_ID_NET_REFRESH, 0, 1);
    snprintf(value, sizeof(value), "%d up / %d total", st->up_count,
             st->iface_count);
    st_kv(x + 20, y + 50, "Interfaces",
          st->iface_count ? value : "none visible");
    if (st->iface_count) {
        int idx = 0;

        for (i = 0; i < st->iface_count; i++) {
            if (st->ifaces[i].up) {
                idx = i;
                break;
            }
        }
        snprintf(value, sizeof(value), "%s %s%s", st->ifaces[idx].name,
                 st->ifaces[idx].address[0] ? st->ifaces[idx].address
                                            : "(no address)",
                 st->ifaces[idx].wireless ? " · wireless" : "");
        st_kv(x + 20, y + 74, "Primary link", value);
    } else {
        st_kv(x + 20, y + 74, "Primary link", "unavailable");
    }
    st_kv(x + 20, y + 98, "Default route",
          st->default_route ? st->default_iface : "none");
    if (st->hw_valid && st->hw.wifi != XENUS_HW_UNAVAILABLE) {
        snprintf(value, sizeof(value), "%s%s%s",
                 st->hw.wifi_ssid[0] ? st->hw.wifi_ssid : "no SSID",
                 st->hw.wifi_iface[0] ? " on " : "",
                 st->hw.wifi_iface);
        if (!st->hw.wifi_on)
            snprintf(value, sizeof(value), "%s", "Wi-Fi off");
    } else {
        snprintf(value, sizeof(value), "%s", "not exposed by host");
    }
    st_kv(x + 20, y + 122, "Wi-Fi", value);
    st_kv(x + 20, y + 146, "DNS", st_dns_text(st, dns, sizeof(dns)));
    st_small(x + 20, y + 172,
             "Link state is reported only; IP configuration stays with the host.",
             st_muted());

    y += 200;
    st_card(x, y, w, 176);
    st_small(x + 20, y + 22, "POWER", st_muted());
    if (st->hw_valid && st->hw.battery == XENUS_HW_AVAILABLE) {
        snprintf(value, sizeof(value), "%d%%%s%s", st->hw.battery_percent,
                 st->hw.battery_status[0] ? " · " : "",
                 st->hw.battery_status);
    } else {
        snprintf(value, sizeof(value), "%s", "not exposed by host");
    }
    st_kv(x + 20, y + 50, "Battery", value);
    st_kv(x + 20, y + 74, "CPU governor",
          st->governor[0] ? st->governor : "not exposed");
    st_kv(x + 20, y + 98, "Suspend",
          st->suspend_available ? "advertised by host kernel"
                                : "not available");

    if (st->governor_count > 0) {
        int bw = 118;

        for (i = 0; i < st->governor_count && i < 4; i++) {
            st_button(x + 20 + i * (bw + 8), y + 112, bw, 28,
                      st->governors[i], ST_ID_GOV_BASE + i,
                      strcmp(st->governors[i], st->governor) == 0,
                      st->governor_writable);
        }
        st_small(x + 20, y + 162,
                 st->governor_writable
                     ? "Writes sysfs cpufreq policy0; the host may reject it."
                     : "CPU governor is read-only on this host.",
                 st_muted());
    } else {
        st_small(x + 20, y + 128,
                 "No cpufreq interface is exposed; power stays host-managed.",
                 st_muted());
    }
}

static void st_system(int x, int y, int w){
    xenus_core_hardware_t hw;
    const xenus_core_sysinfo_t *si = xenus_core_sysinfo();
    char value[128];
    int ok = xenus_core_hardware(&hw, 0) == XENUS_CORE_OK;

    st_card(x, y, w, 190);
    st_small(x + 20, y + 22, "SYSTEM", st_muted());
    if (si) {
        st_kv(x + 20, y + 50, "OS", si->os);
        st_kv(x + 20, y + 74, "Kernel", si->kernel);
        st_kv(x + 20, y + 98, "Architecture", si->arch);
        snprintf(value, sizeof(value), "%d", si->cpus);
        st_kv(x + 20, y + 122, "CPUs", value);
    } else {
        st_text(x + 20, y + 54, "System information unavailable.",
                cfg.col_panel_fg);
    }
    if (ok) {
        snprintf(value, sizeof(value), "%s%s%d%%",
                 hw.battery == XENUS_HW_AVAILABLE ? "battery " : "battery n/a",
                 hw.battery_status[0] ? " " : "", hw.battery_percent);
        st_small(x + 20, y + 156, value, st_muted());
    }

    y += 204;
    st_card(x, y, w, 108);
    st_small(x + 20, y + 22, "SESSION", st_muted());
    st_button(x + 20, y + 52, 150, 32, "Restart Session",
              ST_ID_SESSION_RESTART, 0, 1);
    st_button(x + 182, y + 52, 160, 32, "Shut Down Session",
              ST_ID_SESSION_SHUTDOWN, 0, 1);
    st_small(x + 20, y + 96,
             "Restarts XENUS only; it never reboots Android or Linux.",
             st_muted());
}

static void st_security(int x, int y, int w)
{
    xenus_security_status_t st;
    xenus_security_features_t feat;
    int confirm = 1, restore = 0, autostart = 1;
    char value[192];

    memset(&st, 0, sizeof(st));
    memset(&feat, 0, sizeof(feat));
    (void)xenus_security_status(&st);
    (void)xenus_security_features(&feat);
    if (xenus_channels_ready()) {
        xenus_channels_get_bool(XENUS_CH_SECURITY, "confirm_delete", &confirm);
        xenus_channels_get_bool(XENUS_CH_SESSION, "restore_apps", &restore);
        xenus_channels_get_bool(XENUS_CH_SESSION, "autostart", &autostart);
    }

    st_card(x, y, w, 150);
    st_small(x + 20, y + 22, "SECURITY CENTER", st_muted());
    snprintf(value, sizeof(value), "%s  |  score %d/100", st.headline,
             st.score);
    st_kv(x + 20, y + 50, "Protection", value);
    snprintf(value, sizeof(value), "%d tracked  |  %d trusted  |  %d blocked",
             st.tracked_apps, st.trusted_apps, st.blocked_apps);
    st_kv(x + 20, y + 74, "Applications", value);
    snprintf(value, sizeof(value), "Access control %s  |  Sandbox %s",
             st.policy_active ? "active" : "off",
             xenus_feature_state_name(feat.sandbox));
    st_kv(x + 20, y + 98, "Enforcement", value);
    st_button(x + 20, y + 112, 180, 28, "Open Security Center",
              ST_ID_OPEN_SECURITY, 0, 1);

    y += 164;
    st_card(x, y, w, 230);
    st_small(x + 20, y + 22, "BEHAVIOUR", st_muted());
    st_toggle_row(x + 20, y + 34, w - 48, ST_ID_SEC_CONFIRM,
                  "Confirm delete",
                  "Ask before removing files in the File Manager.", confirm);
    st_toggle_row(x + 20, y + 76, w - 48, ST_ID_SEC_RESTORE,
                  "Restore applications",
                  "Allow session application restoration after an explicit opt-in.",
                  restore);
    st_toggle_row(x + 20, y + 118, w - 48, ST_ID_SEC_AUTOSTART,
                  "XDG autostart",
                  "Launch ~/.config/autostart and /etc/xdg/autostart entries.",
                  autostart);
    st_small(x + 20, y + 186,
             "Permissions, trust, policy and audit live in Security Center.",
             st_muted());
}

static void st_about(int x, int y, int w)
{
    char value[128];
    const xenus_core_sysinfo_t *si = xenus_core_sysinfo();

    st_card(x, y, w, 180);
    st_small(x + 20, y + 22, "XENUS", st_muted());
    st_bold(x + 20, y + 58, "XENUS Desktop", cfg.col_panel_fg);
    st_small(x + 20, y + 80, "Lightweight modular desktop environment.",
             st_muted());
    st_kv(x + 20, y + 110, "Shell version", XENUS_VERSION);
    snprintf(value, sizeof(value), "%s", xenus_core_version());
    st_kv(x + 20, y + 134, "UCore version", value);
    st_kv(x + 20, y + 158, "App API", XENUS_API_VERSION_STRING);

    y += 194;
    st_card(x, y, w, 130);
    st_small(x + 20, y + 22, "RUNTIME", st_muted());
    snprintf(value, sizeof(value), "%d x %d", sc.sw, sc.sh);
    st_kv(x + 20, y + 50, "Display", value);
    if (si) {
        snprintf(value, sizeof(value), "%s", si->hostname);
        st_kv(x + 20, y + 74, "Host", value);
        snprintf(value, sizeof(value), "%lu MB", si->mem_total_mb);
        st_kv(x + 20, y + 98, "Memory", value);
    }
    st_small(x + 20, y + 122,
             "Built with C11, POSIX and a Rust UCore. No telemetry.",
             st_muted());
}

static void st_android_clean(char *dst, size_t size, const char *src)
{
    size_t n = 0;

    if (!dst || size == 0)
        return;
    if (!src)
        src = "";
    while (*src && n + 1 < size) {
        unsigned char c = (unsigned char)*src++;

        if (c < 0x20 || c == 0x7f) {
            if (c == '\n' || c == '\r' || c == '\t')
                dst[n++] = ' ';
            continue;
        }
        dst[n++] = (char)c;
    }
    dst[n] = '\0';
}

static void st_android_cb(int request_id, int service,
                          const xenus_android_result_t *r, void *user)
{
    char detail[XENUS_ANDROID_ERROR_MAX];

    (void)request_id;
    (void)user;
    if (!r)
        return;
    detail[0] = '\0';
    if (r->status == XENUS_ANDROID_RESULT_SUCCESS) {
        if (service == XENUS_ANDROID_SVC_BATTERY) {
            static const char *const bstate[] = {
                "unknown", "charging", "discharging", "full",
                "not charging"
            };
            int bs = r->battery_status;

            if (bs < 0 || bs > 4)
                bs = 0;
            snprintf(st_android_msg, sizeof(st_android_msg),
                     "Battery: %d%% %s%s", r->battery_percent, bstate[bs],
                     r->battery_plugged ? " / plugged" : "");
        } else if (service == XENUS_ANDROID_SVC_AUDIO_VOLUME) {
            snprintf(st_android_msg, sizeof(st_android_msg),
                     "Audio output: %d%%%s", r->volume_percent,
                     r->volume_muted ? " / muted" : "");
        } else if (service == XENUS_ANDROID_SVC_VIBRATE) {
            snprintf(st_android_msg, sizeof(st_android_msg),
                     "Vibrate: request accepted by Termux:API.");
        } else {
            st_android_clean(detail, sizeof(detail), r->output);
            snprintf(st_android_msg, sizeof(st_android_msg), "%s: %s",
                     xenus_android_service_id(service),
                     detail[0] ? detail : "OK");
        }
    } else if (r->status == XENUS_ANDROID_RESULT_CONSENT_REQUIRED) {
        snprintf(st_android_msg, sizeof(st_android_msg),
                 "Consent required for %s.",
                 xenus_android_service_id(service));
    } else {
        st_android_clean(detail, sizeof(detail),
                         r->error[0] ? r->error : r->output);
        snprintf(st_android_msg, sizeof(st_android_msg), "%s: %s%s%.100s",
                 xenus_android_service_id(service),
                 xenus_android_result_name(r->status),
                 detail[0] ? " - " : "", detail);
    }
    if (st_open && st_win)
        st_draw();
}

static void st_android_submit(int service, const char *label,
                              const xenus_android_params_t *params)
{
    int id;

    snprintf(st_android_msg, sizeof(st_android_msg), "Requesting %s...",
             label);
    id = xenus_android_request(service, params, st_android_cb, NULL);
    if (id < 0) {
        snprintf(st_android_msg, sizeof(st_android_msg),
                 "%s request rejected (busy, unavailable or invalid "
                 "parameters).", label);
    }
    st_draw();
}

static void st_android(int x, int y, int w)
{
    const xenus_android_env_t *env = xenus_android_env();
    xenus_android_service_info_t info;
    char value[256];
    int i;

    /* Bridge / detection card. */
    st_card(x, y, w, 104);
    st_small(x + 20, y + 20, "TERMUX:API BRIDGE", st_muted());
    st_button(x + w - 20 - 92, y + 8, 92, 24, "Refresh",
              ST_ID_ANDROID_REFRESH, 0, 1);

    snprintf(value, sizeof(value), "%s%s%s",
             env->android ? "Android" : "Linux",
             env->termux ? " + Termux" : "",
             env->proot ? " + PRoot" : "");
    st_small(x + 20, y + 42, "Platform", st_muted());
    st_clip(x + 190, x + w - 20, y + 42, cfg.col_panel_fg, value);

    snprintf(value, sizeof(value), "%d/%d helpers%s",
             env->installed_services, XENUS_ANDROID_SVC_COUNT,
             env->helper_found ? "" : " - unavailable");
    st_small(x + 20, y + 61, "Services", st_muted());
    st_clip(x + 190, x + w - 20, y + 61, cfg.col_panel_fg, value);

    st_small_clip(x + 20, x + w - 20, y + 84, st_muted(),
                  env->helper_found ? env->helper_dir : env->helper_error);

    /* Live service probes + last async result. */
    {
        int ox = x;
        int oy = y + 114;
        xenus_android_service_info_t bi, vi, ti;
        int bx = ox + w - 20 - 310;

        st_card(ox, oy, w, 102);
        st_small(ox + 20, oy + 20, "SERVICES", st_muted());
        memset(&bi, 0, sizeof(bi));
        memset(&vi, 0, sizeof(vi));
        memset(&ti, 0, sizeof(ti));
        (void)xenus_android_service_get(XENUS_ANDROID_SVC_BATTERY, &bi);
        (void)xenus_android_service_get(XENUS_ANDROID_SVC_AUDIO_VOLUME, &vi);
        (void)xenus_android_service_get(XENUS_ANDROID_SVC_VIBRATE, &ti);
        st_button(bx, oy + 8, 98, 24, "Battery",
                  ST_ID_ANDROID_BATTERY, 0, bi.available);
        st_button(bx + 106, oy + 8, 98, 24, "Audio info",
                  ST_ID_ANDROID_VOLUME, 0, vi.available);
        st_button(bx + 212, oy + 8, 98, 24, "Vibrate",
                  ST_ID_ANDROID_VIBRATE, 0, ti.available);
        if (env->api_app == 1) {
            st_small_clip(ox + 20, ox + w - 20, oy + 42, st_muted(),
                          "Termux:API app visible; Android permissions are "
                          "learned from real API responses.");
        } else {
            st_small_clip(ox + 20, ox + w - 20, oy + 42, st_muted(),
                          "Termux:API app not visible from PRoot; API "
                          "responses still report missing permissions.");
        }
        st_small_clip(ox + 20, ox + w - 20, oy + 64, st_muted(),
                      "Battery, audio and vibration use non-blocking "
                      "background requests.");
        st_small_clip(ox + 20, ox + w - 20, oy + 86, ui_yellow(),
                      st_android_msg[0] ? st_android_msg :
                      "No service request sent yet.");
    }

    /* Sensitive access policy toggles (persisted, default ASK). */
    {
        int oy = y + 226;

        st_card(x, oy, w, 146);
        st_small(x + 20, oy + 20, "SENSITIVE ACCESS - USER POLICY",
                 st_muted());
        for (i = 0; i < ST_ANDROID_SENSITIVE_COUNT; i++) {
            int svc = st_android_sensitive[i];
            int col = i / 5;
            int row = i % 5;
            int col_w = (w - 40 - 12) / 2;
            int cx = x + 20 + col * (col_w + 12);
            int ry = oy + 34 + row * 21;
            int pol = xenus_android_get_policy(svc);
            static const char *const pname[] = { "Ask", "Allow", "Deny" };

            (void)xenus_android_service_get(svc, &info);
            st_small_clip(cx, cx + col_w - 62, ry + 14, st_muted(),
                          info.label ? info.label :
                          xenus_android_service_id(svc));
            st_button(cx + col_w - 58, ry, 58, 20,
                      pname[pol >= 0 && pol <= 2 ? pol : 0],
                      ST_ID_ANDROID_POLICY_BASE + i,
                      pol == XENUS_ANDROID_POLICY_ALLOW, 1);
        }
    }
}

static void st_placeholder(int x, int y, int w)
{
    int card_h = 176;
    int tile = 48;
    const char *badge = "LATER PHASE";
    int bw = text_width_small(badge) + 20;
    int bx = x + w - bw - 18;

    st_card(x, y, w, card_h);
    ui_round_fill(st_win, x + 20, y + 24, tile, tile, 12,
                  ui_mix(ui_accent(), st_surface(),
                         cfg.theme ? 20 : 28));
    ui_round_outline(st_win, x + 20, y + 24, tile, tile, 12,
                     ui_mix(ui_accent(), st_surface(), 45));
    st_icon(st_page, x + 20 + tile / 2, y + 24 + tile / 2, 22, ui_accent());

    st_bold(x + 86, y + 46, st_page_names[st_page], cfg.col_panel_fg);
    st_clip(x + 86, x + w - 24, y + 70, st_muted(),
            st_page_blurbs[st_page]);

    ui_round_fill(st_win, bx, y + 18, bw, 20, 10,
                  ui_mix(ui_accent(), st_surface(), cfg.theme ? 16 : 22));
    st_small(bx + 10, y + 32, badge, ui_accent());

    st_small(x + 20, y + card_h - 22,
             "This page becomes available in a later phase.", st_muted());

    y += card_h + 16;
    st_card(x, y, w, 150);
    st_small(x + 20, y + 24, "ALREADY LIVE", st_muted());
    st_small(x + 20, y + 52, "Personalization: theme and wallpaper",
             cfg.col_panel_fg);
    st_small(x + 20, y + 78, "Desktop: menu bar, taskbar and motion",
             cfg.col_panel_fg);
    st_small(x + 20, y + 104, "Persistence: Phase 2 Config Manager",
             cfg.col_panel_fg);
}

static void st_content(void)
{
    int x = ST_SIDE + ST_PAD;
    int y = ST_TITLE + 22;
    int w = ST_W - x - ST_PAD;

    st_heading(x, y, w);
    y += 94;
    if (st_page == ST_PAGE_PERSONALIZATION)
        st_personalization(x, y, w);
    else if (st_page == ST_PAGE_DESKTOP)
        st_desktop(x, y, w);
    else if (st_page == ST_PAGE_DISPLAY)
        st_display(x, y, w);
    else if (st_page == ST_PAGE_INPUT)
        st_input(x, y, w);
    else if (st_page == ST_PAGE_SOUND)
        st_sound(x, y, w);
    else if (st_page == ST_PAGE_APPLICATIONS)
        st_applications(x, y, w);
    else if (st_page == ST_PAGE_SYSTEM)
        st_system(x, y, w);
    else if (st_page == ST_PAGE_POWERNET)
        st_powernet(x, y, w);
    else if (st_page == ST_PAGE_SECURITY)
        st_security(x, y, w);
    else if (st_page == ST_PAGE_ANDROID)
        st_android(x, y, w);
    else if (st_page == ST_PAGE_ABOUT)
        st_about(x, y, w);
    else
        st_placeholder(x, y, w);

    if (st_status[0])
        st_small_clip(x, x + w, ST_H - 58,
                      ui_yellow(), st_status);
    st_small(x, ST_H - 28,
             "Esc closes  |  Up/Down navigates  |  Alt+I toggles Settings",
             st_muted());
}

static void st_draw(void)
{
    if (!st_win)
        return;
    st_nhits = 0;
    XSetForeground(sc.dpy, sc.gc, cfg.col_panel_bg);
    XFillRectangle(sc.dpy, st_win, sc.gc, 0, 0, ST_W, ST_H);
    st_title();
    st_sidebar();
    st_content();
    XFlush(sc.dpy);
}

/* --------------------------------------------------------------- actions */

static void st_select_page(int page)
{
    if (page < 0)
        page = ST_PAGE_COUNT - 1;
    if (page >= ST_PAGE_COUNT)
        page = 0;
    if (page == st_page)
        return;
    st_page = page;
    st_status[0] = '\0';
    if (st_page == ST_PAGE_ANDROID)
        xenus_android_refresh_detection();
    st_draw();
}

static void st_relayout(void)
{
    int top = reserve_top();
    int bottom = sc.sh - reserve_bottom();

    if (!st_win)
        return;
    if (st_y < top)
        st_y = top + 24;
    if (st_y + ST_H > bottom - 8)
        st_y = bottom - ST_H - 8;
    if (st_y < top)
        st_y = top;
    if (st_x + ST_W > sc.sw)
        st_x = sc.sw - ST_W;
    if (st_x < 0)
        st_x = 0;
    XMoveWindow(sc.dpy, st_win, st_x, st_y);
    XRaiseWindow(sc.dpy, st_win);
    focus_track(st_win);
}

static void st_apply_theme(int light)
{
    if (settings_prefs_set_theme(light) != 0) {
        st_error_status("Theme not saved");
        return;
    }
    st_set_status(light ? "Light theme applied and saved."
                        : "Dark theme applied and saved.");
    shell_refresh_theme();
}

static void st_apply_panel_height(int delta)
{
    int target = menubar_h() + delta;

    if (target < 20)
        target = 20;
    if (target > 40)
        target = 40;
    if (target == menubar_h()) {
        st_set_status("Menu bar is already at the limit.");
        st_draw();
        return;
    }
    if (settings_prefs_set_panel_height(target) != 0) {
        st_error_status("Panel preference not saved");
        st_draw();
        return;
    }
    panel_reconfigure();
    desktop_refresh();
    st_relayout();
    snprintf(st_status, sizeof(st_status), "Menu bar height set to %d px.",
             target);
    st_draw();
}

static void st_apply_wallpaper(const char *path)
{
    int rc;

    if (settings_prefs_set_wallpaper(path) != 0) {
        st_error_status("Wallpaper not saved");
        return;
    }
    if (path && *path) {
        rc = wallpaper_set(path);
        if (rc != 0) {
            st_error_status(wallpaper_last_error());
            return;
        }
        st_set_status("Wallpaper applied and saved.");
    } else {
        (void)wallpaper_clear();
        st_set_status("Gradient wallpaper restored.");
    }
    shell_refresh_theme();
}

static void st_preview_wallpaper(void)
{
    const char *path = wall_selected();

    if (!path)
        return;
    if (!apps_have("feh")) {
        st_set_status("Install feh to preview wallpaper images.");
        st_draw();
        return;
    }
    wallpaper_apply_path(path, 0);
    snprintf(st_status, sizeof(st_status), "Previewing %s (not saved).",
             wall_base(path));
    st_draw();
}

static void st_action(int id)
{
    switch (id) {
    case ST_ID_THEME_DARK:
        st_apply_theme(0);
        break;
    case ST_ID_THEME_LIGHT:
        st_apply_theme(1);
        break;
    case ST_ID_WALL_PREV:
        if (st_wall_page > 0) {
            st_wall_page--;
            st_wall_sel = st_wall_page * ST_WALL_ROWS;
            st_draw();
        }
        break;
    case ST_ID_WALL_NEXT:
        if ((st_wall_page + 1) * ST_WALL_ROWS < st_wall_count) {
            st_wall_page++;
            st_wall_sel = st_wall_page * ST_WALL_ROWS;
            st_draw();
        }
        break;
    case ST_ID_WALL_PREVIEW:
        st_preview_wallpaper();
        break;
    case ST_ID_WALL_APPLY: {
        const char *path = wall_selected();

        if (path)
            st_apply_wallpaper(path);
        break;
    }
    case ST_ID_WALL_CLEAR:
        st_apply_wallpaper("");
        break;
    case ST_ID_PANEL_MINUS:
        st_apply_panel_height(-4);
        break;
    case ST_ID_PANEL_PLUS:
        st_apply_panel_height(4);
        break;
    case ST_ID_CLOCK:
        if (settings_prefs_set_show_clock(!cfg.show_clock) != 0)
            st_error_status("Clock preference not saved");
        else {
            panel_update();
            st_set_status(cfg.show_clock ? "Clock shown." : "Clock hidden.");
            st_draw();
        }
        break;
    case ST_ID_TRAY:
        if (settings_prefs_set_show_tray(!cfg.show_tray) != 0)
            st_error_status("Tray preference not saved");
        else {
            panel_update();
            st_set_status(cfg.show_tray ? "System tray shown."
                                        : "System tray hidden.");
            st_draw();
        }
        break;
    case ST_ID_ANIM:
        if (settings_prefs_set_animations(!cfg.animations) != 0)
            st_error_status("Animation preference not saved");
        else {
            dock_animations_changed();
            st_set_status(cfg.animations
                              ? "Desktop animations enabled."
                              : "Desktop animations disabled.");
            st_draw();
        }
        break;
    case ST_ID_DESKTOP_APPS:
        if (settings_prefs_set_desktop_apps(!cfg.desktop_apps) != 0)
            st_error_status("Desktop icon preference not saved");
        else {
            desktop_refresh();
            st_set_status(cfg.desktop_apps
                              ? "Desktop application icons shown."
                              : "Desktop application icons hidden.");
            st_draw();
        }
        break;
    case ST_ID_INPUT_DELAY_MINUS:
    case ST_ID_INPUT_DELAY_PLUS: {
        int delay = 250, rate = 25;
        char layout[64];

        st_input_query(&delay, &rate, layout, sizeof(layout));
        delay += (id == ST_ID_INPUT_DELAY_PLUS) ? 25 : -25;
        if (delay < 100) delay = 100;
        if (delay > 2000) delay = 2000;
        st_input_apply(delay, rate);
        st_set_status("Keyboard repeat delay applied.");
        st_draw();
        break;
    }
    case ST_ID_INPUT_RATE_MINUS:
    case ST_ID_INPUT_RATE_PLUS: {
        int delay = 250, rate = 25;
        char layout[64];

        st_input_query(&delay, &rate, layout, sizeof(layout));
        rate += (id == ST_ID_INPUT_RATE_PLUS) ? 1 : -1;
        if (rate < 1) rate = 1;
        if (rate > 100) rate = 100;
        st_input_apply(delay, rate);
        st_set_status("Keyboard repeat rate applied.");
        st_draw();
        break;
    }
    case ST_ID_GRAPHICS_BASE:
    case ST_ID_GRAPHICS_BASE + 1:
    case ST_ID_GRAPHICS_BASE + 2:
    case ST_ID_GRAPHICS_BASE + 3:
    case ST_ID_GRAPHICS_BASE + 4:
    case ST_ID_GRAPHICS_BASE + 5: {
        int idx = id - ST_ID_GRAPHICS_BASE;
        int en = cfg.graphics_engine;
        int ad = cfg.graphics_adaptive;
        int sp = cfg.graphics_spatial;
        int te = cfg.graphics_temporal;
        int in = cfg.graphics_interpolation;
        int pa = cfg.graphics_pacing;

        if (idx == 3) {
            st_set_status(graphics_engine_unavailable_reason(
                GE_FEATURE_TEMPORAL_UPSCALING));
            st_draw();
            break;
        }
        if (idx > 0 && !en) {
            st_set_status("Enable Graphics Engine first.");
            st_draw();
            break;
        }
        switch (idx) {
        case 0: en = !en; break;
        case 1:
        case 2: {
            /* Legacy hidden spatial id remains an alias for the combined
               adaptive-wallpaper switch.  Never persist a half state. */
            int next = !(ad && sp);

            ad = next;
            sp = next;
            break;
        }
        case 4: in = !in; break;
        case 5: pa = !pa; break;
        default: break;
        }
        if (settings_prefs_set_graphics(en, ad, sp, te, in, pa) != 0) {
            st_error_status("Graphics preferences not saved");
            st_draw();
            break;
        }
        graphics_apply_config();
        shell_refresh_theme();
        st_set_status("Graphics Engine settings applied.");
        st_draw();
        break;
    }
    case ST_ID_DISPLAY_MODE_BASE:
    case ST_ID_DISPLAY_MODE_BASE + 1:
    case ST_ID_DISPLAY_MODE_BASE + 2:
    case ST_ID_DISPLAY_MODE_BASE + 3: {
        static const char *keys[4] = { "fill", "fit", "center", "stretch" };
        int mode = id - ST_ID_DISPLAY_MODE_BASE;

        if (xenus_channels_ready()) {
            if (xenus_channels_set_string(XENUS_CH_DISPLAY, "wallpaper_mode",
                                          keys[mode]) != XENUS_OK ||
                xenus_channels_save() != XENUS_OK) {
                st_error_status("Wallpaper mode not saved");
                break;
            }
        }
        if (wallpaper_set_mode(mode) != 0 &&
            wallpaper_current_path()[0]) {
            st_error_status(wallpaper_last_error());
            break;
        }
        st_set_status("Wallpaper scaling updated.");
        st_draw();
        break;
    }
    case ST_ID_SOUND_DETECT: {
        xenus_core_hardware_t hw;

        if (xenus_core_hardware(&hw, 1) != XENUS_CORE_OK) {
            st_error_status("Audio probe failed");
            break;
        }
        st_set_status(hw.volume == XENUS_HW_AVAILABLE
                          ? "Audio device detected."
                          : "No controllable audio device was found.");
        st_draw();
        break;
    }
    case ST_ID_SOUND_MINUS:
    case ST_ID_SOUND_PLUS: {
        xenus_core_hardware_t hw;
        int v;

        if (xenus_core_hardware(&hw, 0) != XENUS_CORE_OK ||
            hw.volume != XENUS_HW_AVAILABLE || !hw.volume_controllable) {
            st_error_status("Audio control is unavailable");
            break;
        }
        v = hw.volume_percent + (id == ST_ID_SOUND_PLUS ? 5 : -5);
        if (v < 0) v = 0;
        if (v > 100) v = 100;
        if (xenus_core_volume_set(v) != XENUS_CORE_OK) {
            st_error_status("The host rejected the volume change");
            break;
        }
        st_set_status("Output volume updated.");
        st_draw();
        break;
    }
    case ST_ID_SOUND_MUTE: {
        xenus_core_hardware_t hw;

        if (xenus_core_hardware(&hw, 0) != XENUS_CORE_OK ||
            hw.volume != XENUS_HW_AVAILABLE) {
            st_error_status("Audio control is unavailable");
            break;
        }
        if (xenus_core_volume_mute(!hw.muted) != XENUS_CORE_OK) {
            st_error_status("The host rejected the mute change");
            break;
        }
        st_set_status(hw.muted ? "Output unmuted." : "Output muted.");
        st_draw();
        break;
    }
    case ST_ID_NET_REFRESH:
        status_invalidate();
        status_snapshot();
        st_set_status("Network and power status refreshed.");
        st_draw();
        break;
    case ST_ID_GOV_BASE:
    case ST_ID_GOV_BASE + 1:
    case ST_ID_GOV_BASE + 2:
    case ST_ID_GOV_BASE + 3: {
        const xenus_status_info_t *live = status_snapshot();
        int idx = id - ST_ID_GOV_BASE;
        char chosen[24];

        if (idx >= live->governor_count) {
            st_error_status("That CPU governor is no longer available.");
            break;
        }
        snprintf(chosen, sizeof(chosen), "%s", live->governors[idx]);
        if (status_set_governor(chosen) == 0) {
            st_set_status("CPU governor changed.");
            panel_update();
        } else {
            st_error_status(status_last_error());
        }
        st_draw();
        break;
    }
    case ST_ID_APPS_REFRESH:
        apps_scan();
        panel_update();
        desktop_refresh();
        st_set_status("Application list refreshed.");
        st_draw();
        break;
    case ST_ID_SESSION_RESTART:
        settings_hide();
        session_logout_dialog_show();
        break;
    case ST_ID_SESSION_SHUTDOWN:
        settings_hide();
        session_logout_dialog_show();
        break;
    case ST_ID_SEC_CONFIRM:
    case ST_ID_SEC_RESTORE:
    case ST_ID_SEC_AUTOSTART: {
        const char *ch = id == ST_ID_SEC_RESTORE || id == ST_ID_SEC_AUTOSTART
                             ? XENUS_CH_SESSION : XENUS_CH_SECURITY;
        const char *key = id == ST_ID_SEC_CONFIRM ? "confirm_delete"
            : id == ST_ID_SEC_RESTORE ? "restore_apps" : "autostart";
        int v = 1;

        if (xenus_channels_ready()) {
            xenus_channels_get_bool(ch, key, &v);
            if (xenus_channels_set_bool(ch, key, !v) != XENUS_OK ||
                xenus_channels_save() != XENUS_OK) {
                st_error_status("Security preference not saved");
                break;
            }
        }
        st_set_status("Security preference updated.");
        st_draw();
        break;
    }
    case ST_ID_OPEN_SECURITY:
        settings_hide();
        security_gui_toggle();
        break;
    case ST_ID_OPEN_SYSTEM:
        settings_hide();
        system_center_toggle();
        break;
    case ST_ID_ANDROID_REFRESH:
        xenus_android_refresh_detection();
        st_set_status("Termux:API detection refreshed.");
        st_draw();
        break;
    case ST_ID_ANDROID_BATTERY:
        st_android_submit(XENUS_ANDROID_SVC_BATTERY, "battery", NULL);
        break;
    case ST_ID_ANDROID_VOLUME: {
        xenus_android_params_t p;

        memset(&p, 0, sizeof(p));
        p.action = XENUS_ANDROID_ACT_GET;
        st_android_submit(XENUS_ANDROID_SVC_AUDIO_VOLUME, "audio volume",
                          &p);
        break;
    }
    case ST_ID_ANDROID_VIBRATE: {
        xenus_android_params_t p;

        memset(&p, 0, sizeof(p));
        p.value = 120;
        st_android_submit(XENUS_ANDROID_SVC_VIBRATE, "vibration", &p);
        break;
    }
    default:
        if (id >= ST_ID_ANDROID_POLICY_BASE &&
            id < ST_ID_ANDROID_POLICY_BASE + ST_ANDROID_SENSITIVE_COUNT) {
            int svc = st_android_sensitive[id - ST_ID_ANDROID_POLICY_BASE];
            int cur = xenus_android_get_policy(svc);
            int next = cur == XENUS_ANDROID_POLICY_ASK
                ? XENUS_ANDROID_POLICY_ALLOW
                : cur == XENUS_ANDROID_POLICY_ALLOW
                ? XENUS_ANDROID_POLICY_DENY : XENUS_ANDROID_POLICY_ASK;

            if (xenus_android_set_policy(svc, next) != XENUS_ANDROID_OK) {
                snprintf(st_android_msg, sizeof(st_android_msg),
                         "Policy for %s not saved.",
                         xenus_android_service_id(svc));
            } else {
                snprintf(st_android_msg, sizeof(st_android_msg),
                         "%s access set to %s.",
                         xenus_android_service_id(svc),
                         xenus_android_policy_name(next));
            }
            st_draw();
            break;
        }
        if (id >= ST_ID_WALL_ITEM_BASE &&
            id < ST_ID_WALL_ITEM_BASE + ST_WALL_ROWS) {
            int idx = st_wall_page * ST_WALL_ROWS +
                      (id - ST_ID_WALL_ITEM_BASE);

            if (idx >= 0 && idx < st_wall_count) {
                st_wall_sel = idx;
                st_draw();
            }
        }
        break;
    }
}

/* ---------------------------------------------------------------- public */

void settings_show(void)
{
    if (!st_win) {
        XSetWindowAttributes wa;

        wa.override_redirect = True;
        wa.background_pixel = cfg.col_panel_bg;
        wa.event_mask = ExposureMask | ButtonPressMask | PointerMotionMask |
                        ButtonReleaseMask | KeyPressMask;
        st_x = (sc.sw - ST_W) / 2;
        if (st_x < 0)
            st_x = 0;
        st_y = reserve_top() + 24;
        if (st_y + ST_H > sc.sh - reserve_bottom() - 8)
            st_y = sc.sh - reserve_bottom() - ST_H - 8;
        if (st_y < reserve_top())
            st_y = reserve_top();
        st_win = XCreateWindow(sc.dpy, sc.root, st_x, st_y, ST_W, ST_H, 0,
                               CopyFromParent, InputOutput, CopyFromParent,
                               CWOverrideRedirect | CWBackPixel | CWEventMask,
                               &wa);
        XStoreName(sc.dpy, st_win, "XENUS Settings");
        ui_shape_round(st_win, ST_W, ST_H, 14);
    }
    settings_prefs_reload();
    st_input_cached = 0;
    xenus_android_refresh_detection();
    wall_scan();
    st_status[0] = '\0';
    st_open = 1;
    st_hover = -1;
    XMapRaised(sc.dpy, st_win);
    focus_track(st_win);
    taskbar_register(st_win, TASK_APP_SETTINGS, "Settings");
    taskbar_set_hidden(st_win, 0);
    panel_update();
    log_msg("settings show mapped win=0x%lx", (unsigned long)st_win);
    XFlush(sc.dpy);
    st_draw();
}

void settings_hide(void)
{
    if (!st_open)
        return;
    st_open = 0;
    st_hover = -1;
    focus_drop(st_win);
    if (sc.focused && !sc.focused->minimized)
        focus_track(sc.focused->win);
    taskbar_register(st_win, TASK_APP_SETTINGS, "Settings");
    taskbar_set_hidden(st_win, 1);
    panel_update();
    XUnmapWindow(sc.dpy, st_win);
    XFlush(sc.dpy);
    log_msg("settings hide");
}

void settings_close(void)
{
    if (st_win == None)
        return;
    if (st_open) {
        st_open = 0;
        st_hover = -1;
        focus_drop(st_win);
        XUnmapWindow(sc.dpy, st_win);
        XFlush(sc.dpy);
    }
    taskbar_unregister(st_win);
    panel_update();
    log_msg("settings close win=0x%lx", (unsigned long)st_win);
}

void settings_toggle(void)
{
    if (st_open)
        settings_close();
    else
        settings_show();
}

int settings_open(void)
{
    return st_open;
}

Window settings_window(void)
{
    return st_win;
}

void settings_redraw(void)
{
    if (st_open)
        st_draw();
}

void settings_cleanup(void)
{
    if (st_win != None) {
        taskbar_unregister(st_win);
        XDestroyWindow(sc.dpy, st_win);
        st_win = None;
    }
    st_open = 0;
    st_hover = -1;
}

/* --------------------------------------------------------------- events */

int settings_expose(XExposeEvent *ev)
{
    if (!st_win || ev->window != st_win)
        return 0;
    if (ev->count == 0)
        st_draw();
    return 1;
}

int settings_motion(XMotionEvent *ev)
{
    int found = -1;
    const StHit *h;

    if (!st_open || ev->window != st_win)
        return 0;
    h = st_hit_at((int)ev->x, (int)ev->y);
    if (h)
        found = h->id;
    if (found != st_hover) {
        st_hover = found;
        st_draw();
    }
    return 1;
}

int settings_button(XButtonEvent *ev)
{
    const StHit *h;
    int x, y;
    Window child = None;

    if (!st_open)
        return 0;

    if (ev->window == st_win) {
        x = (int)ev->x;
        y = (int)ev->y;
    } else if (ev->window == sc.root) {
        if (!XTranslateCoordinates(sc.dpy, sc.root, st_win,
                                   ev->x_root, ev->y_root,
                                   &x, &y, &child))
            return 0;
    } else {
        return 0;
    }

    if (x < 0 || y < 0 || x >= ST_W || y >= ST_H)
        return 0;

    focus_track(st_win);

    if (ev->button == Button4 || ev->button == Button5) {
        st_select_page(st_page + (ev->button == Button4 ? -1 : 1));
        return 1;
    }
    if (ev->button != Button1)
        return 1;

    if (y < ST_TITLE) {
        int cell = 21;
        int left = 6;

        if (x >= left && x < left + 3 * cell) {
            int light = (x - left) / cell;

            if (light == UI_LIGHT_CLOSE)
                settings_close();
            else if (light == UI_LIGHT_MIN)
                settings_hide();
        } else {
            selfdrag_window(st_win, ev, &st_x, &st_y, ST_W, ST_H);
        }
        return 1;
    }

    h = st_hit_at(x, y);
    if (!h)
        return 1;
    if (h->id >= ST_ID_CATEGORY &&
        h->id < ST_ID_CATEGORY + ST_PAGE_COUNT) {
        st_select_page(h->id - ST_ID_CATEGORY);
        return 1;
    }
    st_action(h->id);
    return 1;
}

void settings_key(XKeyEvent *ev)
{
    char tmp[8];
    KeySym sym = NoSymbol;

    if (!st_open)
        return;
    XLookupString(ev, tmp, sizeof(tmp) - 1, &sym, NULL);
    switch (sym) {
    case XK_Escape:
        settings_close();
        break;
    case XK_Up:
    case XK_Left:
        st_select_page(st_page - 1);
        break;
    case XK_Down:
    case XK_Right:
        st_select_page(st_page + 1);
        break;
    case XK_Tab:
        st_select_page(st_page + ((ev->state & ShiftMask) ? -1 : 1));
        break;
    case XK_ISO_Left_Tab:
        st_select_page(st_page - 1);
        break;
    case XK_Home:
        st_select_page(0);
        break;
    case XK_End:
        st_select_page(ST_PAGE_COUNT - 1);
        break;
    default:
        break;
    }
}
