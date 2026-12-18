/*
 * XENUS session management.
 *
 * Owned by the existing event loop: XDG autostart, workspace state,
 * opt-in application restoration and the logout / restart-session /
 * shutdown-session dialog.  No daemon and no background thread.
 *
 * "Restart Session" restarts the XENUS process; "Shut Down Session" ends
 * the XENUS session.  Neither reboots Android, Linux or the host.
 */
#ifndef XENUS_SESSION_H
#define XENUS_SESSION_H

#include <X11/Xlib.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Load session settings from the config channels and read the saved state.
 * Safe to call before the first window is managed. */
int session_init(void);
void session_shutdown(void);

/* Launch XDG autostart entries.  Returns the number started or a negative
 * error.  Honors Hidden, OnlyShowIn/NotShowIn, TryExec and
 * X-GNOME-Autostart-enabled. */
int session_autostart_run(void);

/* Persist workspace and window state under XDG_STATE_HOME (default
 * ~/.local/state/xenus/session.conf).  Returns 0 on success. */
int session_save_state(void);

/* Restore the saved workspace.  Application restoration is separate and
 * only runs when the user enabled it in the session channel. */
int session_restore_workspace(void);
int session_restore_apps(void);

/* Dialog lifecycle. */
void session_logout_dialog_show(void);
void session_logout_dialog_hide(void);
int session_dialog_open(void);
Window session_dialog_window(void);
int session_dialog_expose(XExposeEvent *ev);
int session_dialog_button(XButtonEvent *ev);
int session_dialog_motion(XMotionEvent *ev);
void session_dialog_key(XKeyEvent *ev);
void session_dialog_tick(void);

/* Requested session action after the dialog closes. */
enum {
    SESSION_ACTION_NONE = 0,
    SESSION_ACTION_LOGOUT,
    SESSION_ACTION_RESTART,
    SESSION_ACTION_SHUTDOWN
};
int session_pending_action(void);
void session_consume_action(void);

/* Ask every managed application to close through WM_DELETE_WINDOW and wait
 * a bounded amount of time.  Does not kill clients. */
void session_close_apps(void);

#ifdef __cplusplus
}
#endif

#endif /* XENUS_SESSION_H */
