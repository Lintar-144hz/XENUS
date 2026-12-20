/*
 * XENUS - utility helpers
 */
#include "xenus.h"
#include "util_internal.h"

#include <xenus/security.h>

#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <fcntl.h>
#include <sys/types.h>

/* internal: subject of the most recent security exec gate (core.c) */
const char *xenus__last_exec_subject(void);

static int coalescible_event(const XEvent *a, const XEvent *b)
{
    if (a->type != b->type)
        return 0;
    switch (a->type) {
    case MotionNotify:
        return a->xmotion.window == b->xmotion.window;
    case Expose:
        return a->xexpose.window == b->xexpose.window;
    case ConfigureNotify:
        return a->xconfigure.window == b->xconfigure.window;
    default:
        return 0;
    }
}

int event_next_coalesced(XEvent *ev)
{
    XEvent next;
    int merged = 0;

    XNextEvent(sc.dpy, ev);
    while (merged < 32 && XEventsQueued(sc.dpy, QueuedAlready) > 0) {
        XPeekEvent(sc.dpy, &next);
        if (!coalescible_event(ev, &next))
            break;
        XNextEvent(sc.dpy, &next);
        *ev = next;
        merged++;
    }
    if (ev->type == Expose && merged > 0)
        ev->xexpose.count = 0;
    return merged;
}

/*
 * Publish the window that owns the X input focus on the root window.  A
 * single tracked value (sc.focus_win) keeps the property in step with the
 * focus we actually set - for managed clients and our own application
 * windows alike.
 */
void update_active_property(void)
{
    if (!sc.dpy || sc.root == None || sc.atom_net_active == None)
        return;
    if (sc.focus_win == None)
        XDeleteProperty(sc.dpy, sc.root, sc.atom_net_active);
    else
        XChangeProperty(sc.dpy, sc.root, sc.atom_net_active, XA_WINDOW, 32,
                        PropModeReplace, (unsigned char *)&sc.focus_win, 1);
}

/*
 * Set the X input focus and remember which window owns it, so the taskbar
 * can mark exactly one entry as focused.  Every internal focus grab must
 * go through here instead of calling XSetInputFocus() directly.
 */
void focus_track(Window w)
{
    if (!sc.dpy)
        return;
    sc.focus_win = w;
    XSetInputFocus(sc.dpy, w, RevertToPointerRoot, CurrentTime);
    update_active_property();            /* single source of truth */
}

/* focus is leaving w (window hidden/closed): forget it and republish */
void focus_drop(Window w)
{
    if (sc.focus_win != w)
        return;
    sc.focus_win = None;
    update_active_property();
}

void log_msg(const char *fmt, ...)
{
    va_list ap;
    va_start(ap, fmt);
    fputs("[xenus] ", stderr);
    vfprintf(stderr, fmt, ap);
    fputc('\n', stderr);
    va_end(ap);
}

void die(const char *fmt, ...)
{
    va_list ap;
    va_start(ap, fmt);
    fputs("[xenus] fatal: ", stderr);
    vfprintf(stderr, fmt, ap);
    fputc('\n', stderr);
    va_end(ap);
    exit(1);
}


/* Apply XENUS terminal colors only to xterm and uxterm commands. */
static const char *spawn_xterm_theme(const char *cmd,
                                     char *out, size_t size)
{
    const char *p = cmd, *end, *base, *q;
    int n;
    size_t len;

    while (*p == ' ' || *p == '\t')
        p++;

    end = p;
    while (*end && *end != ' ' && *end != '\t')
        end++;

    base = p;
    for (q = p; q < end; q++)
        if (*q == '/')
            base = q + 1;

    len = (size_t)(end - base);
    if (!((len == 5 && strncmp(base, "xterm", 5) == 0) ||
          (len == 6 && strncmp(base, "uxterm", 6) == 0)))
        return cmd;

    n = snprintf(out, size,
                 "%.*s -bg #101010 -fg #f2f2f2 -cr #30d158%s",
                 (int)(end - cmd), cmd, end);

    if (n < 0 || (size_t)n >= size)
        return cmd;

    return out;
}

