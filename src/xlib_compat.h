/*
 * XENUS internal X11 compatibility surface backed by Rlib.
 *
 * This header intentionally does not include any system X11 header.  All
 * functions are implemented in xlib_compat.c over the XENUS Rlib C ABI
 * (rust/rlib/include/xenus_rlib.h).  The names mirror the small Xlib subset
 * used by the shell while the migration completes; no libX11 symbol is used.
 */
#ifndef XENUS_XLIB_COMPAT_H
#define XENUS_XLIB_COMPAT_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef int Bool;
typedef int Status;
typedef unsigned long XID;
typedef unsigned long Window;
typedef unsigned long Drawable;
typedef unsigned long Pixmap;
typedef unsigned long Font;
typedef unsigned long GC;
typedef unsigned long Cursor;
typedef unsigned long Colormap;
typedef unsigned long Atom;
typedef unsigned long VisualID;
typedef unsigned long KeySym;
typedef unsigned long Time;
typedef unsigned long Mask;
typedef unsigned char KeyCode;
typedef unsigned char Boolean;

typedef struct _XDisplay Display;
typedef struct _XFontStruct XFontStruct;
typedef struct _XImage XImage;
typedef struct _XModifierKeymap XModifierKeymap;
typedef struct _XVisual Visual;

#ifndef True
#define True 1
#define False 0
#endif
#define None 0L
#define NoSymbol 0L
#define Success 0
#define BadRequest 1
#define BadValue 2
#define BadWindow 3
#define BadPixmap 4
#define BadAtom 5
#define BadColor 12
#define BadDrawable 9
#define BadMatch 8
#define BadAccess 10

#define CurrentTime 0L
#define GrabModeSync 0
#define GrabModeAsync 1
#define GrabSuccess 0
#define AlreadyGrabbed 1
#define GrabInvalidTime 2
#define GrabNotViewable 3
#define GrabFrozen 4
#define RevertToNone 0
#define RevertToPointerRoot 1
#define RevertToParent 2
#define PropModeReplace 0
#define PropModePrepend 1
#define PropModeAppend 2
#define InputOutput 1
#define InputOnly 2
#define CopyFromParent 0
#define ZPixmap 2
#define XYPixmap 1
#define AllPlanes (~0UL)
#define BitmapSuccess 0
#define BitmapOpenFailed 1
#define BitmapFileInvalid 2
#define BitmapNoMemory 3
#define QueuedAlready 0
#define QueuedAfterReading 1
#define QueuedAfterFlush 2

/* event types (X11 values) */
#define KeyPress 2
#define KeyRelease 3
#define ButtonPress 4
#define ButtonRelease 5
#define MotionNotify 6
#define EnterNotify 7
#define LeaveNotify 8
#define FocusIn 9
#define FocusOut 10
#define KeymapNotify 11
#define Expose 12
#define GraphicsExpose 13
#define NoExpose 14
#define VisibilityNotify 15
#define CreateNotify 16
#define DestroyNotify 17
#define UnmapNotify 18
#define MapNotify 19
#define MapRequest 20
#define ReparentNotify 21
#define ConfigureNotify 22
#define ConfigureRequest 23
#define GravityNotify 24
#define ResizeRequest 25
#define CirculateNotify 26
#define CirculateRequest 27
#define PropertyNotify 28
#define SelectionClear 29
#define SelectionRequest 30
#define SelectionNotify 31
#define ColormapNotify 32
#define ClientMessage 33
#define MappingNotify 34
#define GenericEvent 35

/* event masks (X11 values) */
#define NoEventMask             0L
#define KeyPressMask            (1L << 0)
#define KeyReleaseMask          (1L << 1)
#define ButtonPressMask         (1L << 2)
#define ButtonReleaseMask       (1L << 3)
#define EnterWindowMask         (1L << 4)
#define LeaveWindowMask         (1L << 5)
#define PointerMotionMask       (1L << 6)
#define PointerMotionHintMask   (1L << 7)
#define Button1MotionMask       (1L << 8)
#define Button2MotionMask       (1L << 9)
#define Button3MotionMask       (1L << 10)
#define Button4MotionMask       (1L << 11)
#define Button5MotionMask       (1L << 12)
#define ButtonMotionMask        (1L << 13)
#define KeymapStateMask         (1L << 14)
#define ExposureMask            (1L << 15)
#define VisibilityChangeMask    (1L << 16)
#define StructureNotifyMask     (1L << 17)
#define ResizeRedirectMask      (1L << 18)
#define SubstructureNotifyMask  (1L << 19)
#define SubstructureRedirectMask (1L << 20)
#define FocusChangeMask         (1L << 21)
#define PropertyChangeMask      (1L << 22)
#define ColormapChangeMask      (1L << 23)
#define OwnerGrabButtonMask     (1L << 24)

