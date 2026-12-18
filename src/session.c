/*
 * XENUS session management: XDG autostart, saved workspace state and the
 * session action dialog.  Single-threaded, owned by the XENUS event loop.
 */
#include "xenus.h"
#include <xenus/session.h>

#include <xenus/config_channels.h>
#include <xenus/runner.h>

#include <ctype.h>
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <time.h>
#include <unistd.h>

#define SESSION_MAX_AUTOSTART 64
#define SESSION_MAX_RESTORE   16
#define SESSION_TITLE         32
#define SESSION_W             430
#define SESSION_H             216

typedef struct {
    char file[256];
    char path[512];
    int user;
} AutoEntry;

typedef struct {
    char cls[64];
    char inst[64];
    char title[NAME_MAX_LEN];
} RestoreEntry;

static int session_ready;
static int restore_apps_enabled;
static int restore_workspace_enabled;
static char state_path[512];

static Window sd_win;
static int sd_open;
static int sd_hover = -1;
static int sd_pending = SESSION_ACTION_NONE;
static int sd_hits[4][4];

/* ------------------------------------------------------------- helpers -- */

static void set_state_path(void)
{
    const char *xdg = getenv("XDG_STATE_HOME");
    const char *home = getenv("HOME");

    state_path[0] = '\0';
    if (xdg && xdg[0] == '/')
        snprintf(state_path, sizeof(state_path), "%s/xenus/session.conf", xdg);
    else if (home && *home)
        snprintf(state_path, sizeof(state_path),
                 "%s/.local/state/xenus/session.conf", home);
}

static int ensure_parent(const char *path)
{
    char dir[512];
    char *p;

    if (!path || strlen(path) >= sizeof(dir))
        return -1;
    snprintf(dir, sizeof(dir), "%s", path);
    p = strrchr(dir, '/');
    if (!p)
        return 0;
    *p = '\0';
    for (p = dir + 1; *p; p++) {
        if (*p != '/')
            continue;
        *p = '\0';
        if (mkdir(dir, 0700) != 0 && errno != EEXIST)
            return -1;
        *p = '/';
    }
    if (mkdir(dir, 0700) != 0 && errno != EEXIST)
        return -1;
    return 0;
}

static void strip_field_codes(char *s)
{
    char *r = s;
    char *w = s;

    while (*r) {
        if (*r == '%' && r[1]) {
            r += 2;
            continue;
        }
        *w++ = *r++;
    }
    *w = '\0';
}

static int list_has(const char *list, const char *needle)
{
    size_t nlen = strlen(needle);
    const char *p = list;

    while (p && *p) {
        const char *end = strchr(p, ';');
        size_t len = end ? (size_t)(end - p) : strlen(p);

        if (len == nlen && strncasecmp(p, needle, nlen) == 0)
            return 1;
        if (!end)
            break;
        p = end + 1;
    }
    return 0;
}

static int try_exec_ok(const char *line)
{
    char path[512];

    if (!line || !*line)
        return 1;
    if (xenus_runner_resolve(line, path, sizeof(path)) >= 0)
        return 1;
    return access(line, X_OK) == 0;
}

/* ----------------------------------------------------------- autostart -- */

static int collect_dir(const char *dir, AutoEntry *out, int max, int user)
{
    DIR *d;
    struct dirent *de;
    int n = 0;

    if (!dir || !*dir)
        return 0;
    d = opendir(dir);
    if (!d)
        return 0;
    while ((de = readdir(d)) != NULL && n < max) {
        size_t len = strlen(de->d_name);
        int i, dup = 0;

        if (de->d_name[0] == '.' || len < 8)
            continue;
        if (strcmp(de->d_name + len - 8, ".desktop") != 0)
            continue;
        /* User entries win: when the same file was already collected from a
         * system directory, skip the system copy. */
        for (i = 0; i < n; i++) {
            if (strcmp(out[i].file, de->d_name) == 0) {
                dup = 1;
                if (!user)
                    break;
                out[i].user = 1;
                break;
            }
        }
        if (dup)
            continue;
        snprintf(out[n].file, sizeof(out[n].file), "%s", de->d_name);
        snprintf(out[n].path, sizeof(out[n].path), "%s/%s", dir,
                 de->d_name);
        out[n].user = user;
        n++;
    }
    closedir(d);
    return n;
}