/*
 * Split a plain command line into argv.  Returns 0 when the line needs a
 * shell (quoting, redirection, globbing, expansion, assignments), so the
 * caller can fall back to /bin/sh -c.  Direct exec skips one process and one
 * shell startup on every launch, which is what the device actually pays for.
 */
int xenus__spawn_split_simple(char *buf, char **argv, int max)
{
    /* '#' is deliberately absent: it is only a shell comment at the start of
       a word, and the xterm theme passes "#101010"-style colours as plain
       argv.  Treating it as shell syntax silently swallowed the value. */
    static const char meta[] = "|&;<>()$`\\\"'*?[]{}~!\n=";
    char *p = buf;
    int n = 0;

    if (strpbrk(buf, meta))
        return 0;
    while (*p) {
        while (*p == ' ' || *p == '\t')
            p++;
        if (!*p)
            break;
        if (n >= max - 1)
            return 0;
        argv[n++] = p;
        while (*p && *p != ' ' && *p != '\t')
            p++;
        if (*p)
            *p++ = '\0';
    }
    argv[n] = NULL;
    return n;
}

/*
 * Run a command through /bin/sh in its own session.  The X connection fd and
 * the instance lock fd are closed in the child so it never inherits them.
 *
 * Every command first passes the XENUS security policy gate (resolve ->
 * scan -> trust -> decide, fail-closed).  DENY is refused here and audited.
 * RESTRICT/SANDBOX children apply their restrictions before exec and
 * acknowledge them over a CLOEXEC pipe; without a verified ack the parent
 * never lets the run continue silently - denied runs are audited too.
 */
void spawn(const char *cmd)

{
    char themed_cmd[4096];
    const char *run_cmd;
    pid_t pid;
    xenus_decision_t dec = XENUS_DECIDE_DENY;
    int pfd[2] = { -1, -1 };
    char app_subject[64] = "";
    const char *subject;

    if (!cmd || !*cmd)
        return;

    run_cmd = spawn_xterm_theme(cmd, themed_cmd, sizeof(themed_cmd));

    /* access-control gate: logs DENY / FEATURE_UNAVAILABLE */
    if (xenus_security_gate_exec(run_cmd, &dec) != XENUS_OK)
        dec = XENUS_DECIDE_DENY;
    subject = xenus__last_exec_subject();
    if (dec != XENUS_DECIDE_DENY)
        (void)xenus_security_register_app(run_cmd, NULL, app_subject,
                                          sizeof(app_subject));
    if (dec == XENUS_DECIDE_DENY) {
        log_msg("spawn: blocked by security policy (%s)", subject);
        return;
    }

    if (dec != XENUS_DECIDE_ALLOW && pipe(pfd) != 0) {
        /* fail-closed: no verified channel for restrictions -> no run */
        xenus_audit_log(XENUS_AUDIT_SANDBOX_FAILED, subject, 80,
                       "cannot establish restriction channel");
        log_msg("spawn: cannot restrict (%s)", subject);
        return;
    }

    pid = fork();
    if (pid < 0) {
        if (pfd[0] >= 0) {
            close(pfd[0]);
            close(pfd[1]);
        }
        log_msg("fork failed");
        return;
    }
    if (pid > 0) {
        char ack = 0;
        ssize_t n;

        if (pfd[1] >= 0)
            close(pfd[1]);
        if (pfd[0] < 0)
            return;
        n = read(pfd[0], &ack, 1);
        close(pfd[0]);
        if (n == 1 && ack == 'O') {
            if (dec == XENUS_DECIDE_SANDBOX)
                xenus_audit_log(XENUS_AUDIT_SANDBOX_CREATED, subject, 0,
                               "sandbox verified");
            else
                xenus_audit_log(XENUS_AUDIT_PROCESS_RESTRICTED, subject, 0,
                               "restrictions verified");
        } else {
            xenus_audit_log(XENUS_AUDIT_SANDBOX_FAILED, subject, 80,
                           "child failed to apply restrictions");
            log_msg("spawn: restriction failed (%s)", subject);
        }
        return;
    }

    /* child */
    setsid();
    if (sc.dpy)
        close(ConnectionNumber(sc.dpy));
    if (sc.lock_fd >= 0)
        close(sc.lock_fd);
    if (pfd[0] >= 0)
        close(pfd[0]);

    if (dec != XENUS_DECIDE_ALLOW) {
        xenus_sandbox_tier_t tier =
            (dec == XENUS_DECIDE_SANDBOX) ? XENUS_SANDBOX_FULL
                                         : XENUS_SANDBOX_RESTRICT;
        char ack = 'F';

        if (xenus_sandbox_apply(tier) == XENUS_OK)
            ack = 'O';
        if (pfd[1] >= 0) {
            (void)!write(pfd[1], &ack, 1);
            close(pfd[1]);
        }
        if (ack != 'O')
            _exit(126);                 /* fail-closed: never run loose */
    }

    {
        int fd = open("/dev/null", O_RDWR);
        if (fd >= 0) {
            dup2(fd, STDIN_FILENO);
            dup2(fd, STDOUT_FILENO);
            dup2(fd, STDERR_FILENO);
            if (fd > STDERR_FILENO)
                close(fd);
        }
    }
    {
        char plain[4096];
        char *argv[64];
        size_t len = strlen(run_cmd);

        if (len < sizeof(plain)) {
            memcpy(plain, run_cmd, len + 1);
            if (xenus__spawn_split_simple(plain, argv, 64)) {
                execvp(argv[0], argv);
                _exit(127);
            }
        }
    }
    execl("/bin/sh", "sh", "-c", run_cmd, (char *)NULL);
    _exit(127);
}