#define ShiftMask   (1L << 0)
#define LockMask    (1L << 1)
#define ControlMask (1L << 2)
#define Mod1Mask    (1L << 3)
#define Mod2Mask    (1L << 4)
#define Mod3Mask    (1L << 5)
#define Mod4Mask    (1L << 6)
#define Mod5Mask    (1L << 7)
#define Button1Mask (1L << 8)
#define Button2Mask (1L << 9)
#define Button3Mask (1L << 10)
#define Button4Mask (1L << 11)
#define Button5Mask (1L << 12)
#define AnyModifier (1L << 15)
#define AnyKey 0
#define AnyButton 0
#define Button1 1
#define Button2 2
#define Button3 3
#define Button4 4
#define Button5 5
#define NoButton 0

#define MappingModifier 0
#define MappingKeyboard 1
#define MappingPointer 2
#define IsUnmapped 0
#define IsUnviewable 1
#define IsViewable 2
#define NormalState 1
#define IconicState 3

/* create/configure window value masks */
#define CWBackPixmap       (1L << 0)
#define CWBackPixel        (1L << 1)
#define CWBorderPixmap     (1L << 2)
#define CWBorderPixel      (1L << 3)
#define CWBitGravity       (1L << 4)
#define CWWinGravity       (1L << 5)
#define CWBackingStore     (1L << 6)
#define CWBackingPlanes    (1L << 7)
#define CWBackingPixel     (1L << 8)
#define CWOverrideRedirect (1L << 9)
#define CWSaveUnder        (1L << 10)
#define CWEventMask        (1L << 11)
#define CWDontPropagate    (1L << 12)
#define CWColormap         (1L << 13)
#define CWCursor           (1L << 14)

#define CWX        (1L << 0)
#define CWY        (1L << 1)
#define CWWidth    (1L << 2)
#define CWHeight   (1L << 3)
#define CWBorderWidth (1L << 4)
#define CWSibling  (1L << 5)
#define CWStackMode (1L << 6)
#define Above 0
#define Below 1
#define TopIf 2
#define BottomIf 3
#define Opposite 4

#define GCFunction      (1L << 0)
#define GCPlaneMask     (1L << 1)
#define GCForeground    (1L << 2)
#define GCBackground    (1L << 3)
#define GCLineWidth     (1L << 4)
#define GCLineStyle     (1L << 5)
#define GCCapStyle      (1L << 6)
#define GCJoinStyle     (1L << 7)
#define GCFillStyle     (1L << 8)
#define GCFillRule      (1L << 9)
#define GCTile          (1L << 10)
#define GCStipple       (1L << 11)
#define GCTileStipXOrigin (1L << 12)
#define GCTileStipYOrigin (1L << 13)
#define GCFont          (1L << 14)
#define GCSubwindowMode (1L << 15)
#define GCGraphicsExposures (1L << 16)
#define GCClipXOrigin   (1L << 17)
#define GCClipYOrigin   (1L << 18)
#define GCClipMask      (1L << 19)
#define GCDashOffset    (1L << 20)
#define GCDashList      (1L << 21)
#define GCArcMode       (1L << 22)

#define CoordModeOrigin 0
#define CoordModePrevious 1
#define Complex 0
#define Nonconvex 1
#define Convex 2
#define LineSolid 0
#define LineOnOffDash 1
#define LineDoubleDash 2
#define CapNotLast 0
#define CapButt 1
#define CapRound 2
#define CapProjecting 3
#define JoinMiter 0
#define JoinRound 1
#define JoinBevel 2