static int read_autostart(const AutoEntry *e, char *exec, size_t exec_size)
{
    FILE *f = fopen(e->path, "r");
    char line[1024];
    char name[128] = "";
    char tryexec[256] = "";
    char only[256] = "";
    char notshow[256] = "";
    char gnome_enabled[32] = "";
    int in_entry = 0, hidden = 0, have_exec = 0;

    if (!f)
        return 0;
    exec[0] = '\0';
    while (fgets(line, sizeof(line), f)) {
        char *s = str_trim(line);
        char *eq;

        if (*s == '\0' || *s == '#')
            continue;
        if (s[0] == '[') {
            if (strcmp(s, "[Desktop Entry]") == 0)
                in_entry = 1;
            else if (in_entry)
                break;
            continue;
        }
        if (!in_entry)
            continue;
        eq = strchr(s, '=');
        if (!eq)
            continue;
        *eq = '\0';
        s = str_trim(s);
        eq = str_trim(eq + 1);
        if (strcmp(s, "Name") == 0)
            snprintf(name, sizeof(name), "%s", eq);
        else if (strcmp(s, "Exec") == 0) {
            snprintf(exec, exec_size, "%s", eq);
            have_exec = 1;
        } else if (strcmp(s, "TryExec") == 0)
            snprintf(tryexec, sizeof(tryexec), "%s", eq);
        else if (strcmp(s, "OnlyShowIn") == 0)
            snprintf(only, sizeof(only), "%s", eq);
        else if (strcmp(s, "NotShowIn") == 0)
            snprintf(notshow, sizeof(notshow), "%s", eq);
        else if (strcmp(s, "Hidden") == 0)
            hidden = strcasecmp(eq, "true") == 0;
        else if (strcmp(s, "X-GNOME-Autostart-enabled") == 0)
            snprintf(gnome_enabled, sizeof(gnome_enabled), "%s", eq);
    }
    fclose(f);

    if (!have_exec || hidden)
        return 0;
    if (gnome_enabled[0] && strcasecmp(gnome_enabled, "false") == 0)
        return 0;
    if (only[0] && !list_has(only, "XENUS") && !list_has(only, "XFCE"))
        return 0;
    if (notshow[0] && (list_has(notshow, "XENUS") || list_has(notshow, "XFCE")))
        return 0;
    if (!try_exec_ok(tryexec))
        return 0;
    strip_field_codes(exec);
    {
        char *trimmed = str_trim(exec);

        memmove(exec, trimmed, strlen(trimmed) + 1);
    }
    if (!*exec)
        return 0;
    (void)name;
    return 1;
}

int session_autostart_run(void)
{
    AutoEntry entries[SESSION_MAX_AUTOSTART];
    int n = 0, i, started = 0;
    const char *home = getenv("HOME");
    const char *xdg = getenv("XDG_CONFIG_HOME");
    const char *dirs = getenv("XDG_CONFIG_DIRS");
    char user[512];

    if (!session_ready)
        return -1;

    /* System directories first so a matching user file replaces them. */
    if (dirs && *dirs) {
        char copy[1024];
        char *p;

        snprintf(copy, sizeof(copy), "%s", dirs);
        for (p = strtok(copy, ":"); p && n < SESSION_MAX_AUTOSTART;
             p = strtok(NULL, ":")) {
            char dir[512];

            snprintf(dir, sizeof(dir), "%s/autostart", p);
            n += collect_dir(dir, entries + n, SESSION_MAX_AUTOSTART - n, 0);
        }
    } else {
        n += collect_dir("/etc/xdg/autostart", entries + n,
                         SESSION_MAX_AUTOSTART - n, 0);
    }

    if (xdg && xdg[0] == '/')
        snprintf(user, sizeof(user), "%s/autostart", xdg);
    else if (home && *home)
        snprintf(user, sizeof(user), "%s/.config/autostart", home);
    else
        user[0] = '\0';
    n += collect_dir(user, entries + n, SESSION_MAX_AUTOSTART - n, 1);

    for (i = 0; i < n; i++) {
        char exec[1024];

        if (!read_autostart(&entries[i], exec, sizeof(exec)))
            continue;
        if (xenus_runner_spawn_line(exec, XENUS_RUN_DETACH) < 0) {
            log_msg("session: autostart failed: %s (%s)", entries[i].file,
                    xenus_runner_last_error());
            continue;
        }
        started++;
        log_msg("session: autostart %s", entries[i].file);
    }
    return started;
}

/* --------------------------------------------------------------- state -- */

