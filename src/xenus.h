/*
 * XENUS - Solo Coding Desktop Environment
 * V0.2 - lightweight Xlib window manager / desktop environment
 */
#ifndef XENUS_H
#define XENUS_H

#include <X11/Xlib.h>
#include <X11/Xatom.h>
#include <X11/Xutil.h>
#include <X11/cursorfont.h>
#include <X11/keysym.h>

#include <signal.h>
#include <stddef.h>

#define XENUS_VERSION "0.2"
#define XENUS_NAME "xenus"

#define MAX_MENU_ITEMS 64
#define MAX_MENU_LABEL 64
#define MAX_MENU_CMD 256
#define MAX_PANEL_BTNS 256
#define MIN_CLIENT_SIZE 48
#define NAME_MAX_LEN 128
#define XENUS_WORKSPACES 4

/* drag modes */
#define DRAG_MOVE      0
#define DRAG_RESIZE    1
#define DIR_UP         1
#define DIR_DOWN       2
#define DIR_LEFT       4
#define DIR_RIGHT      8
#define DRAG_DIR_MASK  15

/* title bar buttons */
#define BTN_NONE 0
#define BTN_MIN  1
#define BTN_MAX  2
#define BTN_CLOSE 3

/* ------------------------------------------------------------------ config */

typedef struct {
    char label[MAX_MENU_LABEL];
    char cmd[MAX_MENU_CMD];
} MenuEntry;

typedef struct {
    int panel_top;              /* 1 = top panel, 0 = bottom panel */
    int panel_height;
    int border_width;
    int title_height;
    int focus_follows_mouse;
    int show_clock;
    int show_tray;
    int show_desktop_btn;
    int desktop_apps;               /* 1 = installed apps shown as icons */
    char clock_format[64];
    char clock_date_format[64];
    char terminal[128];
    char browser[128];
    char font[128];
    char config_path[512];
    char wallpaper[512];               /* image path, empty = gradient */
    int sandbox_memory_mb;             /* sandbox RAM ceiling (MiB) */
    int theme;                         /* 0 = dark, 1 = light */
    int accent;                        /* 0 blue, 1 silver, 2 graphite */
    int animations;                    /* 1 = subtle shell motion */

    /* XENUS Graphics Engine (gradient wallpaper canvas + shell motion) */
    int graphics_engine;                /* master switch */
    int graphics_adaptive;              /* reduced wallpaper canvas */
    int graphics_spatial;               /* bilinear upscale (needs adaptive) */
    int graphics_temporal;              /* requested temporal upscaling */
    int graphics_interpolation;         /* 120 Hz shell-motion tween sampling */
    int graphics_pacing;                /* shell-motion frame pacing */

    /* colour strings (parsed after the display is open) */
    char s_background[32];
    char s_wallpaper_top[32];
    char s_wallpaper_bottom[32];
    char s_border_focus[32];
    char s_border_unfocus[32];
    char s_title_bg[32];
    char s_title_bg_inactive[32];
    char s_title_fg[32];
    char s_title_fg_inactive[32];
    char s_title_hover[32];
    char s_close_hover[32];
    char s_panel_bg[32];
    char s_panel_fg[32];
    char s_btn_active[32];
    char s_btn_inactive[32];
    char s_btn_hover[32];
    char s_menu_bg[32];
    char s_menu_fg[32];
    char s_menu_sel[32];

    unsigned long col_background;
    unsigned long col_wallpaper_top;
    unsigned long col_wallpaper_bottom;
    unsigned long col_border_focus;
    unsigned long col_border_unfocus;
    unsigned long col_title_bg;
    unsigned long col_title_bg_inactive;
    unsigned long col_title_fg;
    unsigned long col_title_fg_inactive;
    unsigned long col_title_hover;
    unsigned long col_close_hover;
    unsigned long col_panel_bg;
    unsigned long col_panel_fg;
    unsigned long col_btn_active;
    unsigned long col_btn_inactive;
    unsigned long col_btn_hover;
    unsigned long col_menu_bg;
    unsigned long col_menu_fg;
    unsigned long col_menu_sel;

    MenuEntry menu[MAX_MENU_ITEMS];     /* pinned entries from the config */
    int menu_count;
} Config;