/* XSizeHints flags */
#define USPosition (1L << 0)
#define USSize     (1L << 1)
#define PPosition  (1L << 2)
#define PSize      (1L << 3)
#define PMinSize   (1L << 4)
#define PMaxSize   (1L << 5)
#define PResizeInc (1L << 6)
#define PAspect    (1L << 7)
#define PBaseSize  (1L << 8)
#define PWinGravity (1L << 9)

/* predefined atoms */
#define XA_PRIMARY 1L
#define XA_ATOM 4L
#define XA_CARDINAL 6L
#define XA_STRING 31L
#define XA_VISUALID 32L
#define XA_WINDOW 33L
#define XA_WM_NAME 39L
#define AnyPropertyType 0L

/* cursor font shapes actually used */
#define XC_bottom_right_corner 14
#define XC_fleur 52
#define XC_left_ptr 68

/* keysyms used by the shell */
#define XK_BackSpace 0xff08
#define XK_Delete 0xffff
#define XK_Down 0xff54
#define XK_End 0xff57
#define XK_Escape 0xff1b
#define XK_F 0x0046
#define XK_F1 0xffbe
#define XK_F2 0xffbf
#define XK_F4 0xffc1
#define XK_F5 0xffc2
#define XK_F8 0xffc5
#define XK_Home 0xff50
#define XK_ISO_Left_Tab 0xfe20
#define XK_KP_Down 0xff99
#define XK_KP_Enter 0xff8d
#define XK_KP_Up 0xff97
#define XK_Left 0xff51
#define XK_N 0x004e
#define XK_Next 0xff56
#define XK_Num_Lock 0xff7f
#define XK_Page_Down 0xff56
#define XK_Page_Up 0xff55
#define XK_Prior 0xff55
#define XK_Q 0x0051
#define XK_Return 0xff0d
#define XK_Right 0xff53
#define XK_S 0x0053
#define XK_Tab 0xff09
#define XK_Up 0xff52
#define XK_Y 0x0059
#define XK_a 0x0061
#define XK_c 0x0063
#define XK_d 0x0064
#define XK_e 0x0065
#define XK_f 0x0066
#define XK_h 0x0068
#define XK_i 0x0069
#define XK_n 0x006e
#define XK_o 0x006f
#define XK_q 0x0071
#define XK_s 0x0073
#define XK_space 0x0020
#define XK_u 0x0075
#define XK_v 0x0076
#define XK_x 0x0078
#define XK_y 0x0079

/* ------------------------------------------------------------- structs */

typedef struct { int x, y; } XPoint;
typedef struct { short x, y; } XSegment;
typedef struct { short x, y; unsigned short width, height; } XRectangle;
typedef struct { short x, y; unsigned short width, height; short angle1, angle2; } XArc;

typedef struct _XVisual {
    VisualID visualid;
    int class_;
    unsigned long red_mask, green_mask, blue_mask;
    int bits_per_rgb;
    int map_entries;
} Visual;

typedef struct {
    unsigned long pixel;
    unsigned short red, green, blue;
    char flags;
    char pad;
} XColor;

typedef struct {
    long flags;
    int x, y;
    int width, height;
    int min_width, min_height;
    int max_width, max_height;
    int width_inc, height_inc;
    struct { int x, y; } min_aspect, max_aspect;
    int base_width, base_height;
    int win_gravity;
} XSizeHints;

typedef struct {
    char *res_name;
    char *res_class;
} XClassHint;

typedef struct {
    int x, y;
    int width, height;
    int border_width;
    int depth;
    Visual *visual;
    Window root;
    int class_;
    int bit_gravity;
    int win_gravity;
    int backing_store;
    unsigned long backing_planes;
    unsigned long backing_pixel;
    Bool save_under;
    Colormap colormap;
    Bool map_installed;
    int map_state;
    long all_event_masks;
    long your_event_mask;
    long do_not_propagate_mask;
    Bool override_redirect;
    int screen;
} XWindowAttributes;

typedef struct {
    Pixmap background_pixmap;
    unsigned long background_pixel;
    Pixmap border_pixmap;
    unsigned long border_pixel;
    int bit_gravity;
    int win_gravity;
    int backing_store;
    unsigned long backing_planes;
    unsigned long backing_pixel;
    Bool save_under;
    long event_mask;
    long do_not_propagate_mask;
    Bool override_redirect;
    Colormap colormap;
    Cursor cursor;
} XSetWindowAttributes;

