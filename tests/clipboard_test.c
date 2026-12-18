/*
 * Clipboard selection tests: real X11 CLIPBOARD ownership, SelectionRequest
 * serving to another client, synchronous paste from a foreign owner and the
 * bounded history.
 *
 * Starts its own Xvfb when DISPLAY is not set.
 */
#define _POSIX_C_SOURCE 200809L
#include "../src/xenus.h"
#include <xenus/clipboard.h>

#include <errno.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

Config cfg;
Xenus sc;

static int fails;

#define CHECK(cond, msg) do { \
    if (!(cond)) { printf("FAIL: %s\n", msg); fails++; } \
    else printf("ok: %s\n", msg); \
} while (0)

/* UI stubs: the selection paths under test never touch the history window. */
int text_width(const char *s) { return (int)strlen(s) * 7; }
int text_width_small(const char *s) { return (int)strlen(s) * 6; }
void draw_text(Window w, int x, int y, unsigned long c, const char *s)
{ (void)w; (void)x; (void)y; (void)c; (void)s; }
void draw_text_clip(Window w, int x, int mx, int y, unsigned long c,
                    const char *s)
{ (void)w; (void)x; (void)mx; (void)y; (void)c; (void)s; }
void draw_text_bold(Window w, int x, int y, unsigned long c, const char *s)
{ (void)w; (void)x; (void)y; (void)c; (void)s; }
void draw_text_small(Window w, int x, int y, unsigned long c, const char *s)
{ (void)w; (void)x; (void)y; (void)c; (void)s; }
unsigned long ui_mix(unsigned long a, unsigned long b, int p)
{ (void)b; (void)p; return a; }
unsigned long ui_dim(unsigned long c, unsigned long b) { (void)b; return c; }
unsigned long ui_yellow(void) { return 0xffff00; }
void ui_round_fill(Window w, int x, int y, int wd, int hg, int r,
                   unsigned long c)
{ (void)w; (void)x; (void)y; (void)wd; (void)hg; (void)r; (void)c; }
void ui_round_outline(Window w, int x, int y, int wd, int hg, int r,
                      unsigned long c)
{ (void)w; (void)x; (void)y; (void)wd; (void)hg; (void)r; (void)c; }
void ui_shape_round(Window w, int wd, int hg, int r)
{ (void)w; (void)wd; (void)hg; (void)r; }
void ui_draw_traffic(Window w, int x, int cy, int a, int h, int b,
                     unsigned long c)
{ (void)w; (void)x; (void)cy; (void)a; (void)h; (void)b; (void)c; }
void focus_track(Window w) { (void)w; }
void focus_drop(Window w) { (void)w; }
void panel_update(void) { }
int reserve_top(void) { return 0; }
int reserve_bottom(void) { return 0; }
void selfdrag_window(Window win, XButtonEvent *ev, int *x, int *y, int w,
                     int h)
{ (void)win; (void)ev; (void)x; (void)y; (void)w; (void)h; }

static pid_t start_xvfb(char *dpy, size_t size)
{
    int n;

    for (n = 98; n < 110; n++) {
        char sock[64];
        pid_t pid;
        int i;

        snprintf(dpy, size, ":%d", n);
        snprintf(sock, sizeof(sock), "/tmp/.X11-unix/X%d", n);
        if (access(sock, F_OK) == 0)
            continue;
        pid = fork();
        if (pid == 0) {
            execlp("Xvfb", "Xvfb", dpy, "-screen", "0", "640x480x24",
                   "-nolisten", "tcp", (char *)NULL);
            _exit(127);
        }
        if (pid < 0)
            return -1;
        setenv("DISPLAY", dpy, 1);
        for (i = 0; i < 50; i++) {
            struct timespec ts = { 0, 100 * 1000 * 1000 };
            Display *probe = XOpenDisplay(NULL);

            if (probe) {
                XCloseDisplay(probe);
                return pid;
            }
            nanosleep(&ts, NULL);
        }
        return pid;
    }
    return -1;
}

/* Child: request CLIPBOARD UTF8_STRING from the owner and verify the text. */
static int request_client(const char *expect)
{
    Display *dpy = XOpenDisplay(NULL);
    Window win;
    Atom sel, target, prop;
    XEvent ev;
    struct pollfd pfd;
    int i;

    if (!dpy)
        return 10;
    win = XCreateSimpleWindow(dpy, DefaultRootWindow(dpy), -1, -1, 1, 1, 0, 0,
                              0);
    sel = XInternAtom(dpy, "CLIPBOARD", False);
    target = XInternAtom(dpy, "UTF8_STRING", False);
    prop = XInternAtom(dpy, "XSEL", False);
    XConvertSelection(dpy, sel, target, prop, win, CurrentTime);
    XFlush(dpy);
    pfd.fd = ConnectionNumber(dpy);
    pfd.events = POLLIN;
    for (i = 0; i < 20; i++) {
        if (poll(&pfd, 1, 100) <= 0)
            continue;
        while (XPending(dpy)) {
            XNextEvent(dpy, &ev);
            if (ev.type == SelectionNotify) {
                Atom type;
                int format;
                unsigned long n, after;
                unsigned char *data = NULL;

                if (ev.xselection.property == None)
                    return 11;
                if (XGetWindowProperty(dpy, win, prop, 0, 1024, True,
                                       AnyPropertyType, &type, &format, &n,
                                       &after, &data) != Success || !data)
                    return 12;
                if (format != 8 || strcmp((char *)data, expect) != 0) {
                    XFree(data);
                    return 13;
                }
                XFree(data);
                XCloseDisplay(dpy);
                return 0;
            }
        }
    }
    return 14;
}

