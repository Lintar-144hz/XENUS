/*
 * XENUS clipboard: real X11 CLIPBOARD selection ownership, synchronous
 * paste helper and a small bounded history surface.
 *
 * The selection is owned by a hidden 1x1 window in the existing XENUS
 * process; there is no helper daemon.  Selection requests are served from
 * the main event loop.  Pastes from other applications use a short-lived
 * second connection with a bounded timeout so the shell never blocks on a
 * broken selection owner.
 */
#ifndef XENUS_CLIPBOARD_H
#define XENUS_CLIPBOARD_H

#include <X11/Xlib.h>
#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

#define XENUS_CLIP_HISTORY 16
#define XENUS_CLIP_MAX 512

/* Create the hidden selection window.  Returns 0 or -1. */
int clipboard_init(void);
void clipboard_shutdown(void);

/* Take ownership of CLIPBOARD and add the text to the history. */
int clipboard_copy(const char *text);

/* Read CLIPBOARD text (PRIMARY as a fallback).  Returns the number of bytes
 * copied, 0 when nothing is available, -1 on error. */
int clipboard_paste(char *out, size_t size);
int clipboard_paste_primary(char *out, size_t size);

/* Read the current selection without taking ownership. */
int clipboard_read(char *out, size_t size, int primary);

/* Bounded history, newest first. */
int clipboard_count(void);
const char *clipboard_entry(int index);
void clipboard_clear_history(void);

/* Handle SelectionRequest / SelectionClear.  Returns 1 when consumed. */
int clipboard_handle_event(XEvent *ev);

/* History surface (like the Notification Center). */
void clipboard_show(void);
void clipboard_hide(void);
void clipboard_toggle(void);
int clipboard_open(void);
Window clipboard_window(void);
int clipboard_expose(XExposeEvent *ev);
int clipboard_motion(XMotionEvent *ev);
int clipboard_button(XButtonEvent *ev);
void clipboard_key(XKeyEvent *ev);
void clipboard_cleanup(void);

#ifdef __cplusplus
}
#endif

#endif /* XENUS_CLIPBOARD_H */