typedef struct {
    int x, y;
    int width, height;
    int border_width;
    Window sibling;
    int stack_mode;
} XWindowChanges;

struct _XFontStruct {
    Font fid;
    unsigned short direction, min_char_or_byte2, max_char_or_byte2;
    unsigned short min_byte1, max_byte1;
    Bool all_chars_exist;
    unsigned short default_char;
    int ascent, descent;
    int min_bounds_lbearing, max_bounds_rbearing, max_bounds_width;
    void *per_char;
    int ascent_metrics, descent_metrics;
};

struct _XImage {
    int width, height;
    int xoffset;
    int format;
    char *data;
    int byte_order;
    int bitmap_unit;
    int bitmap_bit_order;
    int bitmap_pad;
    int depth;
    int bytes_per_line;
    int bits_per_pixel;
    unsigned long red_mask, green_mask, blue_mask;
    void *obdata;
    void (*destroy)(XImage *);
};

struct _XModifierKeymap {
    int max_keypermod;
    KeyCode *modifiermap;
};

typedef struct {
    int type;
    unsigned long serial;
    Bool send_event;
    Display *display;
    Window window;
    Atom atom;
    Time time;
    int state;
} XAnyEvent;

typedef struct {
    int type;
    unsigned long serial;
    Bool send_event;
    Display *display;
    Window window;
    Window root;
    Window subwindow;
    Time time;
    int x, y;
    int x_root, y_root;
    unsigned int state;
    unsigned int keycode;
    Bool same_screen;
} XKeyEvent;

typedef struct {
    int type;
    unsigned long serial;
    Bool send_event;
    Display *display;
    Window window;
    Window root;
    Window subwindow;
    Time time;
    int x, y;
    int x_root, y_root;
    unsigned int state;
    unsigned int button;
    Bool same_screen;
} XButtonEvent;

typedef struct {
    int type;
    unsigned long serial;
    Bool send_event;
    Display *display;
    Window window;
    Window root;
    Window subwindow;
    Time time;
    int x, y;
    int x_root, y_root;
    unsigned int state;
    char is_hint;
    Bool same_screen;
} XMotionEvent;

typedef struct {
    int type;
    unsigned long serial;
    Bool send_event;
    Display *display;
    Window window;
    Window root;
    Window subwindow;
    Time time;
    int x, y;
    int x_root, y_root;
    int mode;
    int detail;
    Bool same_screen;
    Bool focus;
    unsigned int state;
} XCrossingEvent;

typedef struct {
    int type;
    unsigned long serial;
    Bool send_event;
    Display *display;
    Window window;
    int x, y;
    int width, height;
    int count;
} XExposeEvent;

typedef struct {
    int type;
    unsigned long serial;
    Bool send_event;
    Display *display;
    Window event;
    Window window;
    int x, y;
    int width, height;
    int border_width;
    Window above;
    Bool override_redirect;
} XConfigureEvent;

typedef struct {
    int type;
    unsigned long serial;
    Bool send_event;
    Display *display;
    Window parent;
    Window window;
    int x, y;
    int width, height;
    int border_width;
    Window above;
    int detail;
    unsigned long value_mask;
} XConfigureRequestEvent;

typedef struct {
    int type;
    unsigned long serial;
    Bool send_event;
    Display *display;
    Window parent;
    Window window;
} XMapRequestEvent;

typedef struct {
    int type;
    unsigned long serial;
    Bool send_event;
    Display *display;
    Window event;
    Window window;
    Window parent;
    int x, y;
    Bool override_redirect;
} XReparentEvent;

typedef struct {
    int type;
    unsigned long serial;
    Bool send_event;
    Display *display;
    Window event;
    Window window;
} XDestroyWindowEvent;

typedef struct {
    int type;
    unsigned long serial;
    Bool send_event;
    Display *display;
    Window event;
    Window window;
    Bool from_configure;
} XUnmapEvent;

typedef struct {
    int type;
    unsigned long serial;
    Bool send_event;
    Display *display;
    Window event;
    Window window;
    Bool override_redirect;
} XMapEvent;

