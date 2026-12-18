/*
 * XENUS system tray host.
 *
 * Protocol:
 *   - owns _NET_SYSTEM_TRAY_S<screen>;
 *   - answers SYSTEM_TRAY_REQUEST_DOCK;
 *   - reparents icons into a small container window (XEmbed);
 *   - sends XEMBED_EMBEDDED_NOTIFY and honours icon destroy/unmap.
 *
 * The tray is part of the existing XENUS event loop.  There is no tray
 * daemon and no polling.
 */
#include "xenus.h"

#include <xenus/tray.h>

#include <stdio.h>
#include <string.h>

#define SYSTEM_TRAY_REQUEST_DOCK 0
#define SYSTEM_TRAY_BEGIN_MESSAGE 1
#define SYSTEM_TRAY_CANCEL_MESSAGE 2

#define XEMBED_EMBEDDED_NOTIFY 0
#define XEMBED_WINDOW_ACTIVATE 1
#define XEMBED_WINDOW_DEACTIVATE 2
#define XEMBED_REQUEST_FOCUS 3
#define XEMBED_FOCUS_IN 4
#define XEMBED_FOCUS_OUT 5
#define XEMBED_MODALITY_ON 10
#define XEMBED_MODALITY_OFF 11

typedef struct {
    Window win;
    int hidden;
} TrayIcon;

static int tray_ok;
static Window tray_selection;
static Window tray_host;
static TrayIcon tray_icons[XENUS_TRAY_MAX_ICONS];
static int tray_count;
static int tray_x, tray_y, tray_w, tray_h;
static Window tray_focus;

static Atom atom_selection;
static Atom atom_opcode;
static Atom atom_manager;
static Atom atom_orientation;
static Atom atom_visual;
static Atom atom_xembed;
static Atom atom_save_set;

static void tray_move_icons(void)
{
    int i, x = 4;
    int ih = tray_h > 4 ? tray_h - 1 : tray_h;

    for (i = 0; i < tray_count; i++) {
        XWindowAttributes wa;
        int w = XENUS_TRAY_ICON_W - 4;

        if (!tray_icons[i].win || tray_icons[i].hidden)
            continue;
        if (XGetWindowAttributes(sc.dpy, tray_icons[i].win, &wa)) {
            if (wa.width > 1 && wa.width <= XENUS_TRAY_ICON_W)
                w = wa.width;
        }
        if (w < 8)
            w = 8;
        XMoveResizeWindow(sc.dpy, tray_icons[i].win, x, 2, (unsigned)w,
                          (unsigned)(ih > 4 ? ih - 4 : ih));
        x += w + 2;
    }
}

static int tray_find(Window w)
{
    int i;

    for (i = 0; i < tray_count; i++)
        if (tray_icons[i].win == w)
            return i;
    return -1;
}

static void tray_remove(int index, int destroy)
{
    int i;

    if (index < 0 || index >= tray_count)
        return;
    if (destroy && tray_icons[index].win)
        XDestroyWindow(sc.dpy, tray_icons[index].win);
    for (i = index; i + 1 < tray_count; i++)
        tray_icons[i] = tray_icons[i + 1];
    tray_count--;
    memset(&tray_icons[tray_count], 0, sizeof(tray_icons[0]));
    if (tray_count == 0)
        XUnmapWindow(sc.dpy, tray_host);
    tray_move_icons();
    panel_update();
}

static void tray_send_xembed(Window win, long message, long detail)
{
    XClientMessageEvent ev;

    memset(&ev, 0, sizeof(ev));
    ev.type = ClientMessage;
    ev.window = win;
    ev.message_type = atom_xembed;
    ev.format = 32;
    ev.data.l[0] = CurrentTime;
    ev.data.l[1] = message;
    ev.data.l[2] = detail;
    ev.data.l[3] = 0;
    ev.data.l[4] = 0;
    XSendEvent(sc.dpy, win, False, NoEventMask, (XEvent *)&ev);
}

static int tray_dock(Window win)
{
    XWindowAttributes wa;
    int w = XENUS_TRAY_ICON_W - 4;
    int i;

    if (!tray_ok || tray_count >= XENUS_TRAY_MAX_ICONS)
        return -1;
    if (tray_find(win) >= 0)
        return 0;

    XSelectInput(sc.dpy, win, StructureNotifyMask | PropertyChangeMask);
    XAddToSaveSet(sc.dpy, win);
    if (XGetWindowAttributes(sc.dpy, win, &wa)) {
        if (wa.width > 1 && wa.width <= XENUS_TRAY_ICON_W)
            w = wa.width;
    }
    if (w < 8)
        w = 8;
    XReparentWindow(sc.dpy, win, tray_host, 0, 0);
    XResizeWindow(sc.dpy, win, (unsigned)w,
                  (unsigned)(tray_h > 8 ? tray_h - 6 : 16));
    XMapRaised(sc.dpy, win);

    tray_icons[tray_count].win = win;
    tray_icons[tray_count].hidden = 0;
    tray_count++;
    tray_send_xembed(win, XEMBED_EMBEDDED_NOTIFY, 0);
    tray_send_xembed(win, XEMBED_WINDOW_ACTIVATE, 0);
    XMapRaised(sc.dpy, tray_host);
    tray_move_icons();
    panel_update();
    log_msg("tray: docked icon 0x%lx (%d total)", (unsigned long)win,
            tray_count);
    (void)i;
    return 0;
}

