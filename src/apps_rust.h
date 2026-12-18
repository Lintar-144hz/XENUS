/*
 * XENUS - internal ABI for the Rust application registry (rust/ucore/src/apps.rs).
 *
 * The registry (freedesktop scan, hide-list, menu assembly, program
 * detection, file classification) lives in Rust.  src/apps.c only keeps the
 * process-launching wrappers, which must stay on the C side of the security
 * gate in util.c.
 */
#ifndef XENUS_APPS_RUST_H
#define XENUS_APPS_RUST_H

#include <stddef.h>

/* Detection kinds; must match PICK_* in rust/ucore/src/apps.rs. */
enum {
    XENUS_PICK_TERMINAL = 0,
    XENUS_PICK_EDITOR = 1,
    XENUS_PICK_BROWSER = 2,
    XENUS_PICK_FILEMANAGER = 3,
    XENUS_PICK_IMAGEVIEWER = 4,
    XENUS_PICK_MEDIAPLAYER = 5,
    XENUS_PICK_XDG_OPEN = 6
};

/* `pinned`/`out` are MenuEntry arrays (src/xenus.h): label[64] + cmd[256]. */
int xenus_apps_menu_build(const void *pinned, int pinned_n,
                          const char *terminal, void *out, int max);
int xenus_apps_autostart(const char *terminal, void *out, int max);
int xenus_apps_pick(int kind, char *out, size_t out_len);
int xenus_apps_have(const char *name);
int xenus_apps_file_kind(const char *path);
int xenus_apps_is_gui(int kind, const char *name);

#endif /* XENUS_APPS_RUST_H */