/* quote s for /bin/sh into out: always single-quoted, embedded ' escaped */
void shell_quote(char *out, size_t size, const char *s)
{
    size_t o = 0;

    if (size == 0)
        return;
    if (!s)
        s = "";
    if (o + 1 < size)
        out[o++] = '\'';
    for (; *s && o + 3 < size; s++) {
        if (*s == '\'') {
            if (o + 4 >= size)
                break;
            out[o++] = '\'';
            out[o++] = '\\';
            out[o++] = '\'';
            out[o++] = '\'';
        } else {
            out[o++] = *s;
        }
    }
    if (o + 1 < size)
        out[o++] = '\'';
    out[o] = '\0';
}

unsigned long parse_color(const char *str, unsigned long fallback)
{
    XColor color, exact;

    if (!str || !*str || !sc.dpy)
        return fallback;

    if (XAllocNamedColor(sc.dpy, sc.cmap, str, &color, &exact))
        return color.pixel;
    if (XParseColor(sc.dpy, sc.cmap, str, &color) &&
        XAllocColor(sc.dpy, sc.cmap, &color))
        return color.pixel;

    log_msg("cannot parse colour '%s', using fallback", str);
    return fallback;
}

/* parse "#rrggbb" / "rgb:rr/gg/bb" into 0-255 components; 0 on failure */
int color_rgb(const char *str, int *r, int *g, int *b)
{
    unsigned int rv = 0, gv = 0, bv = 0;
    int n;

    if (!str)
        return 0;
    if (str[0] == '#' && strlen(str) >= 7) {
        n = sscanf(str + 1, "%2x%2x%2x", &rv, &gv, &bv);
        if (n != 3)
            return 0;
    } else if (strncmp(str, "rgb:", 4) == 0) {
        n = sscanf(str + 4, "%x/%x/%x", &rv, &gv, &bv);
        if (n != 3)
            return 0;
        rv &= 0xff;
        gv &= 0xff;
        bv &= 0xff;
    } else {
        XColor xc;

        if (!sc.dpy || !XParseColor(sc.dpy, sc.cmap, str, &xc))
            return 0;
        rv = (unsigned)(xc.red >> 8);
        gv = (unsigned)(xc.green >> 8);
        bv = (unsigned)(xc.blue >> 8);
    }
    *r = (int)rv;
    *g = (int)gv;
    *b = (int)bv;
    return 1;
}

