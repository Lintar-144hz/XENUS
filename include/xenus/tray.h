/*
 * XENUS system tray host: _NET_SYSTEM_TRAY selection owner and XEmbed
 * container.  Implements the freedesktop system tray protocol with no
 * external library and no background thread.
 */
#ifndef XENUS_TRAY_H
#define XENUS_TRAY_H

#include <X11/Xlib.h>

#ifdef __cplusplus
extern "C" {
#endif

#define XENUS_TRAY_MAX_ICONS 24
#define XENUS_TRAY_ICON_W    24

/* Acquire _NET_SYSTEM_TRAY_S<screen> and create the container window.
 * Returns 0 when the tray is owned, a negative value when another tray
 * already owns the selection or X11 fails. */
int tray_init(void);
void tray_shutdown(void);
int tray_ready(void);
int tray_icon_count(void);

/* Width the shell should reserve for docked icons (0 when empty). */
int tray_width(void);

/* Place the container over the panel's tray slot. */
void tray_layout(int x, int y, int w, int h);

/* Process a tray/icon X event.  Returns 1 when consumed. */
int tray_handle_event(XEvent *ev);

/* Docked icon list, for tests and diagnostics. */
Window tray_icon_at(int index);

#ifdef __cplusplus
}
#endif

#endif /* XENUS_TRAY_H */