typedef struct {
    int type;
    unsigned long serial;
    Bool send_event;
    Display *display;
    Window parent;
    Window window;
    int x, y;
    int width, height;
    int border_width;
    Bool override_redirect;
} XCreateWindowEvent;

typedef struct {
    int type;
    unsigned long serial;
    Bool send_event;
    Display *display;
    Window event;
    Window window;
    int place;
} XCirculateEvent;

typedef struct {
    int type;
    unsigned long serial;
    Bool send_event;
    Display *display;
    Window event;
    Window window;
} XGravityEvent;

typedef struct {
    int type;
    unsigned long serial;
    Bool send_event;
    Display *display;
    Window window;
    Atom atom;
    Time time;
    int state;
} XPropertyEvent;

typedef struct {
    int type;
    unsigned long serial;
    Bool send_event;
    Display *display;
    Window owner;
    Atom selection;
    Time time;
} XSelectionClearEvent;

typedef struct {
    int type;
    unsigned long serial;
    Bool send_event;
    Display *display;
    Window owner;
    Window requestor;
    Atom selection;
    Atom target;
    Atom property;
    Time time;
} XSelectionRequestEvent;

typedef struct {
    int type;
    unsigned long serial;
    Bool send_event;
    Display *display;
    Window requestor;
    Atom selection;
    Atom target;
    Atom property;
    Time time;
} XSelectionEvent;

typedef struct {
    int type;
    unsigned long serial;
    Bool send_event;
    Display *display;
    Window window;
    Atom message_type;
    int format;
    union {
        char b[20];
        short s[10];
        long l[5];
    } data;
} XClientMessageEvent;

typedef struct {
    int type;
    unsigned long serial;
    Bool send_event;
    Display *display;
    Window window;
    int request;
    int first_keycode;
    int count;
} XMappingEvent;

typedef struct {
    int type;
    unsigned long serial;
    Bool send_event;
    Display *display;
    Window window;
    Atom atom;
    Time time;
    int state;
} XColormapEvent;

typedef struct {
    int type;
    Display *display;
    XID resourceid;
    unsigned long serial;
    unsigned char error_code;
    unsigned char request_code;
    unsigned char minor_code;
} XErrorEvent;

typedef union _XEvent {
    int type;
    XAnyEvent xany;
    XKeyEvent xkey;
    XButtonEvent xbutton;
    XMotionEvent xmotion;
    XCrossingEvent xcrossing;
    XExposeEvent xexpose;
    XConfigureEvent xconfigure;
    XConfigureRequestEvent xconfigurerequest;
    XMapRequestEvent xmaprequest;
    XReparentEvent xreparent;
    XDestroyWindowEvent xdestroywindow;
    XUnmapEvent xunmap;
    XMapEvent xmap;
    XCreateWindowEvent xcreatewindow;
    XCirculateEvent xcirculate;
    XGravityEvent xgravity;
    XPropertyEvent xproperty;
    XSelectionClearEvent xselectionclear;
    XSelectionRequestEvent xselectionrequest;
    XSelectionEvent xselection;
    XClientMessageEvent xclient;
    XMappingEvent xmapping;
    XColormapEvent xcolormap;
    long pad[24];
} XEvent;

/* ------------------------------------------------------------- API */

typedef int (*XErrorHandler)(Display *, XErrorEvent *);

Display *xn_XOpenDisplay(const char *display_name);
int xn_XCloseDisplay(Display *dpy);
int xn_ConnectionNumber(Display *dpy);
const char *xn_DisplayString(Display *dpy);
int xn_DefaultScreen(Display *dpy);
int xn_ScreenCount(Display *dpy);
Window xn_RootWindow(Display *dpy, int screen);
Window xn_DefaultRootWindow(Display *dpy);
int xn_DisplayWidth(Display *dpy, int screen);
int xn_DisplayHeight(Display *dpy, int screen);
int xn_DisplayWidthMM(Display *dpy, int screen);
int xn_DisplayHeightMM(Display *dpy, int screen);
int xn_DefaultDepth(Display *dpy, int screen);
Visual *xn_DefaultVisual(Display *dpy, int screen);
Colormap xn_DefaultColormap(Display *dpy, int screen);
unsigned long xn_BlackPixel(Display *dpy, int screen);
unsigned long xn_WhitePixel(Display *dpy, int screen);
int xn_DefaultScreenWidth(Display *dpy);
int xn_DefaultScreenHeight(Display *dpy);