/* main.c: synchronise the generic Graphics Engine with the live Config. */
void graphics_apply_config(void);

/* ----------------------------------------------------------------- client */

/* geometry keyframes used by the motion engine (frame coordinates) */
typedef struct {
    int x0, y0, w0, h0;
    int x1, y1, w1, h1;
} MotionRect;

typedef struct {
    int x, y, w, h;
} MotionKey;

#define MOTION_KEYS 3

/*
 * Geometry motion state for shell-owned (non-Client) windows such as the
 * File Manager and Security Center.  They bypass manage(), so they cannot
 * use the client frame animation; this state lets them share the same
 * Motion Engine keyframes without duplicating the scheduler code.
 */
typedef struct {
    Window win;
    int x, y, w, h;             /* resting geometry */
    int shaped, radius;         /* shape the window while it moves */
    int has_pose;               /* a previous tween left a valid pose */
    int closing;                /* collapse-to-dock tween is in flight */
    int animating;
    MotionKey key[MOTION_KEYS];
    float split;
    int ease0, ease1;
    char app_key[96];
    void (*done)(void *ctx);
    void *done_ctx;
} WinFx;

typedef struct Client Client;
struct Client {
    Window win;                 /* application window */
    Window frame;               /* decoration frame */
    int x, y;                   /* frame position on screen */
    int w, h;                   /* client (content) size */
    int bw;                     /* frame border width */
    int title_h;
    int minimized;
    int maximized;
    int fullscreen;
    int sx, sy, sw, sh;         /* geometry saved while maximized */
    int hover_btn;
    int ignore_unmap;
    int workspace;              /* 0..XENUS_WORKSPACES-1 */
    int ws_hidden;              /* unmapped by a workspace switch */
    int closing;                /* close animation in flight */
    int focus_mix;              /* 0 = inactive, 100 = focused */
    int focus_from, focus_to;   /* focus cross-fade keyframes */
    MotionRect anim_rect;       /* geometry tween keyframes */
    MotionKey anim_key[MOTION_KEYS];
    int anim_nkeys;
    float anim_split;           /* 0..1 progress of the middle keyframe */
    int anim_ease0, anim_ease1;
    int geom_animating;         /* geometry tween owns the current pose */
    int has_fade;               /* fade_from -> fade_to during the tween */
    float fade_from, fade_to;
    char name[NAME_MAX_LEN];
    char app_class[64];         /* WM_CLASS res_class, for app grouping */
    char app_instance[64];      /* WM_CLASS res_name */
    Client *next;
};

/* ----------------------------------------------------------------- global */

typedef struct {
    Display *dpy;
    int screen;
    Window root;
    int sw, sh;
    int depth;
    Colormap cmap;
    Visual *visual;

    GC gc;
    XFontStruct *font;
    XFontStruct *font_bold;
    XFontStruct *font_small;
    XFontStruct *font_mono;
    int font_ascent;
    int font_descent;
    int font_height;
    int font_bold_ascent;
    int font_bold_descent;
    int font_small_ascent;
    int font_small_descent;
    int font_mono_ascent;
    int font_mono_descent;

    Atom atom_wm_protocols;
    Atom atom_wm_delete;
    Atom atom_wm_state;
    Atom atom_net_active;
    Atom atom_net_client_list;
    Atom atom_net_wm_name;
    Atom atom_utf8_string;
    Atom atom_net_wm_state;
    Atom atom_net_wm_state_fullscreen;
    Atom atom_net_supported;
    Atom atom_net_supporting_wm_check;
    Atom atom_xenus_task_list;
    Atom atom_net_wm_opacity;
    int composited;             /* _NET_WM_CM_Sn owner present */
    Window wm_check;

    int workspace;              /* active workspace */
    int workspace_count;
    Client *clients;            /* mapping order, head = first mapped */
    Client *focused;
    Window focus_win;           /* window that owns the X input focus */
    int show_desktop;

    MenuEntry *menu_items;      /* pinned + installed applications */
    int menu_item_count;
    char browser[128];

    Window panel;                      /* top menu bar (Harbor shell) */
    int panel_w;
    Window dock;                       /* floating bottom dock */
    Window menu;
    Window cmd;

    Cursor cur_move;
    Cursor cur_resize;
    Cursor cur_normal;

    unsigned int numlock_mask;
    int lock_fd;
    char lock_path[512];

    volatile sig_atomic_t running;
} Xenus;