int tray_init(void)
{
    XSetWindowAttributes wa;
    char name[64];
    XClientMessageEvent ev;

    if (tray_ok)
        return 0;

    snprintf(name, sizeof(name), "_NET_SYSTEM_TRAY_S%d", sc.screen);
    atom_selection = XInternAtom(sc.dpy, name, False);
    atom_opcode = XInternAtom(sc.dpy, "_NET_SYSTEM_TRAY_OPCODE", False);
    atom_manager = XInternAtom(sc.dpy, "MANAGER", False);
    atom_orientation =
        XInternAtom(sc.dpy, "_NET_SYSTEM_TRAY_ORIENTATION", False);
    atom_visual = XInternAtom(sc.dpy, "_NET_SYSTEM_TRAY_VISUAL", False);
    atom_xembed = XInternAtom(sc.dpy, "_XEMBED", False);
    atom_save_set = XInternAtom(sc.dpy, "WM_PROTOCOLS", False);

    wa.override_redirect = True;
    wa.background_pixel = cfg.col_panel_bg;
    wa.event_mask = StructureNotifyMask | ExposureMask | ButtonPressMask |
                    PointerMotionMask;
    tray_selection = XCreateWindow(sc.dpy, sc.root, -100, -100, 1, 1, 0,
                                   CopyFromParent, InputOnly, CopyFromParent,
                                   CWOverrideRedirect | CWEventMask, &wa);
    wa.event_mask = SubstructureNotifyMask | ExposureMask |
                    ButtonPressMask | PointerMotionMask;
    tray_host = XCreateWindow(sc.dpy, sc.root, 0, 0, 1, 1, 0,
                              CopyFromParent, InputOutput, CopyFromParent,
                              CWOverrideRedirect | CWBackPixel | CWEventMask,
                              &wa);
    XStoreName(sc.dpy, tray_host, "xenus-tray");

    XSetSelectionOwner(sc.dpy, atom_selection, tray_selection, CurrentTime);
    if (XGetSelectionOwner(sc.dpy, atom_selection) != tray_selection) {
        log_msg("tray: %s already owned by another process", name);
        XDestroyWindow(sc.dpy, tray_host);
        XDestroyWindow(sc.dpy, tray_selection);
        tray_host = tray_selection = None;
        return -1;
    }

    {
        long orientation = 0;   /* horizontal */

        XChangeProperty(sc.dpy, tray_selection, atom_orientation, XA_CARDINAL,
                        32, PropModeReplace, (unsigned char *)&orientation, 1);
        XChangeProperty(sc.dpy, tray_selection, atom_visual, XA_VISUALID, 32,
                        PropModeReplace,
                        (unsigned char *)&sc.visual->visualid, 1);
    }

    memset(&ev, 0, sizeof(ev));
    ev.type = ClientMessage;
    ev.window = sc.root;
    ev.message_type = atom_manager;
    ev.format = 32;
    ev.data.l[0] = CurrentTime;
    ev.data.l[1] = (long)atom_selection;
    ev.data.l[2] = (long)tray_selection;
    ev.data.l[3] = 0;
    ev.data.l[4] = 0;
    XSendEvent(sc.dpy, sc.root, False, StructureNotifyMask, (XEvent *)&ev);

    XSelectInput(sc.dpy, tray_selection, StructureNotifyMask |
                 PropertyChangeMask);
    tray_ok = 1;
    tray_count = 0;
    tray_w = 0;
    tray_h = menubar_h();
    XSync(sc.dpy, False);
    log_msg("tray: owning %s", name);
    return 0;
}

void tray_shutdown(void)
{
    int i;

    if (!tray_ok)
        return;
    for (i = 0; i < tray_count; i++) {
        if (tray_icons[i].win)
            XRemoveFromSaveSet(sc.dpy, tray_icons[i].win);
    }
    tray_count = 0;
    if (tray_selection != None &&
        XGetSelectionOwner(sc.dpy, atom_selection) == tray_selection)
        XSetSelectionOwner(sc.dpy, atom_selection, None, CurrentTime);
    if (tray_host != None) {
        XDestroyWindow(sc.dpy, tray_host);
        tray_host = None;
    }
    if (tray_selection != None) {
        XDestroyWindow(sc.dpy, tray_selection);
        tray_selection = None;
    }
    tray_ok = 0;
}