int xn_XFlush(Display *dpy);
int xn_XSync(Display *dpy, Bool discard);
int xn_XPending(Display *dpy);
int xn_XEventsQueued(Display *dpy, int mode);
int xn_XNextEvent(Display *dpy, XEvent *event);
int xn_XPeekEvent(Display *dpy, XEvent *event);
void xn_XSetErrorHandler(XErrorHandler handler);
int xn_XGetErrorText(Display *dpy, int code, char *buffer, int length);

Window xn_XCreateWindow(Display *dpy, Window parent, int x, int y,
                        unsigned int width, unsigned int height,
                        unsigned int border_width, int depth, unsigned int class_,
                        Visual *visual, unsigned long value_mask,
                        XSetWindowAttributes *attributes);
Window xn_XCreateSimpleWindow(Display *dpy, Window parent, int x, int y,
                              unsigned int width, unsigned int height,
                              unsigned int border_width,
                              unsigned long border, unsigned long background);
int xn_XDestroyWindow(Display *dpy, Window w);
int xn_XMapWindow(Display *dpy, Window w);
int xn_XMapRaised(Display *dpy, Window w);
int xn_XUnmapWindow(Display *dpy, Window w);
int xn_XRaiseWindow(Display *dpy, Window w);
int xn_XMoveWindow(Display *dpy, Window w, int x, int y);
int xn_XResizeWindow(Display *dpy, Window w, unsigned int width, unsigned int height);
int xn_XMoveResizeWindow(Display *dpy, Window w, int x, int y,
                         unsigned int width, unsigned int height);
int xn_XSetWindowBorderWidth(Display *dpy, Window w, unsigned int width);
int xn_XSetWindowBackground(Display *dpy, Window w, unsigned long pixel);
int xn_XSetWindowBackgroundPixmap(Display *dpy, Window w, Pixmap pixmap);
int xn_XSetWindowBorder(Display *dpy, Window w, unsigned long pixel);
int xn_XChangeWindowAttributes(Display *dpy, Window w, unsigned long mask,
                               XSetWindowAttributes *attrs);
int xn_XSelectInput(Display *dpy, Window w, long mask);
int xn_XConfigureWindow(Display *dpy, Window w, unsigned int mask,
                        XWindowChanges *changes);
int xn_XReparentWindow(Display *dpy, Window w, Window parent, int x, int y);
int xn_XAddToSaveSet(Display *dpy, Window w);
int xn_XRemoveFromSaveSet(Display *dpy, Window w);
int xn_XGetWindowAttributes(Display *dpy, Window w, XWindowAttributes *attrs);
int xn_XTranslateCoordinates(Display *dpy, Window src, Window dst,
                            int src_x, int src_y, int *dst_x, int *dst_y,
                            Window *child);
int xn_XQueryPointer(Display *dpy, Window w, Window *root, Window *child,
                     int *root_x, int *root_y, int *win_x, int *win_y,
                     unsigned int *mask);
int xn_XQueryTree(Display *dpy, Window w, Window *root, Window *parent,
                  Window **children, unsigned int *count);

int xn_XSetInputFocus(Display *dpy, Window w, int revert_to, Time time);
int xn_XGetInputFocus(Display *dpy, Window *focus, int *revert_to);
int xn_XGrabKey(Display *dpy, int keycode, unsigned int modifiers,
                Window grab_window, Bool owner_events, int pointer_mode,
                int keyboard_mode);
int xn_XUngrabKey(Display *dpy, int keycode, unsigned int modifiers,
                  Window grab_window);
int xn_XGrabButton(Display *dpy, unsigned int button, unsigned int modifiers,
                   Window grab_window, Bool owner_events,
                   unsigned int event_mask, int pointer_mode, int keyboard_mode,
                   Window confine_to, Cursor cursor);
int xn_XUngrabButton(Display *dpy, unsigned int button, unsigned int modifiers,
                     Window grab_window);