extern Xenus sc;
extern Config cfg;

/* -------------------------------------------------------------- taskbar.c */

/* application type of a taskbar entry */
#define TASK_APP_CLIENT   0   /* reparented external client (wm) */
#define TASK_APP_FM       1   /* built-in file manager */
#define TASK_APP_SECURITY 2   /* built-in security center */
#define TASK_APP_SYSTEM   3
#define TASK_APP_EDITOR   4   /* Text Editor */
#define TASK_APP_SETTINGS 5   /* standalone Settings window */
#define TASK_APP_IMAGE    6   /* built-in Image Viewer */
#define TASK_APP_VIDEO    7   /* built-in Video Player */
#define TASK_APP_MUSIC    8   /* built-in Music Player */

typedef struct {
    Window win;
    Client *client;             /* non-NULL for managed external clients */
    int app_type;
    int hidden;                 /* minimized / unmapped */
    int focused;                /* owns the X input focus */
    char title[NAME_MAX_LEN];
} TaskEntry;

typedef struct {
    Window win;
    int app_type;
    int hidden;
    char title[NAME_MAX_LEN];
} TaskInternal;

void taskbar_register(Window w, int app_type, const char *title);
void taskbar_unregister(Window w);
void taskbar_set_title(Window w, const char *title);
void taskbar_set_hidden(Window w, int hidden);
void taskbar_clear(void);
void taskbar_sync(void);
int taskbar_count(void);
const TaskEntry *taskbar_at(int i);
int taskbar_internal_count(void);
const TaskInternal *taskbar_internal_at(int i);
void taskbar_activate(int i);
void taskbar_close(int i);
void taskbar_minimize_entry(int i);
void taskbar_maximize_entry(int i);
void taskbar_quit(int i);
int taskbar_app_key(int i, char *out, size_t out_size);
void taskbar_group_state(int i, int *count, int *hidden, int *focused);
int taskbar_find_type(int app_type);
const char *taskbar_active_title(void); /* focused entry title or NULL */

/* track the X window that currently owns the input focus */
void focus_track(Window w);
void focus_drop(Window w);

/* ------------------------------------------------------------------ util.c */

void log_msg(const char *fmt, ...);
int event_next_coalesced(XEvent *ev);
void die(const char *fmt, ...);
void spawn(const char *cmd);
void shell_quote(char *out, size_t size, const char *s);
unsigned long parse_color(const char *str, unsigned long fallback);
char *str_trim(char *s);
void str_copy(char *dst, size_t size, const char *src);
int text_width(const char *s);
void fit_text(char *dst, size_t dst_size, const char *src, int max_w);
void draw_text(Window w, int x, int baseline_y, unsigned long color,
               const char *s);
void draw_text_clip(Window w, int x, int max_x, int baseline_y,
                    unsigned long color, const char *s);
void draw_win_glyph(Window w, int x, int y, int size, unsigned long fg,
                    unsigned long bg);
int color_rgb(const char *str, int *r, int *g, int *b);

/* ------------------------------------------------------------------- ui.c */

typedef enum {
    UI_ICON_GENERIC = 0,
    UI_ICON_LAUNCHER,
    UI_ICON_FILES,
    UI_ICON_TERMINAL,
    UI_ICON_BROWSER,
    UI_ICON_SECURITY,
    UI_ICON_SETTINGS
} UiIconKind;

enum { UI_LIGHT_CLOSE = 0, UI_LIGHT_MIN = 1, UI_LIGHT_MAX = 2 };

void ui_load_fonts(void);
void ui_cleanup_fonts(void);
int text_width_font(XFontStruct *f, const char *s);
int text_width_bold(const char *s);
int text_width_small(const char *s);
int text_width_mono(const char *s);
void draw_text_font(Window w, XFontStruct *f, int x, int baseline_y,
                    unsigned long color, const char *s);