char *str_trim(char *s)
{
    char *end;
    size_t len;

    if (!s)
        return s;
    len = strlen(s);
    while (len && (s[len - 1] == '\n' || s[len - 1] == '\r' ||
                   s[len - 1] == ' ' || s[len - 1] == '\t'))
        s[--len] = '\0';
    while (*s == ' ' || *s == '\t')
        s++;
    end = s + strlen(s);
    while (end > s && (end[-1] == ' ' || end[-1] == '\t'))
        *--end = '\0';
    return s;
}

void str_copy(char *dst, size_t size, const char *src)
{
    size_t len;

    if (size == 0)
        return;
    len = src ? strlen(src) : 0;
    if (len >= size)
        len = size - 1;
    if (len)
        memcpy(dst, src, len);
    dst[len] = '\0';
}

int text_width(const char *s)
{
    if (!s)
        return 0;
    if (sc.font)
        return XTextWidth(sc.font, s, (int)strlen(s));
    return (int)strlen(s) * 7;
}

/* truncate src so it fits into max_w pixels, appending "..." when needed */
void fit_text(char *dst, size_t dst_size, const char *src, int max_w)
{
    size_t len;

    if (dst_size == 0)
        return;
    if (!src) {
        dst[0] = '\0';
        return;
    }
    str_copy(dst, dst_size, src);
    if (text_width(dst) <= max_w)
        return;
    len = strlen(dst);
    while (len > 0) {
        len--;
        dst[len] = '\0';
        if (len >= 3) {
            dst[len - 3] = '.';
            dst[len - 2] = '.';
            dst[len - 1] = '.';
            dst[len] = '\0';
        }
        if (text_width(dst) <= max_w)
            return;
        if (len < 4)
            break;
    }
    dst[0] = '\0';
}

void draw_text(Window w, int x, int baseline_y, unsigned long color, const char *s)
{
    int len;

    if (!s)
        return;
    len = (int)strlen(s);
    if (len == 0)
        return;
    XSetForeground(sc.dpy, sc.gc, color);
    if (sc.font)
        XSetFont(sc.dpy, sc.gc, sc.font->fid);
    XDrawString(sc.dpy, w, sc.gc, x, baseline_y, s, len);
}

/* draw text, clipped so it never paints past max_x */
void draw_text_clip(Window w, int x, int max_x, int baseline_y,
                    unsigned long color, const char *s)
{
    char buf[NAME_MAX_LEN];
    int avail = max_x - x;

    if (avail <= 4 || !s)
        return;
    fit_text(buf, sizeof(buf), s, avail);
    draw_text(w, x, baseline_y, color, buf);
}

/*
 * XENUS Harbor app mark: a calm rounded-square window with a quiet title
 * strip.  Used for the title bar icon and the task bar buttons so a
 * window always shows an icon without needing X icon hints from the
 * client.  Corners are cut by 2 px (no compositor needed) for a soft,
 * modern feel; geometry stays a plain square so hit-testing is unchanged.
 */
void draw_win_glyph(Window w, int x, int y, int size, unsigned long fg,
                    unsigned long bg)
{
    int cut = size > 12 ? 2 : 1;

    if (size < 6)
        return;
    XSetForeground(sc.dpy, sc.gc, bg);
    XFillRectangle(sc.dpy, w, sc.gc, x, y, (unsigned)size, (unsigned)size);
    /* body with cut corners */
    XSetForeground(sc.dpy, sc.gc, fg);
    XFillRectangle(sc.dpy, w, sc.gc, x + cut, y,
                   (unsigned)(size - 2 * cut), (unsigned)size);
    XFillRectangle(sc.dpy, w, sc.gc, x, y + cut, (unsigned)size,
                   (unsigned)(size - 2 * cut));
    /* quiet title strip, inset so the mark reads as a window */
    XSetForeground(sc.dpy, sc.gc, bg);
    XFillRectangle(sc.dpy, w, sc.gc, x + 2, y + 2, (unsigned)(size - 4), 3);
    XSetForeground(sc.dpy, sc.gc, fg);
    XFillRectangle(sc.dpy, w, sc.gc, x + 2, y + 2, (unsigned)(size - 4), 1);
}