int xn_XGrabKeyboard(Display *dpy, Window grab_window, Bool owner_events,
                     int pointer_mode, int keyboard_mode, Time time);
int xn_XUngrabKeyboard(Display *dpy, Time time);
int xn_XGrabPointer(Display *dpy, Window grab_window, Bool owner_events,
                    unsigned int event_mask, int pointer_mode, int keyboard_mode,
                    Window confine_to, Cursor cursor, Time time);
int xn_XUngrabPointer(Display *dpy, Time time);
int xn_XAllowEvents(Display *dpy, int mode, Time time);
Cursor xn_XCreateFontCursor(Display *dpy, unsigned int shape);
int xn_XDefineCursor(Display *dpy, Window w, Cursor cursor);
int xn_XFreeCursor(Display *dpy, Cursor cursor);

Atom xn_XInternAtom(Display *dpy, const char *name, Bool only_if_exists);
char *xn_XGetAtomName(Display *dpy, Atom atom);
int xn_XChangeProperty(Display *dpy, Window w, Atom property, Atom type,
                       int format, int mode, const unsigned char *data,
                       int nelements);
int xn_XDeleteProperty(Display *dpy, Window w, Atom property);
int xn_XGetWindowProperty(Display *dpy, Window w, Atom property,
                          long long_offset, long long_length, Bool del,
                          Atom req_type, Atom *actual_type, int *actual_format,
                          unsigned long *nitems, unsigned long *bytes_after,
                          unsigned char **prop);
int xn_XSetSelectionOwner(Display *dpy, Atom selection, Window owner, Time time);
Window xn_XGetSelectionOwner(Display *dpy, Atom selection);
int xn_XConvertSelection(Display *dpy, Atom selection, Atom target,
                         Atom property, Window requestor, Time time);
int xn_XSendEvent(Display *dpy, Window w, Bool propagate, long event_mask,
                  XEvent *event);
int xn_XGetWMProtocols(Display *dpy, Window w, Atom **protocols, int *count);
int xn_XSetWMProtocols(Display *dpy, Window w, Atom *protocols, int count);
int xn_XSetClassHint(Display *dpy, Window w, XClassHint *hint);
int xn_XGetClassHint(Display *dpy, Window w, XClassHint *hint);
int xn_XFetchName(Display *dpy, Window w, char **name);
int xn_XStoreName(Display *dpy, Window w, const char *name);
int xn_XSetWMNormalHints(Display *dpy, Window w, XSizeHints *hints);
int xn_XReadBitmapFileData(const char *filename, unsigned int *width,
                           unsigned int *height, unsigned char **data,
                           int *x_hot, int *y_hot);

GC xn_XCreateGC(Display *dpy, Drawable d, unsigned long mask, void *values);
int xn_XFreeGC(Display *dpy, GC gc);
int xn_XSetForeground(Display *dpy, GC gc, unsigned long color);
int xn_XSetFont(Display *dpy, GC gc, Font font);
int xn_XSetClipMask(Display *dpy, GC gc, Pixmap pixmap);
int xn_XSetClipOrigin(Display *dpy, GC gc, int x, int y);
int xn_XSetLineAttributes(Display *dpy, GC gc, unsigned int line_width,
                          int line_style, int cap_style, int join_style);
Pixmap xn_XCreatePixmap(Display *dpy, Drawable d, unsigned int width,
                        unsigned int height, unsigned int depth);
int xn_XFreePixmap(Display *dpy, Pixmap pixmap);
int xn_XClearWindow(Display *dpy, Window w);
int xn_XClearArea(Display *dpy, Window w, int x, int y,
                  unsigned int width, unsigned int height, Bool exposures);
int xn_XCopyArea(Display *dpy, Drawable src, Drawable dst, GC gc,
                 int src_x, int src_y, int dst_x, int dst_y,
                 unsigned int width, unsigned int height);
int xn_XFillRectangle(Display *dpy, Drawable d, GC gc, int x, int y,
                      unsigned int width, unsigned int height);
int xn_XDrawRectangle(Display *dpy, Drawable d, GC gc, int x, int y,
                      unsigned int width, unsigned int height);