void draw_text_bold(Window w, int x, int baseline_y, unsigned long color,
                    const char *s);
void draw_text_small(Window w, int x, int baseline_y, unsigned long color,
                     const char *s);
void draw_text_mono(Window w, int x, int baseline_y, unsigned long color,
                    const char *s);
void draw_text_clip_font(Window w, XFontStruct *f, int x, int max_x,
                         int baseline_y, unsigned long color, const char *s);
unsigned long ui_mix(unsigned long a, unsigned long b, int pct);
unsigned long ui_dim(unsigned long c, unsigned long bg);
unsigned long ui_wallpaper_color(int y);
unsigned long ui_accent(void);
unsigned long ui_accent_soft(void);
void ui_set_accent(int accent);
unsigned long ui_green(void);
unsigned long ui_yellow(void);
unsigned long ui_red(void);
void ui_round_fill(Window w, int x, int y, int wd, int hg, int r,
                   unsigned long color);
void ui_round_outline(Window w, int x, int y, int wd, int hg, int r,
                      unsigned long color);
void ui_round_fill_gradient(Window w, int x, int y, int wd, int hg, int r,
                            unsigned long top, unsigned long bottom);
void ui_shape_round(Window w, int wd, int hg, int r);
void ui_draw_traffic(Window w, int x, int cy, int active, int hover,
                     int maximized, unsigned long bg);
void ui_draw_folder(Window w, int x, int y, int size, int open);
void ui_draw_file(Window w, int x, int y, int size, unsigned long accent);
void ui_draw_app_icon(Window w, int kind, int x, int y, int size, int dim,
                      const char *initial);
void ui_draw_launcher_mark(Window w, int cx, int cy, int size,
                           unsigned long fg);
void ui_draw_chevron(Window w, int cx, int cy, int dir, unsigned long color,
                     int size);
void ui_draw_magnifier(Window w, int x, int y, int size,
                       unsigned long color);
void ui_draw_toggle(Window w, int x, int y, int wd, int hg, int on,
                    int hover);
void ui_draw_wifi(Window w, int x, int cy, unsigned long fg);
void ui_draw_volume(Window w, int x, int cy, unsigned long fg);
void ui_draw_battery(Window w, int x, int cy, unsigned long fg,
                     unsigned long bg);
void ui_draw_shield(Window w, int x, int cy, int size, unsigned long fg);
void ui_draw_gear(Window w, int cx, int cy, int size, unsigned long fg);
void ui_draw_house(Window w, int x, int cy, int size, unsigned long fg);
void ui_draw_star(Window w, int cx, int cy, int size, unsigned long fg);
void ui_draw_clock_icon(Window w, int cx, int cy, int size,
                        unsigned long fg);
void ui_draw_doc_icon(Window w, int x, int cy, int size, unsigned long fg);
void ui_draw_download_icon(Window w, int cx, int cy, int size,
                           unsigned long fg);
void ui_draw_music_icon(Window w, int cx, int cy, int size, unsigned long fg);
void ui_draw_image_icon(Window w, int x, int cy, int size, unsigned long fg);
void ui_draw_film_icon(Window w, int x, int cy, int size, unsigned long fg);
void ui_draw_trash_icon(Window w, int cx, int cy, int size, unsigned long fg);
void ui_draw_drive_icon(Window w, int x, int cy, int size, unsigned long fg);
void ui_draw_sliders(Window w, int cx, int cy, int size, unsigned long fg);
void ui_draw_bell(Window w, int cx, int cy, int size, unsigned long fg);
void ui_draw_bluetooth(Window w, int cx, int cy, int size, unsigned long fg);
void ui_draw_airplane(Window w, int cx, int cy, int size, unsigned long fg);
void ui_draw_moon(Window w, int cx, int cy, int size, unsigned long fg);
void ui_draw_sun(Window w, int cx, int cy, int size, unsigned long fg);
void ui_draw_speaker(Window w, int cx, int cy, int size, unsigned long fg);
void ui_draw_cpu(Window w, int cx, int cy, int size, unsigned long fg);
void ui_draw_chip(Window w, int cx, int cy, int size, unsigned long fg);

