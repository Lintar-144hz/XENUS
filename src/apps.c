/*
 * XENUS - application launching wrappers.
 *
 * The registry itself (freedesktop scan, dedupe, hide-list, start menu,
 * program detection, file classification) lives in Rust:
 * rust/ucore/src/apps.rs (see src/apps_rust.h).  This file only keeps the
 * parts that must stay in C: building shell command lines with shell_quote()
 * and handing them to spawn(), which is the security-gated executor.
 */
#include "xenus.h"
#include "apps_rust.h"
#include <xenus/ucore.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

/* Rust registry cap; matches MAX_APPS in rust/ucore/src/types.rs. */
#define APPS_RUST_MAX 128

const char *apps_terminal(void)
{
    static char cached[256];
    static int done;

    if (!done) {
        done = 1;
        cached[0] = '\0';
        if (cfg.terminal[0]) {
            /* An explicit but unusable terminal is an error, not a hint to
             * quietly detect another one (matches the historic behavior). */
            if (strpbrk(cfg.terminal, " \t") != NULL ||
                apps_have(cfg.terminal))
                str_copy(cached, sizeof(cached), cfg.terminal);
            else
                log_msg("configured terminal not found: %s", cfg.terminal);
        } else if (!xenus_apps_pick(XENUS_PICK_TERMINAL, cached,
                                    sizeof(cached)) ||
                   !cached[0]) {
            log_msg("no terminal found (install xterm or set terminal=)");
        }
    }
    return cached;
}

const char *apps_editor(void)
{
    static char cached[256];
    static int done;

    if (!done) {
        done = 1;
        cached[0] = '\0';
        xenus_apps_pick(XENUS_PICK_EDITOR, cached, sizeof(cached));
    }
    return cached;
}

const char *apps_filemanager(void)
{
    static char cached[256];
    static int done;

    if (!done) {
        done = 1;
        cached[0] = '\0';
        xenus_apps_pick(XENUS_PICK_FILEMANAGER, cached, sizeof(cached));
    }
    return cached;
}

const char *apps_imageviewer(void)
{
    static char cached[256];
    static int done;

    if (!done) {
        done = 1;
        cached[0] = '\0';
        xenus_apps_pick(XENUS_PICK_IMAGEVIEWER, cached, sizeof(cached));
    }
    return cached;
}

const char *apps_mediaplayer(void)
{
    static char cached[256];
    static int done;

    if (!done) {
        done = 1;
        cached[0] = '\0';
        xenus_apps_pick(XENUS_PICK_MEDIAPLAYER, cached, sizeof(cached));
    }
    return cached;
}

int apps_have(const char *name)
{
    return xenus_apps_have(name);
}

/*
 * Apply an image to the root window with feh.  The four modes map directly
 * to feh's background flags, so Fill/Fit/Stretch/Center are real operations
 * and not decorative buttons.  A path/mode pair is taken explicitly: the
 * Settings app previews a candidate before writing it to the store.
 */
void wallpaper_apply_path(const char *path, int mode)
{
    static const char *flags[] = {
        "--bg-fill", "--bg-max", "--bg-scale", "--bg-center"
    };
    char q[600];
    char cmd[700];

    if (!path || !*path || access(path, R_OK) != 0)
        return;
    if (!apps_have("feh"))
        return;
    if (mode < 0 || mode > 3)
        mode = 0;
    shell_quote(q, sizeof(q), path);
    snprintf(cmd, sizeof(cmd), "feh --no-fehbg %s %s", flags[mode], q);
    spawn(cmd);
}

void wallpaper_apply(void)
{
    wallpaper_apply_path(cfg.wallpaper, 0);
}

/* Launch the user's enabled XDG autostart entries (one-shot, after login). */
void apps_run_autostart(void)
{
    MenuEntry entries[32];
    int n, i;

    n = xenus_apps_autostart(cfg.terminal, entries, 32);
    for (i = 0; i < n; i++) {
        if (entries[i].cmd[0])
            spawn(entries[i].cmd);
    }
}

int apps_file_kind(const char *path)
{
    return xenus_apps_file_kind(path);
}

/* open a local file with the right application for its type */
void apps_open_file(const char *path)
{
    char quoted[768];
    char url[720];
    char cmd[900];
    char prog[256];
    int kind;

    if (!path || !*path)
        return;
    kind = apps_file_kind(path);
    shell_quote(quoted, sizeof(quoted), path);

    if (kind == F_KIND_IMAGE || kind == F_KIND_VIDEO ||
        kind == F_KIND_AUDIO) {
        const char *p = (kind == F_KIND_IMAGE) ? apps_imageviewer()
                                               : apps_mediaplayer();
        if (p && *p) {
            snprintf(cmd, sizeof(cmd), "%s %s", p, quoted);
            spawn(cmd);
            return;
        }
        msgbox_show("No player found",
                    kind == F_KIND_IMAGE
                        ? "Install an image viewer:\napt install feh"
                        : "Install a media player:\napt install mpv");
        return;
    }
    if (text_editor_open(path))
        return;

    /* everything else: xdg-open, then the browser as a last resort */
    prog[0] = '\0';
    xenus_apps_pick(XENUS_PICK_XDG_OPEN, prog, sizeof(prog));
    if (prog[0]) {
        snprintf(cmd, sizeof(cmd), "%s %s", prog, quoted);
        spawn(cmd);
        return;
    }
    snprintf(url, sizeof(url), "file://%s", path);
    shell_quote(quoted, sizeof(quoted), url);
    snprintf(cmd, sizeof(cmd), "%s %s", apps_browser(), quoted);
    spawn(cmd);
}

