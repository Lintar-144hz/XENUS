/*
 * Xlib baseline for the Rlib workload.  This is deliberately a standalone
 * C program: it measures the existing C/Xlib path before any Rust transport
 * exists and can be compared later with the equivalent Rlib benchmark.
 *
 * Build: cc -O2 -Wall -Wextra bench/xlib_baseline.c -lX11 -o /tmp/xlib_baseline
 * Run:   Xvfb :99 -screen 0 1024x768x24 & DISPLAY=:99 /tmp/xlib_baseline
 */
#define _POSIX_C_SOURCE 200809L

#include <X11/Xlib.h>
#include <X11/Xatom.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

static uint64_t now_ns(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) {
        perror("clock_gettime");
        exit(1);
    }
    return (uint64_t)ts.tv_sec * 1000000000ull + (uint64_t)ts.tv_nsec;
}

static double elapsed_us(uint64_t start, uint64_t end) {
    return (double)(end - start) / 1000.0;
}

static void open_close(Display *display) {
    (void)display;
    const int n = 200;
    uint64_t start = now_ns();
    for (int i = 0; i < n; i++) {
        Display *d = XOpenDisplay(NULL);
        if (!d) {
            fprintf(stderr, "XOpenDisplay failed\n");
            exit(1);
        }
        XCloseDisplay(d);
    }
    printf("open_close_us %.2f\n", elapsed_us(start, now_ns()) / n);
}

static void window_batch(Display *d, Window root) {
    const int n = 1000;
    uint64_t start = now_ns();
    for (int i = 0; i < n; i++) {
        Window w = XCreateSimpleWindow(d, root, 0, 0, 100, 100, 0, 0, 0);
        XMapWindow(d, w);
        XDestroyWindow(d, w);
    }
    XSync(d, False);
    printf("window_batch_us %.2f\n", elapsed_us(start, now_ns()) / n);
}

static void property_batch(Display *d, Window root) {
    Window w = XCreateSimpleWindow(d, root, 0, 0, 100, 100, 0, 0, 0);
    Atom atom = XInternAtom(d, "XENUS_RLIB_BASELINE", False);
    const unsigned char value[16] = {0};
    const int set_n = 2000;
    uint64_t start = now_ns();
    for (int i = 0; i < set_n; i++)
        XChangeProperty(d, w, atom, XA_CARDINAL, 8, PropModeReplace, value, 16);
    XSync(d, False);
    printf("property_set_us %.2f\n", elapsed_us(start, now_ns()) / set_n);

    const int get_n = 500;
    start = now_ns();
    for (int i = 0; i < get_n; i++) {
        Atom actual_type;
        int actual_format;
        unsigned long nitems, bytes_after;
        unsigned char *data = NULL;
        int status = XGetWindowProperty(d, w, atom, 0, 4, False, AnyPropertyType,
                                        &actual_type, &actual_format, &nitems,
                                        &bytes_after, &data);
        if (status != Success) {
            fprintf(stderr, "XGetWindowProperty failed\n");
            exit(1);
        }
        if (data)
            XFree(data);
    }
    printf("property_get_us %.2f\n", elapsed_us(start, now_ns()) / get_n);
    XDestroyWindow(d, w);
}

static void draw_batch(Display *d) {
    const int n = 20000;
    Pixmap p = XCreatePixmap(d, DefaultRootWindow(d), 512, 512, 24);
    GC gc = XCreateGC(d, p, 0, NULL);
    XSetForeground(d, gc, 0x112233);
    uint64_t start = now_ns();
    for (int i = 0; i < n; i++) {
        int x = i % 480;
        int y = (i * 7) % 480;
        XFillRectangle(d, p, gc, x, y, 16, 16);
        XDrawLine(d, p, gc, 0, y, 511, y);
    }
    XSync(d, False);
    printf("draw_batch_us %.2f\n", elapsed_us(start, now_ns()) / n);
    XFreeGC(d, gc);
    XFreePixmap(d, p);
}

static void event_batch(Display *d, Window root) {
    Window w = XCreateSimpleWindow(d, root, 0, 0, 100, 100, 0, 0, 0);
    XSelectInput(d, w, PropertyChangeMask);
    const int n = 1000;
    uint64_t start = now_ns();
    for (int i = 0; i < n; i++) {
        XEvent ev;
        memset(&ev, 0, sizeof(ev));
        ev.xclient.type = ClientMessage;
        ev.xclient.window = w;
        ev.xclient.message_type = XA_STRING;
        ev.xclient.format = 8;
        ev.xclient.data.b[0] = (char)i;
        if (!XSendEvent(d, w, False, PropertyChangeMask, &ev)) {
            fprintf(stderr, "XSendEvent failed\n");
            exit(1);
        }
    }
    XSync(d, False);
    for (int i = 0; i < n; i++) {
        XEvent ev;
        XNextEvent(d, &ev);
        if (ev.type != ClientMessage) {
            fprintf(stderr, "unexpected event %d\n", ev.type);
            exit(1);
        }
    }
    printf("event_send_drain_us %.2f\n", elapsed_us(start, now_ns()) / n);
    XDestroyWindow(d, w);
}

static void sync_roundtrip(Display *d) {
    const int n = 2000;
    uint64_t start = now_ns();
    for (int i = 0; i < n; i++)
        XSync(d, False);
    printf("sync_roundtrip_us %.2f\n", elapsed_us(start, now_ns()) / n);
}

int main(void) {
    Display *d = XOpenDisplay(NULL);
    if (!d) {
        fprintf(stderr, "cannot open display\n");
        return 1;
    }
    Window root = DefaultRootWindow(d);
    printf("screen %dx%d depth %d\n", DisplayWidth(d, DefaultScreen(d)),
           DisplayHeight(d, DefaultScreen(d)), DefaultDepth(d, DefaultScreen(d)));
    open_close(d);
    sync_roundtrip(d);
    window_batch(d, root);
    property_batch(d, root);
    draw_batch(d);
    event_batch(d, root);
    XCloseDisplay(d);
    return 0;
}