/* ---------------------------------------------------------------- config.c */

void config_defaults(Config *c);
int config_load(Config *c, const char *path);
int config_resolve_colors(Config *c);
void config_add_defaults_menu(Config *c);
void config_apply_theme(Config *c, int light);
void config_apply_accent(Config *c, int accent);
int config_set_value(const char *key, const char *value);

/* --------------------------------------------------------------- apps.c */

void apps_scan(void);
void apps_free(void);
const char *apps_browser(void);
const char *apps_terminal(void);
const char *apps_editor(void);
const char *apps_filemanager(void);
const char *apps_imageviewer(void);
const char *apps_mediaplayer(void);
int apps_have(const char *name);
void wallpaper_apply(void);
void wallpaper_apply_path(const char *path, int mode);
void apps_run(const char *what, const char *cmd);
void apps_run_terminal(const char *what);
void apps_run_files(void);
int apps_file_kind(const char *path);
void apps_open_file(const char *path);

/* file kinds for apps_file_kind() */
#define F_KIND_OTHER   0
#define F_KIND_IMAGE   1
#define F_KIND_VIDEO   2
#define F_KIND_AUDIO   3
#define F_KIND_TEXT    4
#define F_KIND_ARCHIVE 5
#define F_KIND_HTML    6

/* --------------------------------------------------------------- msgbox.c */

void msgbox_show(const char *title, const char *text);
void msgbox_hide(void);
int msgbox_open(void);
Window msgbox_window(void);
int msgbox_expose(XExposeEvent *ev);
int msgbox_button(XButtonEvent *ev);
int msgbox_motion(XMotionEvent *ev);
int msgbox_key(XKeyEvent *ev);

/* ------------------------------------------------------------------- wm.c */

Client *client_find(Window w);
Client *client_from_frame(Window frame);
int client_count(void);
int frame_w(Client *c);
int frame_h(Client *c);
void frame_sync(Client *c);
void frame_paint(Client *c);
void manage(Window w);
void unmanage(Client *c, int client_alive);
void focus_client(Client *c);
void unfocus_all(void);
void close_client(Client *c);
void cycle_windows(int dir);
void active_minimize(void);     /* Alt+Down / menu "Hide" (internal apps too) */
void active_close(void);        /* Alt+F4 / menu "Close" (internal apps too) */
void client_maximize(Client *c, int on);
void client_minimize(Client *c, int on);
void show_desktop_toggle(void);
void snap_client(Client *c, int side);
int frame_button_at(Client *c, int x, int y);
void handle_map_request(XMapRequestEvent *ev);
void handle_configure_request(XConfigureRequestEvent *ev);
void handle_destroy_notify(XDestroyWindowEvent *ev);
void handle_unmap_notify(XUnmapEvent *ev);
void handle_enter_notify(XCrossingEvent *ev);
void handle_property_notify(XPropertyEvent *ev);
void handle_client_message(XClientMessageEvent *ev);
void handle_expose(XExposeEvent *ev);
void handle_frame_button_press(XButtonEvent *ev);
void handle_frame_motion(XMotionEvent *ev);
void manage_existing(void);
void update_client_list(void);
void update_active_property(void);

/* ---------------------------------------------------------------- input.c */

void input_grab_keys(void);
void input_grab_buttons(void);
void input_grab_client(Window w);
void input_ungrab_client(Window w);
void handle_key_press(XKeyEvent *ev);
void handle_button_press(XButtonEvent *ev);
void handle_mapping_notify(XMappingEvent *ev);
void start_drag(Client *c, XButtonEvent *ev, int mode, int dirflags);
void selfdrag_window(Window win, XButtonEvent *ev, int *x, int *y,
                     int w, int h);
unsigned int strip_mods(unsigned int state);

/* ---------------------------------------------------------------- panel.c */
/* Harbor shell: slim top menu bar (sc.panel) + floating bottom dock
   (sc.dock, dock.c).  panel_* keeps its historical names. */