int tray_ready(void)
{
    return tray_ok;
}

int tray_icon_count(void)
{
    return tray_count;
}

Window tray_icon_at(int index)
{
    if (index < 0 || index >= tray_count)
        return None;
    return tray_icons[index].win;
}

int tray_width(void)
{
    if (!tray_ok || tray_count <= 0)
        return 0;
    return tray_count * XENUS_TRAY_ICON_W + 8;
}

void tray_layout(int x, int y, int w, int h)
{
    if (!tray_ok || tray_host == None)
        return;
    tray_x = x;
    tray_y = y;
    tray_w = w;
    tray_h = h;
    if (w <= 0 || h <= 0 || tray_count <= 0) {
        XUnmapWindow(sc.dpy, tray_host);
        return;
    }
    XMoveResizeWindow(sc.dpy, tray_host, x, y, (unsigned)w, (unsigned)h);
    XMapRaised(sc.dpy, tray_host);
    tray_move_icons();
}

static void tray_expose(XExposeEvent *ev)
{
    if (ev->count != 0)
        return;
    XSetForeground(sc.dpy, sc.gc, ui_mix(cfg.col_panel_bg, 0xffffffUL, 4));
    XFillRectangle(sc.dpy, tray_host, sc.gc, 0, 0, (unsigned)tray_w,
                   (unsigned)tray_h);
}

static void tray_button(XButtonEvent *ev)
{
    int i, x = 4;

    if (ev->window != tray_host || ev->button != Button1)
        return;
    for (i = 0; i < tray_count; i++) {
        int w = XENUS_TRAY_ICON_W - 4;

        if (!tray_icons[i].hidden && ev->x >= x && ev->x < x + w) {
            tray_send_xembed(tray_icons[i].win, XEMBED_REQUEST_FOCUS, 0);
            tray_send_xembed(tray_icons[i].win, XEMBED_FOCUS_IN, 0);
            tray_focus = tray_icons[i].win;
            XSetInputFocus(sc.dpy, tray_icons[i].win, RevertToParent,
                           CurrentTime);
            return;
        }
        x += w + 2;
    }
}

int tray_handle_event(XEvent *ev)
{
    if (!tray_ok)
        return 0;

    switch (ev->type) {
    case ClientMessage:
        if (ev->xclient.window == tray_selection &&
            ev->xclient.message_type == atom_opcode) {
            long opcode = ev->xclient.data.l[1];

            if (opcode == SYSTEM_TRAY_REQUEST_DOCK) {
                Window icon = (Window)ev->xclient.data.l[2];

                if (icon != None)
                    tray_dock(icon);
                return 1;
            }
            if (opcode == SYSTEM_TRAY_BEGIN_MESSAGE ||
                opcode == SYSTEM_TRAY_CANCEL_MESSAGE)
                return 1;
        }
        if (ev->xclient.message_type == atom_xembed) {
            Window icon = ev->xclient.window;
            long message = ev->xclient.data.l[1];

            if (tray_find(icon) >= 0) {
                if (message == XEMBED_REQUEST_FOCUS) {
                    tray_focus = icon;
                    XSetInputFocus(sc.dpy, icon, RevertToParent, CurrentTime);
                } else if (message == XEMBED_FOCUS_IN) {
                    tray_focus = icon;
                }
                return 1;
            }
        }
        break;
    case SelectionClear:
        if (ev->xselectionclear.selection == atom_selection) {
            log_msg("tray: selection lost");
            tray_ok = 0;
            return 1;
        }
        break;
    case DestroyNotify: {
        int i = tray_find(ev->xdestroywindow.window);

        if (i >= 0) {
            tray_remove(i, 0);
            return 1;
        }
        break;
    }
    case ReparentNotify: {
        int i = tray_find(ev->xreparent.window);

        if (i >= 0 && ev->xreparent.parent != tray_host) {
            tray_remove(i, 0);
            return 1;
        }
        break;
    }
    case UnmapNotify: {
        int i = tray_find(ev->xunmap.window);

        if (i >= 0) {
            tray_icons[i].hidden = 1;
            tray_move_icons();
            panel_update();
            return 1;
        }
        break;
    }
    case MapNotify: {
        int i = tray_find(ev->xmap.window);

        if (i >= 0) {
            tray_icons[i].hidden = 0;
            tray_move_icons();
            panel_update();
            return 1;
        }
        break;
    }
    case Expose:
        if (ev->xexpose.window == tray_host) {
            tray_expose(&ev->xexpose);
            return 1;
        }
        break;
    case ButtonPress:
        if (ev->xbutton.window == tray_host) {
            tray_button(&ev->xbutton);
            return 1;
        }
        break;
    default:
        break;
    }
    (void)tray_x;
    (void)tray_y;
    (void)tray_focus;
    return 0;
}