int xn_XDrawLine(Display *dpy, Drawable d, GC gc, int x1, int y1, int x2, int y2);
int xn_XDrawArc(Display *dpy, Drawable d, GC gc, int x, int y,
                unsigned int width, unsigned int height, int angle1, int angle2);
int xn_XFillArc(Display *dpy, Drawable d, GC gc, int x, int y,
                unsigned int width, unsigned int height, int angle1, int angle2);
int xn_XFillPolygon(Display *dpy, Drawable d, GC gc, XPoint *points, int npoints,
                    int shape, int mode);
int xn_XDrawString(Display *dpy, Drawable d, GC gc, int x, int y,
                   const char *str, int length);
XFontStruct *xn_XLoadQueryFont(Display *dpy, const char *name);
int xn_XFreeFont(Display *dpy, XFontStruct *font);
int xn_XTextWidth(XFontStruct *font, const char *str, int count);
KeySym xn_XLookupKeysym(XKeyEvent *ev, int index);
int xn_XLookupString(XKeyEvent *ev, char *buffer, int nbytes, KeySym *keysym,
                     void *status);
KeyCode xn_XKeysymToKeycode(Display *dpy, KeySym keysym);
XModifierKeymap *xn_XGetModifierMapping(Display *dpy);
int xn_XFreeModifiermap(XModifierKeymap *map);
int xn_XRefreshKeyboardMapping(XMappingEvent *ev);
int xn_XParseColor(Display *dpy, Colormap cmap, const char *spec, XColor *color);
int xn_XAllocColor(Display *dpy, Colormap cmap, XColor *color);
int xn_XAllocNamedColor(Display *dpy, Colormap cmap, const char *name,
                        XColor *color, XColor *exact);
XImage *xn_XCreateImage(Display *dpy, Visual *visual, unsigned int depth,
                        int format, int offset, char *data,
                        unsigned int width, unsigned int height,
                        int bitmap_pad, int bytes_per_line);
int xn_XDestroyImage(XImage *image);
unsigned long xn_XGetPixel(XImage *image, int x, int y);
int xn_XPutPixel(XImage *image, int x, int y, unsigned long pixel);
int xn_XGetImage(Display *dpy, Drawable d, int x, int y,
                 unsigned int width, unsigned int height,
                 unsigned long plane_mask, int format, XImage **image);
int xn_XPutImage(Display *dpy, Drawable d, GC gc, XImage *image,
                 int src_x, int src_y, int dst_x, int dst_y,
                 unsigned int width, unsigned int height);
void *xn_XFree(void *data);

/* SHAPE adapter entry points (used by ui.c; implemented over Rlib). */
int xn_ShapeQueryExtension(Display *dpy, int *event_base, int *error_base);
int xn_ShapeCombineMask(Display *dpy, Window dest, int dest_kind,
                        int x_off, int y_off, Pixmap src, int op);

/* XKB compatibility: settings.c only needs repeat controls and layout name. */
typedef struct XkbControlsRec {
    unsigned short repeat_delay;
    unsigned short repeat_interval;
} XkbControlsRec;
typedef struct XkbNamesRec {
    Atom symbols;
} XkbNamesRec;
typedef struct XkbDescRec {
    XkbControlsRec *ctrls;
    XkbNamesRec *names;
} *XkbDescPtr;
#define XkbUseCoreKbd 0x0100
#define XkbRepeatKeysMask (1L << 0)
#define XkbSymbolsNameMask (1L << 0)
XkbDescPtr xn_XkbGetMap(Display *dpy, unsigned int which, unsigned int device_spec);
int xn_XkbGetControls(Display *dpy, unsigned long which, XkbDescPtr xkb);
int xn_XkbGetNames(Display *dpy, unsigned long which, XkbDescPtr xkb);
int xn_XkbSetControls(Display *dpy, unsigned long which, XkbDescPtr xkb);
void xn_XkbFreeKeyboard(XkbDescPtr xkb, unsigned int which, Bool free_all);

/* internal adapter helpers used by ui.c where old dlopen hooks existed */
int xn_shape_query(Display *dpy, int *ev, int *er);
int xn_shape_mask(Display *dpy, Window w, int x, int y, int kind,
                  Pixmap mask, int op);

#ifdef __cplusplus
}
#endif

#endif