void panel_create(void);
void panel_destroy(void);
void panel_reconfigure(void);
void panel_update(void);
void panel_raise(void);
void panel_expose(XExposeEvent *ev);
int panel_button_press(XButtonEvent *ev);
void panel_motion(XMotionEvent *ev);
void panel_tick(void);
int panel_timeout_ms(void);
int menubar_h(void);            /* actual menu bar height (clamped) */
int reserve_top(void);          /* space the menu bar occupies at the top */
int reserve_bottom(void);       /* space the dock + margin occupies */

/* ----------------------------------------------------------------- dock.c */

void dock_create(void);
void dock_destroy(void);
void dock_update(void);
void dock_raise(void);
void dock_expose(XExposeEvent *ev);
int dock_button_press(XButtonEvent *ev);
void dock_motion(XMotionEvent *ev);
void dock_leave(void);
int dock_reserved(void);        /* dock height + margin below the desktop */
void dock_resample_bg(void);    /* wallpaper changed: re-sample corners */
void dock_tick(void);           /* step the hover animation */
int dock_anim_timeout_ms(void); /* next animation frame, -1 when idle */
void dock_animations_changed(void);

/*
 * Screen-space anchor (centre) and size of the dock tile representing the
 * client's application group.  Returns 1 when the real tile was found and
 * 0 when the caller should treat the result as a generic dock fallback.
 */
int dock_client_anchor(const Client *c, int *cx, int *cy, int *w, int *h);

/* The same anchor lookup for a shell-owned app key such as "xenus:fm". */
int dock_app_anchor(const char *app_key, int *cx, int *cy, int *w, int *h);

/* ---------------------------------------------------------------- winfx.c */

/*
 * Open/close motion for override-redirect shell windows.  Reuses the
 * geometry channel and the same easing/timing as managed clients.
 */
void winfx_origin_set(int cx, int cy, int w, int h);
int winfx_open(WinFx *fx, Window win, const char *app_key,
               int x, int y, int w, int h, int shaped, int radius,
               void (*done)(void *ctx), void *done_ctx);
int winfx_close(WinFx *fx, Window win,
                void (*done)(void *ctx), void *done_ctx);
void winfx_cancel(WinFx *fx, int finish);

/* -------------------------------------------------------------- launcher.c */

void menu_show(void);
void menu_show_above_dock(int dock_y);
void menu_hide(void);
int menu_is_open(void);
void menu_key(XKeyEvent *ev);
void menu_pointer(XButtonEvent *ev);
void menu_motion(XMotionEvent *ev);
void menu_expose(XExposeEvent *ev);
void desktop_menu_show(XButtonEvent *ev);
void menu_show_custom(MenuEntry *items, int n, int x, int y);

void cmd_show(void);
void cmd_hide(void);
int cmd_is_open(void);
void cmd_key(XKeyEvent *ev);
void cmd_expose(XExposeEvent *ev);

/* ------------------------------------------------------------------- fm.c */

void fm_show(void);
void fm_show_path(const char *path);
void fm_hide(void);
void fm_close(void);
int fm_open(void);
Window fm_window(void);
int fm_expose(XExposeEvent *ev);
int fm_button(XButtonEvent *ev);
int fm_motion(XMotionEvent *ev);
void fm_key(XKeyEvent *ev);
void fm_cleanup(void);

/* ------------------------------------------------------- text_editor.c */
int text_editor_open(const char *path);
void text_editor_show(void);
void text_editor_hide(void);
void text_editor_close(void);
int text_editor_open_state(void);
Window text_editor_window(void);
int text_editor_expose(XExposeEvent *ev);
int text_editor_button(XButtonEvent *ev);
int text_editor_motion(XMotionEvent *ev);
void text_editor_key(XKeyEvent *ev);
void text_editor_cleanup(void);