int session_save_state(void)
{
    char tmp[560];
    FILE *f;
    Client *c;
    int fd, count = 0;
    int save_ws = 1;

    if (!session_ready || !state_path[0])
        return -1;
    if (xenus_channels_get_bool(XENUS_CH_SESSION, "save_workspaces",
                                &save_ws) == XENUS_OK && !save_ws)
        return 0;               /* workspace saving explicitly disabled */
    if (ensure_parent(state_path) != 0)
        return -1;

    snprintf(tmp, sizeof(tmp), "%s.tmp.XXXXXX", state_path);
    fd = mkstemp(tmp);
    if (fd < 0)
        return -1;
    if (fchmod(fd, 0600) != 0) {
        close(fd);
        unlink(tmp);
        return -1;
    }
    f = fdopen(fd, "w");
    if (!f) {
        close(fd);
        unlink(tmp);
        return -1;
    }
    fprintf(f, "# XENUS session state - safe to delete\n");
    fprintf(f, "workspace=%d\n", workspace_current());
    fprintf(f, "workspace_count=%d\n", workspace_count());
    for (c = sc.clients; c; c = c->next) {
        char cls[64], inst[64], title[NAME_MAX_LEN];
        char *s;

        snprintf(cls, sizeof(cls), "%s", c->app_class);
        snprintf(inst, sizeof(inst), "%s", c->app_instance);
        snprintf(title, sizeof(title), "%s", c->name);
        /* The line format is pipe separated; strip separators. */
        for (s = cls; *s; s++) if (*s == '|' || *s == '\n') *s = ' ';
        for (s = inst; *s; s++) if (*s == '|' || *s == '\n') *s = ' ';
        for (s = title; *s; s++) if (*s == '|' || *s == '\n') *s = ' ';
        if (!cls[0])
            continue;
        fprintf(f, "window=%s|%s|%s\n", cls, inst, title);
        count++;
        if (count >= 64)
            break;
    }
    if (fflush(f) != 0 || fsync(fileno(f)) != 0) {
        fclose(f);
        unlink(tmp);
        return -1;
    }
    if (fclose(f) != 0) {
        unlink(tmp);
        return -1;
    }
    if (rename(tmp, state_path) != 0) {
        unlink(tmp);
        return -1;
    }
    return 0;
}

static int read_state(RestoreEntry *entries, int max, int *workspace_out)
{
    FILE *f;
    char line[1024];
    int found = 0;

    if (workspace_out)
        *workspace_out = -1;
    if (!state_path[0] || !(f = fopen(state_path, "r")))
        return 0;
    while (fgets(line, sizeof(line), f)) {
        char *s = str_trim(line);

        if (strncmp(s, "workspace=", 10) == 0) {
            if (workspace_out)
                *workspace_out = atoi(s + 10);
        } else if (strncmp(s, "window=", 7) == 0) {
            char *a = s + 7;
            char *b = strchr(a, '|');
            char *c = b ? strchr(b + 1, '|') : NULL;

            if (!b || !c || found >= max)
                continue;
            *b++ = '\0';
            *c++ = '\0';
            snprintf(entries[found].cls, sizeof(entries[found].cls), "%s", a);
            snprintf(entries[found].inst, sizeof(entries[found].inst), "%s", b);
            snprintf(entries[found].title, sizeof(entries[found].title), "%s",
                     c);
            found++;
        }
    }
    fclose(f);
    return found;
}

int session_restore_workspace(void)
{
    RestoreEntry entries[SESSION_MAX_RESTORE];
    int ws = -1;

    if (!session_ready || !restore_workspace_enabled)
        return 0;
    (void)read_state(entries, 0, &ws);
    if (ws >= 0 && ws < workspace_count())
        workspace_switch(ws);
    return ws;
}

static const char *command_basename(const char *cmd)
{
    const char *slash = strrchr(cmd, '/');

    return slash ? slash + 1 : cmd;
}

static int command_matches(const char *cmd, const RestoreEntry *e)
{
    const char *base;
    size_t len;

    if (!cmd || !*cmd || cmd[0] == '@')
        return 0;
    base = command_basename(cmd);
    len = strlen(base);
    if (len == 0)
        return 0;
    if (e->cls[0] && strncasecmp(base, e->cls, len) == 0)
        return 1;
    if (e->inst[0] && strncasecmp(base, e->inst, len) == 0)
        return 1;
    return 0;
}

int session_restore_apps(void)
{
    RestoreEntry entries[SESSION_MAX_RESTORE];
    int n, i, j, launched = 0;

    if (!session_ready || !restore_apps_enabled)
        return 0;
    n = read_state(entries, SESSION_MAX_RESTORE, NULL);
    for (i = 0; i < n && launched < SESSION_MAX_RESTORE; i++) {
        for (j = 0; j < sc.menu_item_count; j++) {
            const MenuEntry *m = &sc.menu_items[j];

            if (!command_matches(m->cmd, &entries[i]))
                continue;
            if (xenus_runner_spawn_line(m->cmd, XENUS_RUN_DETACH) >= 0) {
                launched++;
                log_msg("session: restored %s (%s)", entries[i].cls,
                        m->cmd);
            }
            break;
        }
    }
    return launched;
}