const char *apps_browser(void)
{
    static char cached[256];

    if (sc.browser[0])
        return sc.browser;
    if (cfg.browser[0]) {
        str_copy(sc.browser, sizeof(sc.browser), cfg.browser);
        return sc.browser;
    }
    cached[0] = '\0';
    xenus_apps_pick(XENUS_PICK_BROWSER, cached, sizeof(cached));
    str_copy(sc.browser, sizeof(sc.browser), cached[0] ? cached : "xdg-open");
    return sc.browser;
}

/* ---------------------------------------------------------------- actions -- */

void apps_run(const char *what, const char *cmd)
{
    char exe[256];

    if (!cmd || !*cmd)
        return;
    /* commands with shell syntax ($VAR, quotes, ...) are left to the shell */
    if (strpbrk(cmd, "$`\"'|&;<>()*?[]{}~") == NULL) {
        char *sp = strpbrk(cmd, " \t");
        size_t len = sp ? (size_t)(sp - cmd) : strlen(cmd);

        if (len >= sizeof(exe))
            len = sizeof(exe) - 1;
        memcpy(exe, cmd, len);
        exe[len] = '\0';
        if (!apps_have(exe)) {
            msgbox_show("Application not found",
                        "Install it, or point the matching key in\n"
                        "~/.config/xenus/config at a program you have.");
            log_msg("%s not found: %s", what, exe);
            return;
        }
    }
    spawn(cmd);
}

void apps_run_terminal(const char *what)
{
    const char *term = apps_terminal();

    if (!term[0]) {
        msgbox_show("No terminal found",
                    "Install a terminal (apt install xterm) or set\n"
                    "terminal= in ~/.config/xenus/config");
        return;
    }
    if (strcmp(what, "editor") == 0) {
        const char *ed = apps_editor();
        char inner[640];

        if (!ed[0]) {
            msgbox_show("No editor found",
                        "Install nano/vi or set EDITOR, or install a\n"
                        "graphical editor such as mousepad or gedit.");
            return;
        }
        /* graphical editors run directly, cli editors need the terminal */
        if (xenus_apps_is_gui(XENUS_PICK_EDITOR, ed)) {
            apps_run("editor", ed);
            return;
        }
        snprintf(inner, sizeof(inner), "%s -e %s", term, ed);
        spawn(inner);
        return;
    }
    spawn(term);
}

void apps_run_files(void)
{
    const char *fm = apps_filemanager();
    char cmd[600];

    if (fm[0]) {
        if (xenus_apps_is_gui(XENUS_PICK_FILEMANAGER, fm)) {
            snprintf(cmd, sizeof(cmd), "%s \"$HOME\"", fm);
            spawn(cmd);
            return;
        }
        if (apps_terminal()[0]) {
            snprintf(cmd, sizeof(cmd), "%s -e %s", apps_terminal(), fm);
            spawn(cmd);
            return;
        }
    }
    /* last resort: show $HOME in the browser */
    {
        const char *home = getenv("HOME");

        snprintf(cmd, sizeof(cmd), "%s 'file://%s'", apps_browser(),
                 home ? home : "/");
        spawn(cmd);
    }
}

/* build the launcher menu: pinned entries, separator, installed apps */
void apps_scan(void)
{
    int total;

    apps_free();

    total = cfg.menu_count + APPS_RUST_MAX + 3;   /* + separators, Security */
    sc.menu_items = calloc((size_t)(total > 0 ? total : 1), sizeof(MenuEntry));
    if (!sc.menu_items)
        return;

    /* Rescan: installations can change between menu rebuilds. */
    xenus_core_apps_refresh();
    sc.menu_item_count = xenus_apps_menu_build(cfg.menu, cfg.menu_count,
                                               cfg.terminal, sc.menu_items,
                                               total);
    str_copy(sc.browser, sizeof(sc.browser), apps_browser());
    log_msg("launcher: %d menu entries (%d pinned)", sc.menu_item_count,
            cfg.menu_count);
}

void apps_free(void)
{
    free(sc.menu_items);
    sc.menu_items = NULL;
    sc.menu_item_count = 0;
}