/* -------------------------------------------------------- media_viewer.c */
int media_ui_open(const char *path, int fkind);
int media_ui_expose(XExposeEvent *ev);
int media_ui_configure(XConfigureEvent *ev);
int media_ui_button(XButtonEvent *ev);
int media_ui_motion(XMotionEvent *ev);
void media_ui_key(XKeyEvent *ev);
int media_ui_close_window(Window w);
int media_ui_hide_window(Window w);
void media_ui_show_type(int app_type);
void media_ui_hide_type(int app_type);
void media_ui_close_type(int app_type);
int media_ui_visible_count(void);
int media_ui_hide_for_desktop(void);
void media_ui_restore_for_desktop(int mask);
int media_ui_poll_fd(void);
int media_ui_timeout_ms(void);
void media_ui_tick(void);
void media_ui_cleanup(void);

/* -------------------------------------------------------- security_gui.c */

void security_gui_show(void);
void security_gui_toggle(void);
void security_gui_hide(void);
void security_gui_close(void);
int security_gui_open(void);
Window security_gui_window(void);
void security_gui_redraw(void);
int security_gui_expose(XExposeEvent *ev);
int security_gui_button(XButtonEvent *ev);
int security_gui_motion(XMotionEvent *ev);
void security_gui_key(XKeyEvent *ev);
void security_gui_cleanup(void);

/* ----------------------------------------------------------- settings.c */

void settings_show(void);
void settings_hide(void);
void settings_close(void);
void settings_toggle(void);
int settings_open(void);
Window settings_window(void);
void settings_redraw(void);
int settings_expose(XExposeEvent *ev);
int settings_button(XButtonEvent *ev);
int settings_motion(XMotionEvent *ev);
void settings_key(XKeyEvent *ev);
void settings_cleanup(void);

/* ------------------------------------------------------- control_center.c */

void control_center_show(void);
void control_center_show_settings(void);
void control_center_hide(void);
void control_center_toggle(void);
int control_center_open(void);
Window control_center_window(void);
void control_center_tick(void);
int control_center_expose(XExposeEvent *ev);
int control_center_button(XButtonEvent *ev);
int control_center_motion(XMotionEvent *ev);
void control_center_key(XKeyEvent *ev);
void control_center_cleanup(void);

/* --------------------------------------------------- notification_center.c */

void notification_center_show(void);
void notification_center_hide(void);
void notification_center_toggle(void);
int notification_center_open(void);
Window notification_center_window(void);
int notification_center_unread(void);
void notification_center_tick(void);
int notification_center_expose(XExposeEvent *ev);
int notification_center_button(XButtonEvent *ev);
int notification_center_motion(XMotionEvent *ev);
void notification_center_key(XKeyEvent *ev);
void notification_center_cleanup(void);

/* -------------------------------------------------------- system_center.c */

void system_center_show(void);
void system_center_hide(void);
void system_center_toggle(void);
void system_center_close(void);
int system_center_open(void);
Window system_center_window(void);
void system_center_tick(void);
void system_center_redraw(void);
int system_center_expose(XExposeEvent *ev);
int system_center_button(XButtonEvent *ev);
int system_center_motion(XMotionEvent *ev);
void system_center_key(XKeyEvent *ev);
void system_center_cleanup(void);

/* --------------------------------------------------------------- wm.c -- */

int workspace_count(void);
int workspace_current(void);
void workspace_switch(int index);
void workspace_move_active(int index);
const char *workspace_name(int index);

/* shell-wide theme refresh (main.c): wallpaper + panel + dock + clients */
void shell_refresh_theme(void);

/* -------------------------------------------------------------- desktop.c */

void desktop_init(void);
void desktop_cleanup(void);
void desktop_refresh(void);
void desktop_paint(void);
void desktop_damage(int x, int y, int w, int h);
void desktop_open(int i);
int  desktop_command(const char *cmd);
int  desktop_button(XButtonEvent *ev);
int  desktop_motion(XMotionEvent *ev);
int  desktop_expose(XExposeEvent *ev);
void desktop_root_property(XPropertyEvent *ev);

/* ------------------------------------------------------------ overview.c */
/* live window overview (Mission-Control style, no compositor required) */
void overview_init(void);
void overview_toggle(void);
void overview_close(void);
void overview_close_now(void);
int  overview_is_open(void);
void overview_forget(Client *c);
void overview_select(Client *c);
int  overview_expose(XExposeEvent *ev);
int  overview_button(XButtonEvent *ev);
void overview_cleanup(void);

#endif /* XENUS_H */