/* -------------------------------------------------------------- dialog -- */

static void sd_relayout(void)
{
    if (!sd_win)
        return;
    XMoveWindow(sc.dpy, sd_win, (sc.sw - SESSION_W) / 2,
                (sc.sh - SESSION_H) / 2);
}

static void sd_draw(void)
{
    int y = 18;
    int i;
    static const char *labels[4] = {
        "Log Out", "Restart Session", "Shut Down Session", "Cancel"
    };
    unsigned long surface;

    if (!sd_win)
        return;
    surface = ui_mix(cfg.col_menu_bg, cfg.theme ? 0x000000UL : 0xffffffUL, 8);
    XSetForeground(sc.dpy, sc.gc, surface);
    XFillRectangle(sc.dpy, sd_win, sc.gc, 0, 0, SESSION_W, SESSION_H);
    ui_round_outline(sd_win, 0, 0, SESSION_W, SESSION_H, 10,
                     ui_mix(cfg.col_panel_bg, 0xffffffUL, 20));

    draw_text_bold(sd_win, 22, 28, cfg.col_panel_fg, "XENUS Session");
    draw_text_small(sd_win, 22, 50, ui_dim(cfg.col_panel_fg, surface),
                    "Choose what to do with this desktop session.");
    draw_text_small(sd_win, 22, 68, ui_dim(cfg.col_panel_fg, surface),
                    "This does not reboot Android or Linux.");

    y = 92;
    for (i = 0; i < 4; i++) {
        int x = 22 + (i % 2) * ((SESSION_W - 44) / 2 + 6);
        int w = (SESSION_W - 44) / 2 - 6;
        int yy = y + (i / 2) * 46;
        unsigned long bg = (i == sd_hover)
                               ? ui_mix(ui_accent(), surface, cfg.theme ? 30 : 22)
                               : ui_mix(surface, cfg.theme ? 0xffffffUL
                                                           : 0x000000UL, 8);

        sd_hits[i][0] = x;
        sd_hits[i][1] = yy;
        sd_hits[i][2] = w;
        sd_hits[i][3] = 34;
        ui_round_fill(sd_win, x, yy, w, 34, 8, bg);
        ui_round_outline(sd_win, x, yy, w, 34, 8,
                         i == 0 ? ui_red() : ui_mix(bg, 0xffffffUL, 16));
        draw_text(sd_win, x + 14, yy + 22,
                  i == 0 ? 0xffffffUL : cfg.col_panel_fg, labels[i]);
    }
    (void)sd_hover;
    XFlush(sc.dpy);
}

void session_logout_dialog_show(void)
{
    XSetWindowAttributes wa;

    if (sd_win == None) {
        wa.override_redirect = True;
        wa.background_pixel = cfg.col_menu_bg;
        wa.event_mask = ExposureMask | ButtonPressMask | ButtonReleaseMask |
                        PointerMotionMask | KeyPressMask;
        sd_win = XCreateWindow(sc.dpy, sc.root, 0, 0, SESSION_W, SESSION_H, 0,
                               CopyFromParent, InputOutput, CopyFromParent,
                               CWOverrideRedirect | CWBackPixel | CWEventMask,
                               &wa);
        XStoreName(sc.dpy, sd_win, "xenus-session");
    }
    sd_open = 1;
    sd_hover = -1;
    sd_relayout();
    XMapRaised(sc.dpy, sd_win);
    focus_track(sd_win);
    sd_draw();
}

void session_logout_dialog_hide(void)
{
    if (sd_win != None)
        XUnmapWindow(sc.dpy, sd_win);
    sd_open = 0;
    if (sc.focused)
        focus_track(sc.focused->win);
}

int session_dialog_open(void)
{
    return sd_open;
}

Window session_dialog_window(void)
{
    return sd_win;
}

int session_dialog_expose(XExposeEvent *ev)
{
    if (!sd_open || !sd_win || ev->window != sd_win)
        return 0;
    if (ev->count == 0)
        sd_draw();
    return 1;
}

static void sd_finish(int action)
{
    switch (action) {
    case SESSION_ACTION_LOGOUT:
        session_save_state();
        session_close_apps();
        break;
    case SESSION_ACTION_RESTART:
        session_save_state();
        session_close_apps();
        break;
    case SESSION_ACTION_SHUTDOWN:
        /* Session shutdown is intentionally fresh: no state is restored. */
        session_close_apps();
        break;
    default:
        session_logout_dialog_hide();
        return;
    }
    sd_pending = action;
    session_logout_dialog_hide();
}