/* Child: own CLIPBOARD with the given text and serve requests for 3 s. */
static int owner_client(const char *text, int ready_fd)
{
    Display *dpy = XOpenDisplay(NULL);
    Window win;
    Atom sel;
    char byte = 'r';
    struct pollfd pfd;
    time_t end = time(NULL) + 3;

    if (!dpy)
        return 20;
    win = XCreateSimpleWindow(dpy, DefaultRootWindow(dpy), -1, -1, 1, 1, 0, 0,
                              0);
    sel = XInternAtom(dpy, "CLIPBOARD", False);
    (void)XInternAtom(dpy, "XSEL", False);
    XSetSelectionOwner(dpy, sel, win, CurrentTime);
    XFlush(dpy);
    if (write(ready_fd, &byte, 1) != 1)
        return 21;
    close(ready_fd);
    pfd.fd = ConnectionNumber(dpy);
    pfd.events = POLLIN;
    while (time(NULL) < end) {
        XEvent ev;

        if (poll(&pfd, 1, 100) <= 0)
            continue;
        while (XPending(dpy)) {
            XNextEvent(dpy, &ev);
            if (ev.type == SelectionRequest) {
                XSelectionRequestEvent *r = &ev.xselectionrequest;
                Atom property = r->property != None ? r->property : r->target;

                XChangeProperty(dpy, r->requestor, property, r->target, 8,
                                PropModeReplace, (unsigned char *)text,
                                (int)strlen(text));
                r->property = property;
                {
                    XEvent reply;

                    memset(&reply, 0, sizeof(reply));
                    reply.xselection.type = SelectionNotify;
                    reply.xselection.requestor = r->requestor;
                    reply.xselection.selection = r->selection;
                    reply.xselection.target = r->target;
                    reply.xselection.property = property;
                    reply.xselection.time = r->time;
                    XSendEvent(dpy, r->requestor, False, NoEventMask, &reply);
                    XFlush(dpy);
                }
            }
        }
    }
    XCloseDisplay(dpy);
    return 0;
}

int main(void)
{
    char dpybuf[32];
    pid_t xvfb = -1;
    int i;

    {
        Display *probe = XOpenDisplay(NULL);

        if (probe)
            XCloseDisplay(probe);
        else {
            xvfb = start_xvfb(dpybuf, sizeof(dpybuf));
            (void)dpybuf;
            if (xvfb < 0) {
                printf("SKIP: cannot start Xvfb\n");
                return 0;
            }
        }
    }

    printf("== clipboard ==\n");
    memset(&sc, 0, sizeof(sc));
    sc.dpy = XOpenDisplay(NULL);
    if (!sc.dpy) {
        printf("SKIP: cannot open display %s\n", getenv("DISPLAY"));
        if (xvfb > 0)
            kill(xvfb, SIGTERM);
        return 0;
    }
    sc.screen = DefaultScreen(sc.dpy);
    sc.root = RootWindow(sc.dpy, sc.screen);
    sc.depth = DefaultDepth(sc.dpy, sc.screen);

    CHECK(clipboard_init() == 0, "selection owner window created");
    CHECK(clipboard_copy("hello clipboard") == 0, "take CLIPBOARD ownership");
    CHECK(clipboard_count() == 1 &&
              strcmp(clipboard_entry(0), "hello clipboard") == 0,
          "copied text is in the history");
    CHECK(clipboard_copy("hello clipboard") == 0 && clipboard_count() == 1,
          "identical text is not duplicated");
    {
        char out[XENUS_CLIP_MAX];

        CHECK(clipboard_paste(out, sizeof(out)) == 15 &&
                  strcmp(out, "hello clipboard") == 0,
              "paste returns our own cached text");
    }

    /* Another client requests the selection from the XENUS server. */
    {
        pid_t child = fork();
        int status = -1;

        if (child == 0)
            _exit(request_client("hello clipboard"));
        for (i = 0; i < 60; i++) {
            struct pollfd pfd;
            XEvent ev;

            while (XPending(sc.dpy)) {
                XNextEvent(sc.dpy, &ev);
                clipboard_handle_event(&ev);
            }
            if (waitpid(child, &status, WNOHANG) == child)
                break;
            pfd.fd = ConnectionNumber(sc.dpy);
            pfd.events = POLLIN;
            poll(&pfd, 1, 50);
        }
        if (status == -1) {
            kill(child, SIGKILL);
            waitpid(child, &status, 0);
        }
        CHECK(WIFEXITED(status) && WEXITSTATUS(status) == 0,
              "foreign client received the served CLIPBOARD text");
    }

    /* Paste from a foreign owner through the real conversion path. */
    {
        int pipefd[2];
        pid_t child;
        char ready;
        char out[XENUS_CLIP_MAX];

        if (pipe(pipefd) != 0)
            return 1;
        child = fork();
        if (child == 0) {
            close(pipefd[0]);
            _exit(owner_client("from-child", pipefd[1]));
        }
        close(pipefd[1]);
        CHECK(read(pipefd[0], &ready, 1) == 1, "foreign owner is ready");
        close(pipefd[0]);
        CHECK(clipboard_paste(out, sizeof(out)) == 10 &&
                  strcmp(out, "from-child") == 0,
              "paste reads a foreign CLIPBOARD owner");
        kill(child, SIGKILL);
        waitpid(child, NULL, 0);
    }

    clipboard_clear_history();
    CHECK(clipboard_count() == 0, "history can be cleared");
    clipboard_shutdown();
    CHECK(clipboard_open() == 0, "history window is closed");

    XCloseDisplay(sc.dpy);
    if (xvfb > 0) {
        kill(xvfb, SIGTERM);
        waitpid(xvfb, NULL, 0);
    }
    printf("%s: %d failure(s)\n", fails ? "FAILED" : "PASSED", fails);
    return fails ? 1 : 0;
}