int session_dialog_button(XButtonEvent *ev)
{
    int i;

    if (!sd_open || !sd_win || ev->window != sd_win)
        return 0;
    if (ev->button != Button1)
        return 1;
    for (i = 0; i < 4; i++) {
        if (ev->x >= sd_hits[i][0] && ev->x < sd_hits[i][0] + sd_hits[i][2] &&
            ev->y >= sd_hits[i][1] && ev->y < sd_hits[i][1] + sd_hits[i][3]) {
            if (i == 0)
                sd_finish(SESSION_ACTION_LOGOUT);
            else if (i == 1)
                sd_finish(SESSION_ACTION_RESTART);
            else if (i == 2)
                sd_finish(SESSION_ACTION_SHUTDOWN);
            else
                session_logout_dialog_hide();
            return 1;
        }
    }
    return 1;
}

int session_dialog_motion(XMotionEvent *ev)
{
    int i, found = -1;

    if (!sd_open || !sd_win || ev->window != sd_win)
        return 0;
    for (i = 0; i < 4; i++) {
        if (ev->x >= sd_hits[i][0] && ev->x < sd_hits[i][0] + sd_hits[i][2] &&
            ev->y >= sd_hits[i][1] && ev->y < sd_hits[i][1] + sd_hits[i][3]) {
            found = i;
            break;
        }
    }
    if (found != sd_hover) {
        sd_hover = found;
        sd_draw();
    }
    return 1;
}

void session_dialog_key(XKeyEvent *ev)
{
    KeySym sym = XLookupKeysym(ev, 0);

    if (!sd_open)
        return;
    if (sym == XK_Escape)
        session_logout_dialog_hide();
}

void session_dialog_tick(void)
{
    (void)sd_open;
}

int session_pending_action(void)
{
    return sd_pending;
}

void session_consume_action(void)
{
    sd_pending = SESSION_ACTION_NONE;
}

/* ------------------------------------------------------- graceful close -- */

static int client_supports_delete(Client *c)
{
    Atom *protos = NULL;
    int n = 0, i, ok = 0;

    if (XGetWMProtocols(sc.dpy, c->win, &protos, &n)) {
        for (i = 0; i < n; i++) {
            if (protos[i] == sc.atom_wm_delete) {
                ok = 1;
                break;
            }
        }
        if (protos)
            XFree(protos);
    }
    return ok;
}

void session_close_apps(void)
{
    Client *c;
    struct timespec ts = { 0, 200 * 1000 * 1000 };

    for (c = sc.clients; c; c = c->next) {
        XEvent ev;

        if (!client_supports_delete(c))
            continue;
        memset(&ev, 0, sizeof(ev));
        ev.xclient.type = ClientMessage;
        ev.xclient.window = c->win;
        ev.xclient.message_type = sc.atom_wm_protocols;
        ev.xclient.format = 32;
        ev.xclient.data.l[0] = (long)sc.atom_wm_delete;
        ev.xclient.data.l[1] = CurrentTime;
        XSendEvent(sc.dpy, c->win, False, NoEventMask, &ev);
    }
    XSync(sc.dpy, False);
    /* Bounded courtesy wait only; clients that ignore WM_DELETE are left
     * running and the caller tears down XENUS state without killing them. */
    nanosleep(&ts, NULL);
    XSync(sc.dpy, False);
}

/* ---------------------------------------------------------------- init -- */

int session_init(void)
{
    int v;

    set_state_path();
    session_ready = 1;
    restore_apps_enabled = 0;
    restore_workspace_enabled = 1;

    if (xenus_channels_ready()) {
        if (xenus_channels_get_bool(XENUS_CH_SESSION, "restore", &v) ==
            XENUS_OK) {
            restore_workspace_enabled = v;
        }
        if (xenus_channels_get_bool(XENUS_CH_SESSION, "restore_apps", &v) ==
            XENUS_OK) {
            restore_apps_enabled = v;
        }
        if (xenus_channels_get_bool(XENUS_CH_SESSION, "save_workspaces", &v) ==
            XENUS_OK && !v) {
            /* Saving disabled; restore stays independent. */
        }
    }
    return 0;
}

void session_shutdown(void)
{
    if (sd_win != None) {
        XDestroyWindow(sc.dpy, sd_win);
        sd_win = None;
    }
    sd_open = 0;
    session_ready = 0;
}
