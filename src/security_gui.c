/*
 * XENUS Security Center - the built-in security application window.
 *
 * Integrates protection status, Linux/Android/PRoot mechanism detection,
 * application trust, per-app permissions, access-control policy, audit
 * log and screen-lock account protection.  Every control is wired to the
 * security backend; no scanner or decoy subsystems remain.
 */
#include "xenus.h"
#include "auth_screen.h"
#include <X11/keysym.h>
#include <xenus/ucore.h>
#include <xenus/security.h>
#include <xenus/security_resource.h>

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define SG_W 600
#define SG_H 720
#define SG_TITLE 30
#define SG_PAD 10
#define SG_CONTENT_Y 192
#define SG_MAX_BTNS 64
#define SG_AUDIT_ROWS 20
#define SG_AUDIT_ROW 18

#define SG_OK   0x7fb08aUL
#define SG_WARN 0xc9a86aUL
#define SG_BAD  0xc07a7aUL

typedef struct {
    int x, y, w, h;
    int id;
    char label[32];
} SecBtn;

static Window sg_win;
static WinFx sg_fx;
static int sg_open;
static int sg_close_pending;
static int sg_x, sg_y;
static SecBtn sg_btns[SG_MAX_BTNS];
static int sg_nbtns;
static int sg_hover = -1;
static int sg_hover_light = -1;
static int sg_tab;
static int sg_app_idx;
static int sg_log_off;
static char sg_auth_password[128];
static char sg_auth_confirm[128];
static char sg_auth_status[128] = "Create a password to enable screen lock";
static int sg_auth_focus;
static int sg_auth_y, sg_auth_x1, sg_auth_x2, sg_auth_w1, sg_auth_w2;

uint32_t xenus_event_now_ms(void);

static void sg_draw(void);

static void sg_wipe(char *buf, size_t len)
{
    volatile unsigned char *p = (volatile unsigned char *)buf;

    while (len--)
        *p++ = 0;
}

static void sg_auth_remove(void)
{
    if (!sg_auth_password[0]) {
        snprintf(sg_auth_status, sizeof(sg_auth_status),
                 "Enter current password first");
    } else if (xenus_auth_disable(sg_auth_password) == 0) {
        snprintf(sg_auth_status, sizeof(sg_auth_status),
                 "Screen lock password removed");
        sg_wipe(sg_auth_password, sizeof(sg_auth_password));
        sg_wipe(sg_auth_confirm, sizeof(sg_auth_confirm));
        sg_auth_focus = 0;
    } else {
        snprintf(sg_auth_status, sizeof(sg_auth_status),
                 "Incorrect password - not removed");
        sg_wipe(sg_auth_password, sizeof(sg_auth_password));
    }
    sg_draw();
}

static void sg_auth_submit(void)
{
    if (xenus_auth_enabled()) {
        snprintf(sg_auth_status, sizeof(sg_auth_status),
                 "Password is already enabled");
    } else if (!sg_auth_password[0]) {
        snprintf(sg_auth_status, sizeof(sg_auth_status),
                 "Enter a password first");
    } else if (strcmp(sg_auth_password, sg_auth_confirm) != 0) {
        snprintf(sg_auth_status, sizeof(sg_auth_status),
                 "Passwords do not match");
    } else if (xenus_auth_set_password(sg_auth_password) == 0) {
        snprintf(sg_auth_status, sizeof(sg_auth_status),
                 "Password saved - screen lock enabled");
        sg_wipe(sg_auth_password, sizeof(sg_auth_password));
        sg_wipe(sg_auth_confirm, sizeof(sg_auth_confirm));
        sg_auth_focus = 0;
    } else {
        snprintf(sg_auth_status, sizeof(sg_auth_status),
                 "Could not save password");
    }
    sg_draw();
}

static void sg_lock_now(void)
{
    if (!xenus_auth_enabled()) {
        snprintf(sg_auth_status, sizeof(sg_auth_status),
                 "Set a password before locking");
        sg_draw();
        return;
    }
    security_gui_hide();
    if (auth_screen_open() != 0) {
        snprintf(sg_auth_status, sizeof(sg_auth_status),
                 "Unable to open lock screen");
        security_gui_show();
        sg_draw();
        return;
    }
    if (xenus_auth_lock() != 0) {
        auth_screen_close();
        snprintf(sg_auth_status, sizeof(sg_auth_status),
                 "Unable to lock session");
        security_gui_show();
        sg_draw();
    }
}

/* --------------------------------------------------------------- layout -- */

static void sg_btn(int x, int y, int w, int h, int id, const char *label)
{
    if (sg_nbtns >= SG_MAX_BTNS)
        return;
    sg_btns[sg_nbtns].x = x;
    sg_btns[sg_nbtns].y = y;
    sg_btns[sg_nbtns].w = w;
    sg_btns[sg_nbtns].h = h;
    sg_btns[sg_nbtns].id = id;
    str_copy(sg_btns[sg_nbtns].label, sizeof(sg_btns[0].label), label);
    sg_nbtns++;
}

static void sg_paint_btn(const SecBtn *b, int active, int enabled, int hover)
{
    int cx = b->x + b->w / 2;
    unsigned long bg;

    if (!enabled)
        bg = ui_mix(cfg.col_panel_bg, 0xffffffUL, 5);
    else if (active)
        bg = ui_accent();
    else if (hover)
        bg = ui_mix(cfg.col_panel_bg, 0xffffffUL, 17);
    else
        bg = ui_mix(cfg.col_panel_bg, 0xffffffUL, 10);
    ui_round_fill(sg_win, b->x, b->y, b->w, b->h, 7, bg);
    ui_round_outline(sg_win, b->x, b->y, b->w, b->h, 7,
                     active && enabled ? ui_mix(ui_accent(), 0xffffffUL, 18)
                                       : ui_mix(cfg.col_panel_bg, 0xffffffUL, 17));
    draw_text(sg_win, cx - text_width(b->label) / 2,
              b->y + (b->h + sc.font_ascent - sc.font_descent) / 2,
              !enabled ? ui_dim(cfg.col_menu_fg, cfg.col_panel_bg)
                       : active ? 0xffffffUL : cfg.col_menu_fg, b->label);
}

static void sg_paint_id(int id, int active, int enabled)
{
    int i;

    for (i = 0; i < sg_nbtns; i++) {
        if (sg_btns[i].id == id) {
            sg_paint_btn(&sg_btns[i], active, enabled, sg_hover == i);
            return;
        }
    }
}

static void sg_card(int y, int h)
{
    ui_round_fill(sg_win, SG_PAD, y, SG_W - 2 * SG_PAD, h, 12,
                  ui_mix(cfg.col_panel_bg, 0xffffffUL, 7));
    ui_round_outline(sg_win, SG_PAD, y, SG_W - 2 * SG_PAD, h, 12,
                     ui_mix(cfg.col_panel_bg, 0xffffffUL, 14));
    XSetForeground(sc.dpy, sc.gc, ui_mix(cfg.col_panel_bg, 0xffffffUL, 10));
    XDrawLine(sc.dpy, sg_win, sc.gc, SG_PAD + 12, y + 26,
              SG_W - SG_PAD - 12, y + 26);
}

static void sg_section(int top, const char *title)
{
    draw_text_bold(sg_win, SG_PAD + 12, top + sc.font_ascent,
                   cfg.col_panel_fg, title);
}

static unsigned long sg_state_color(xenus_feature_state_t s)
{
    if (s == XENUS_FEATURE_AVAILABLE)
        return SG_OK;
    if (s == XENUS_FEATURE_LIMITED)
        return SG_WARN;
    return ui_dim(cfg.col_menu_fg, cfg.col_panel_bg);
}

/* --------------------------------------------------------------- paint -- */

static void sg_draw_overview(const xenus_security_features_t *f)
{
    int cx0 = SG_PAD + 10;
    int cx1 = SG_W - SG_PAD - 10;
    int y = SG_CONTENT_Y;
    int row;
    char buf[256];
    char lim[128];

    sg_card(y, 288);
    sg_section(y, "Linux mechanisms (detected)");
    {
        struct { const char *label; xenus_feature_state_t state; } rows[8];
        int i;

        rows[0].label = "Kernel enforcement";
        rows[0].state = f->kernel_enforcement;
        rows[1].label = "No new privileges";
        rows[1].state = f->no_new_privs;
        rows[2].label = "Resource limits (rlimit)";
        rows[2].state = f->rlimit;
        rows[3].label = "Seccomp BPF";
        rows[3].state = f->seccomp;
        rows[4].label = "Mount namespace isolation";
        rows[4].state = f->fs;
        rows[5].label = "Filesystem permissions";
        rows[5].state = f->fs_permissions;
        rows[6].label = "UID / GID separation";
        rows[6].state = f->uid_gid;
        rows[7].label = "AppArmor";
        rows[7].state = f->apparmor;
        for (i = 0; i < 8; i++) {
            int ry = y + 44 + i * 20;
            const char *st = xenus_feature_state_name(rows[i].state);
            unsigned long col = sg_state_color(rows[i].state);

            if (i == 7 && f->apparmor_enforced) {
                st = "CONFINED";
                col = SG_OK;
            } else if (i == 7 && rows[i].state == XENUS_FEATURE_AVAILABLE) {
                st = "AVAILABLE (no profile)";
                col = SG_WARN;
            }
            draw_text(sg_win, cx0, ry, cfg.col_menu_fg, rows[i].label);
            draw_text(sg_win, cx1 - text_width(st), ry, col, st);
        }
    }
    snprintf(buf, sizeof(buf), "Environment: %s%s%s",
             f->proot ? "PRoot" : "native Linux",
             f->android ? " / Android" : "",
             f->proot ? "  (kernel controls limited)" : "");
    fit_text(buf, sizeof(buf), buf, cx1 - cx0);
    draw_text(sg_win, cx0, y + 216, cfg.col_title_fg_inactive, buf);
    if (xenus_resource_describe(lim, sizeof(lim)) == XENUS_OK) {
        snprintf(buf, sizeof(buf), "Sandbox limits: %s", lim);
        fit_text(buf, sizeof(buf), buf, cx1 - cx0);
        draw_text(sg_win, cx0, y + 234, cfg.col_title_fg_inactive, buf);
    }
    snprintf(buf, sizeof(buf),
             "Policy gate and audit ring are active in-process. "
             "Kernel containment applies only to sandboxed launches.");
    fit_text(buf, sizeof(buf), buf, cx1 - cx0);
    draw_text(sg_win, cx0, y + 258, cfg.col_title_fg_inactive, buf);
    (void)row;

    /* account protection */
    y = SG_CONTENT_Y + 298;
    sg_card(y, 180);
    sg_section(y, "Screen Lock & Account Protection");
    {
        int fy = y + 44;
        int bx;
        char mask1[128], mask2[128];
        int enabled = xenus_auth_enabled();

        memset(mask1, '*', strlen(sg_auth_password));
        mask1[strlen(sg_auth_password)] = '\0';
        memset(mask2, '*', strlen(sg_auth_confirm));
        mask2[strlen(sg_auth_confirm)] = '\0';
        sg_auth_y = fy;

        if (!enabled) {
            sg_auth_x1 = cx0;
            sg_auth_w1 = 190;
            sg_auth_x2 = sg_auth_x1 + sg_auth_w1 + 10;
            sg_auth_w2 = 190;
            bx = cx1 - 82;
            draw_text(sg_win, sg_auth_x1, fy - 4, cfg.col_title_fg_inactive,
                      "New password");
            draw_text(sg_win, sg_auth_x2, fy - 4, cfg.col_title_fg_inactive,
                      "Confirm password");
            ui_round_fill(sg_win, sg_auth_x1, fy, sg_auth_w1, 26, 6,
                          ui_mix(cfg.col_panel_bg, 0xffffffUL, 10));
            ui_round_fill(sg_win, sg_auth_x2, fy, sg_auth_w2, 26, 6,
                          ui_mix(cfg.col_panel_bg, 0xffffffUL, 10));
            XSetForeground(sc.dpy, sc.gc,
                           sg_auth_focus == 1 ? ui_accent()
                                              : ui_mix(cfg.col_panel_bg, 0xffffffUL, 18));
            XDrawRectangle(sc.dpy, sg_win, sc.gc, sg_auth_x1, fy,
                           sg_auth_w1, 26);
            XSetForeground(sc.dpy, sc.gc,
                           sg_auth_focus == 2 ? ui_accent()
                                              : ui_mix(cfg.col_panel_bg, 0xffffffUL, 18));
            XDrawRectangle(sc.dpy, sg_win, sc.gc, sg_auth_x2, fy,
                           sg_auth_w2, 26);
            draw_text_clip(sg_win, sg_auth_x1 + 8, sg_auth_x1 + sg_auth_w1 - 8,
                           fy + 17, cfg.col_menu_fg,
                           mask1[0] ? mask1 : "Password");
            draw_text_clip(sg_win, sg_auth_x2 + 8, sg_auth_x2 + sg_auth_w2 - 8,
                           fy + 17, cfg.col_menu_fg,
                           mask2[0] ? mask2 : "Repeat");
            sg_btn(bx, fy, 82, 26, 20, "Save");
            sg_paint_id(20, 0, 1);
        } else {
            sg_auth_x1 = cx0;
            sg_auth_w1 = 240;
            sg_auth_x2 = 0;
            sg_auth_w2 = 0;
            draw_text(sg_win, sg_auth_x1, fy - 4, cfg.col_title_fg_inactive,
                      "Current password");
            ui_round_fill(sg_win, sg_auth_x1, fy, sg_auth_w1, 26, 6,
                          ui_mix(cfg.col_panel_bg, 0xffffffUL, 10));
            XSetForeground(sc.dpy, sc.gc,
                           sg_auth_focus == 1 ? ui_accent()
                                              : ui_mix(cfg.col_panel_bg, 0xffffffUL, 18));
            XDrawRectangle(sc.dpy, sg_win, sc.gc, sg_auth_x1, fy,
                           sg_auth_w1, 26);
            draw_text_clip(sg_win, sg_auth_x1 + 8, sg_auth_x1 + sg_auth_w1 - 8,
                           fy + 17, cfg.col_menu_fg,
                           mask1[0] ? mask1 : "Enter password");
            sg_btn(cx1 - 172, fy, 82, 26, 21, "Remove");
            sg_btn(cx1 - 84, fy, 84, 26, 22, "Lock Now");
            sg_paint_id(21, 0, 1);
            sg_paint_id(22, 0, 1);
        }
        fit_text(buf, sizeof(buf), sg_auth_status, cx1 - cx0);
        draw_text(sg_win, cx0, y + 104, cfg.col_title_fg_inactive, buf);
        snprintf(buf, sizeof(buf),
                 "Password status: %s  |  Lock screen uses the existing "
                 "XENUS authentication backend.",
                 enabled ? "enabled" : "disabled");
        fit_text(buf, sizeof(buf), buf, cx1 - cx0);
        draw_text(sg_win, cx0, y + 124, cfg.col_title_fg_inactive, buf);
    }
    (void)SG_AUDIT_ROWS;
    (void)SG_AUDIT_ROW;
}

static void sg_draw_apps(void)
{
    int cx0 = SG_PAD + 10;
    int cx1 = SG_W - SG_PAD - 10;
    int y = SG_CONTENT_Y;
    int n = xenus_security_app_count();
    xenus_security_app_t app;
    int have;
    char buf[256];
    int i;

    if (n > 0 && sg_app_idx >= n)
        sg_app_idx = n - 1;
    if (sg_app_idx < 0)
        sg_app_idx = 0;
    have = n > 0 && xenus_security_app_get(sg_app_idx, &app) == XENUS_OK;

    sg_card(y, 148);
    sg_section(y, "Application Trust");
    if (!have) {
        draw_text(sg_win, cx0, y + 52, cfg.col_menu_fg,
                  "No tracked applications yet.");
        draw_text(sg_win, cx0, y + 72, cfg.col_title_fg_inactive,
                  "Applications are registered automatically when launched.");
        draw_text(sg_win, cx0, y + 92, cfg.col_title_fg_inactive,
                  "New entries appear here with minimal permissions.");
    } else {
        const char *tn = app.trust == XENUS_TRUST_TRUSTED ? "Trusted"
                       : app.trust == XENUS_TRUST_UNTRUSTED ? "Untrusted"
                       : app.trust == XENUS_TRUST_BLOCKED ? "Blocked"
                       : "Unknown";
        unsigned long tc = app.trust == XENUS_TRUST_TRUSTED ? SG_OK
                         : app.trust == XENUS_TRUST_BLOCKED ? SG_BAD
                         : app.trust == XENUS_TRUST_UNTRUSTED ? SG_WARN
                         : cfg.col_title_fg_inactive;

        snprintf(buf, sizeof(buf), "%s  (%d/%d)", app.label,
                 sg_app_idx + 1, n);
        draw_text_bold(sg_win, cx0, y + 48, cfg.col_panel_fg, buf);
        draw_text(sg_win, cx1 - text_width(tn), y + 48, tc, tn);
        /* show the path, clipped if it is long */
        {
            char path[256];

            str_copy(path, sizeof(path), app.path);
            fit_text(buf, sizeof(buf), path, cx1 - cx0);
            draw_text(sg_win, cx0, y + 66, cfg.col_title_fg_inactive, buf);
        }
        snprintf(buf, sizeof(buf), "Subject: %s  |  caps 0x%x", app.subject,
                 (unsigned)app.caps);
        draw_text(sg_win, cx0, y + 84, cfg.col_title_fg_inactive, buf);

        sg_btn(cx0, y + 104, 78, 24, 31, "Trusted");
        sg_btn(cx0 + 84, y + 104, 78, 24, 32, "Untrusted");
        sg_btn(cx0 + 168, y + 104, 78, 24, 33, "Blocked");
        sg_btn(cx0 + 252, y + 104, 78, 24, 34, "Forget");
        sg_paint_id(31, app.trust == XENUS_TRUST_TRUSTED, 1);
        sg_paint_id(32, app.trust == XENUS_TRUST_UNTRUSTED, 1);
        sg_paint_id(33, app.trust == XENUS_TRUST_BLOCKED, 1);
        sg_paint_id(34, 0, 1);

        sg_btn(cx1 - 74, y + 12, 30, 20, 35, "<");
        sg_btn(cx1 - 38, y + 12, 30, 20, 36, ">");
        sg_paint_id(35, 0, sg_app_idx > 0);
        sg_paint_id(36, 0, sg_app_idx + 1 < n);
    }

    y = SG_CONTENT_Y + 158;
    sg_card(y, 350);
    sg_section(y, "Application Permissions");
    draw_text(sg_win, cx0, y + 42, cfg.col_title_fg_inactive,
              have ? "Click a capability to grant or revoke it for this app."
                   : "Select a tracked application to edit its permissions.");
    {
        static const uint32_t caps[10] = {
            XENUS_CAP_FS_READ, XENUS_CAP_FS_WRITE, XENUS_CAP_FS_EXEC,
            XENUS_CAP_FS_WATCH, XENUS_CAP_NET, XENUS_CAP_DEVICE,
            XENUS_CAP_SPAWN, XENUS_CAP_CONFIG, XENUS_CAP_AUDIT,
            XENUS_CAP_PLUGIN_LOAD
        };
        static const char *const names[10] = {
            "fs.read", "fs.write", "fs.exec", "fs.watch", "net",
            "device", "spawn", "config", "audit", "plugin.load"
        };
        for (i = 0; i < 10; i++) {
            int col = i % 2;
            int row = i / 2;
            int x = cx0 + col * 278;
            int ry = y + 64 + row * 48;
            int on = have && ((app.caps & caps[i]) == caps[i]);
            const char *enf = xenus_capability_enforcement(caps[i]);

            draw_text(sg_win, x, ry + 8, cfg.col_menu_fg, names[i]);
            draw_text_small(sg_win, x + 78, ry + 8,
                            have ? cfg.col_title_fg_inactive
                                 : ui_dim(cfg.col_menu_fg, cfg.col_panel_bg),
                            enf[0] ? enf : "POLICY-LEVEL ONLY");
            sg_btn(x + 220, ry - 4, 42, 20, 100 + i, on ? "ON" : "OFF");
            sg_paint_id(100 + i, on, have);
        }
    }
    draw_text(sg_win, cx0, y + 316, cfg.col_title_fg_inactive,
              "In-process checks are policy-level mediation;");
    draw_text(sg_win, cx0, y + 332, cfg.col_title_fg_inactive,
              "kernel limits are applied by the ENABLED sandbox tier on launch.");
}

static void sg_draw_policy(void)
{
    int cx0 = SG_PAD + 10;
    int cx1 = SG_W - SG_PAD - 10;
    int y = SG_CONTENT_Y;
    char buf[256];
    int i;
    static const char *const descriptions[XENUS_POL_COUNT] = {
        "Allow native plugins that are not trusted to load with zero capabilities.",
        "Reject any plugin whose resolved file is not explicitly trusted.",
        "Block untrusted executable files instead of restricting or sandboxing."
    };

    sg_card(y, 250);
    sg_section(y, "Access Control Policy");
    for (i = 0; i < XENUS_POL_COUNT; i++) {
        int ry = y + 40 + i * 66;
        int on = xenus_policy_get(i);

        draw_text(sg_win, cx0, ry, cfg.col_menu_fg, xenus_policy_name(i));
        fit_text(buf, sizeof(buf), descriptions[i], cx1 - cx0 - 2);
        draw_text_small(sg_win, cx0, ry + 18, cfg.col_title_fg_inactive,
                        buf);
        sg_btn(cx1 - 62, ry - 10, 62, 22, 200 + i, on ? "ON" : "OFF");
        sg_paint_id(200 + i, on, 1);
    }
    draw_text(sg_win, cx0, y + 230, cfg.col_title_fg_inactive,
              "Policy changes are persistent and written to the audit log.");

    y = SG_CONTENT_Y + 260;
    sg_card(y, 170);
    sg_section(y, "Defaults");
    draw_text(sg_win, cx0, y + 46, cfg.col_menu_fg,
              "Require trusted plugins: ON");
    draw_text(sg_win, cx0, y + 66, cfg.col_menu_fg,
              "Allow untrusted plugins: OFF");
    draw_text(sg_win, cx0, y + 86, cfg.col_menu_fg,
              "Deny untrusted executables: OFF (restricted or sandboxed)");
    draw_text(sg_win, cx0, y + 108, cfg.col_title_fg_inactive,
              "Apps default to fs.read + fs.exec only; everything else is denied.");
    sg_btn(cx0, y + 128, 150, 26, 210, "Reset Policy");
    sg_paint_id(210, 0, 1);
}

static void sg_draw_audit(void)
{
    int cx0 = SG_PAD + 10;
    int cx1 = SG_W - SG_PAD - 10;
    int y = SG_CONTENT_Y;
    int n = xenus_audit_count();
    int end = n - sg_log_off;
    int start;
    int row;
    uint32_t now = xenus_event_now_ms();
    char buf[256];
    int i;

    sg_card(y, 490);
    sg_section(y, "Security Audit Log");
    sg_btn(cx1 - 62, y + 6, 62, 18, 300, "Clear");
    sg_paint_id(300, 0, 1);
    sg_btn(cx1 - 152, y + 6, 42, 18, 301, "Older");
    sg_btn(cx1 - 106, y + 6, 40, 18, 302, "Newer");
    sg_paint_id(301, 0, n > SG_AUDIT_ROWS);
    sg_paint_id(302, 0, sg_log_off > 0);

    if (end > n)
        end = n;
    if (end < 0)
        end = 0;
    start = end - SG_AUDIT_ROWS;
    if (start < 0)
        start = 0;
    if (sg_log_off > n)
        sg_log_off = n;
    if (n == 0)
        draw_text(sg_win, cx0, y + 64, cfg.col_title_fg_inactive,
                  "Audit log is empty.");
    for (i = start, row = 0; i < end; i++, row++) {
        xenus_audit_entry_t e;
        unsigned long age;
        unsigned long color;
        int ry = y + 44 + row * SG_AUDIT_ROW;

        if (xenus_audit_get(i, &e) != XENUS_OK)
            continue;
        age = (unsigned long)((now - e.time_ms) / 1000u);
        color = e.risk >= 50 ? SG_BAD : cfg.col_menu_fg;
        snprintf(buf, sizeof(buf), "%3lus  %-20s  r%-3d  %s  %.44s",
                 age, xenus_audit_event_name(e.event), e.risk,
                 e.subject, e.detail);
        fit_text(buf, sizeof(buf), buf, cx1 - cx0);
        draw_text_small(sg_win, cx0, ry + 10, color, buf);
    }
    snprintf(buf, sizeof(buf),
             "%d entries  |  showing %d-%d  |  wheel or Older/Newer scrolls",
             n, n ? start + 1 : 0, end);
    fit_text(buf, sizeof(buf), buf, cx1 - cx0);
    draw_text_small(sg_win, cx0, y + 474, cfg.col_title_fg_inactive, buf);
}

static void sg_draw(void)
{
    xenus_security_status_t st;
    xenus_security_features_t feat;
    char buf[256];
    int cx0 = SG_PAD + 10;
    int cx1 = SG_W - SG_PAD - 10;
    int i;
    static const char *const tabs[4] = {
        "Overview", "Applications", "Policy", "Audit"
    };

    if (!sg_win || !sg_open)
        return;
    sg_nbtns = 0;
    memset(&st, 0, sizeof(st));
    memset(&feat, 0, sizeof(feat));
    (void)xenus_security_status(&st);
    (void)xenus_security_features(&feat);

    ui_round_fill(sg_win, 0, 0, SG_W, SG_H, 14, cfg.col_panel_bg);
    ui_round_fill_gradient(sg_win, 0, 0, SG_W, SG_TITLE, 14,
                           ui_mix(cfg.col_title_bg, 0xffffffUL, 8),
                           ui_mix(cfg.col_title_bg, 0x000000UL, 6));
    XSetForeground(sc.dpy, sc.gc, ui_mix(cfg.col_title_bg, 0x000000UL, 34));
    XDrawLine(sc.dpy, sg_win, sc.gc, 0, SG_TITLE - 1, SG_W, SG_TITLE - 1);
    ui_draw_traffic(sg_win, 14, SG_TITLE / 2, 1, sg_hover_light, 0,
                    cfg.col_title_bg);
    {
        int tw = text_width_bold("XENUS Security Center");

        draw_text_bold(sg_win, (SG_W - tw) / 2,
                       (SG_TITLE + sc.font_ascent - sc.font_descent) / 2,
                       cfg.col_title_fg, "XENUS Security Center");
    }

    /* status header */
    sg_card(34, 108);
    {
        unsigned long sc_col = st.score >= 60 ? SG_OK
                            : st.score >= 40 ? SG_WARN : SG_BAD;
        char score[32];

        sg_section(38, "Protection Status");
        draw_text_bold(sg_win, cx0, 82, cfg.col_panel_fg, st.headline);
        snprintf(score, sizeof(score), "%d / 100", st.score);
        draw_text_bold(sg_win, cx1 - text_width_bold(score), 82, sc_col,
                       score);
        snprintf(buf, sizeof(buf),
                 "Access control: %s  |  Apps tracked %d  |  Trusted %d  |  Blocked %d  |  Audit %d",
                 st.policy_active ? "ACTIVE" : "off", st.tracked_apps,
                 st.trusted_apps, st.blocked_apps, st.audit_events);
        fit_text(buf, sizeof(buf), buf, cx1 - cx0);
        draw_text(sg_win, cx0, 102, cfg.col_menu_fg, buf);
        snprintf(buf, sizeof(buf),
                 "Sandbox %s  |  Seccomp %s  |  AppArmor %s  |  %s%s",
                 xenus_feature_state_name(feat.sandbox),
                 xenus_feature_state_name(feat.seccomp),
                 feat.apparmor_enforced ? "confined"
                 : feat.apparmor == XENUS_FEATURE_AVAILABLE
                       ? "supported (no profile)" : "unavailable",
                 feat.proot ? "PRoot" : "Linux",
                 feat.android ? " / Android" : "");
        fit_text(buf, sizeof(buf), buf, cx1 - cx0);
        draw_text(sg_win, cx0, 120, cfg.col_title_fg_inactive, buf);
    }

    /* tabs */
    for (i = 0; i < 4; i++) {
        int tw = (SG_W - 2 * SG_PAD - 9) / 4;

        sg_btn(SG_PAD + i * (tw + 3), 152, tw, 28, 10 + i, tabs[i]);
        sg_paint_id(10 + i, sg_tab == i, 1);
    }

    if (sg_tab == 0)
        sg_draw_overview(&feat);
    else if (sg_tab == 1)
        sg_draw_apps();
    else if (sg_tab == 2)
        sg_draw_policy();
    else
        sg_draw_audit();

    ui_round_outline(sg_win, 0, 0, SG_W, SG_H, 14,
                     ui_mix(cfg.col_panel_bg, 0xffffffUL, 20));
    XFlush(sc.dpy);
}

/* ------------------------------------------------- shell motion glue -- */

static void sg_open_done(void *ctx)
{
    (void)ctx;
    if (sg_open)
        sg_draw();
}

static void sg_hide_done(void *ctx)
{
    (void)ctx;
    XUnmapWindow(sc.dpy, sg_win);
    XFlush(sc.dpy);
}

static void sg_close_done(void *ctx)
{
    (void)ctx;
    sg_close_pending = 0;
    sg_fx.has_pose = 0;
    XUnmapWindow(sc.dpy, sg_win);
    taskbar_unregister(sg_win);
    panel_update();
    XFlush(sc.dpy);
}

/* --------------------------------------------------------------- public -- */

void security_gui_show(void)
{
    int was_open = sg_open;

    if (!sg_win) {
        XSetWindowAttributes wa;

        wa.override_redirect = True;
        wa.background_pixel = cfg.col_panel_bg;
        wa.event_mask = ExposureMask | ButtonPressMask | PointerMotionMask |
                        KeyPressMask;
        sg_x = (sc.sw - SG_W) / 2;
        if (sg_x < 0)
            sg_x = 0;
        sg_y = (sc.sh - SG_H) / 2 - 40;
        if (sg_y < reserve_top())
            sg_y = reserve_top();
        if (sg_y + SG_H > sc.sh - reserve_bottom())
            sg_y = sc.sh - reserve_bottom() - SG_H;
        if (sg_y < reserve_top())
            sg_y = reserve_top();
        sg_win = XCreateWindow(sc.dpy, sc.root, sg_x, sg_y,
                               SG_W, SG_H, 0, CopyFromParent, InputOutput,
                               CopyFromParent,
                               CWOverrideRedirect | CWBackPixel | CWEventMask,
                               &wa);
        XStoreName(sc.dpy, sg_win, "XENUS Security");
        ui_shape_round(sg_win, SG_W, SG_H, 14);
    }
    sg_open = 1;
    sg_hover = -1;
    sg_hover_light = -1;
    taskbar_register(sg_win, TASK_APP_SECURITY, "XENUS Security");
    taskbar_set_hidden(sg_win, 0);
    if (!was_open) {
        winfx_cancel(&sg_fx, 0);
        sg_close_pending = 0;
        winfx_open(&sg_fx, sg_win, "xenus:security", sg_x, sg_y,
                   SG_W, SG_H, 1, 14, sg_open_done, NULL);
    }
    XMapRaised(sc.dpy, sg_win);
    if (sc.dock != None)
        XRaiseWindow(sc.dpy, sc.dock);
    focus_track(sg_win);
    panel_update();
    XFlush(sc.dpy);
    sg_draw();
}

void security_gui_toggle(void)
{
    if (sg_open)
        security_gui_close();
    else
        security_gui_show();
}

void security_gui_hide(void)
{
    if (!sg_open)
        return;
    sg_open = 0;
    sg_close_pending = 0;
    focus_drop(sg_win);
    if (sc.focused && !sc.focused->minimized)
        focus_track(sc.focused->win);
    taskbar_register(sg_win, TASK_APP_SECURITY, "XENUS Security");
    taskbar_set_hidden(sg_win, 1);
    panel_update();
    winfx_cancel(&sg_fx, 0);
    winfx_close(&sg_fx, sg_win, sg_hide_done, NULL);
}

void security_gui_close(void)
{
    if (sg_win == None)
        return;
    if (sg_fx.closing) {
        if (sg_close_pending)
            return;
        winfx_cancel(&sg_fx, 0);
        sg_close_done(NULL);
        return;
    }
    if (sg_open) {
        sg_open = 0;
        focus_drop(sg_win);
        winfx_cancel(&sg_fx, 0);
        sg_close_pending = 1;
        winfx_close(&sg_fx, sg_win, sg_close_done, NULL);
        return;
    }
    sg_close_done(NULL);
}

int security_gui_open(void)
{
    return sg_open;
}

Window security_gui_window(void)
{
    return sg_win;
}

void security_gui_redraw(void)
{
    if (sg_open)
        sg_draw();
}

void security_gui_cleanup(void)
{
    if (sg_win != None) {
        taskbar_unregister(sg_win);
        XDestroyWindow(sc.dpy, sg_win);
        sg_win = None;
    }
    sg_open = 0;
}

/* --------------------------------------------------------------- events -- */

int security_gui_expose(XExposeEvent *ev)
{
    if (!sg_win || ev->window != sg_win)
        return 0;
    if (ev->count == 0)
        sg_draw();
    return 1;
}

int security_gui_motion(XMotionEvent *ev)
{
    int i, found = -1;
    int hc = -1;

    if (!sg_open || ev->window != sg_win)
        return 0;
    if (ev->y < SG_TITLE) {
        int cell = 21;
        int left = 8;

        if (ev->x >= left && ev->x < left + 3 * cell)
            hc = (ev->x - left) / cell;
    }
    for (i = 0; i < sg_nbtns; i++) {
        if (ev->x >= sg_btns[i].x && ev->x < sg_btns[i].x + sg_btns[i].w &&
            ev->y >= sg_btns[i].y && ev->y < sg_btns[i].y + sg_btns[i].h) {
            found = i;
            break;
        }
    }
    if (found != sg_hover || hc != sg_hover_light) {
        sg_hover = found;
        sg_hover_light = hc;
        sg_draw();
    }
    return 1;
}

static void sg_run_button(int id)
{
    if (id >= 10 && id <= 13) {
        sg_tab = id - 10;
        sg_hover = -1;
        sg_log_off = 0;
    } else if (id >= 100 && id < 110) {
        static const uint32_t caps[10] = {
            XENUS_CAP_FS_READ, XENUS_CAP_FS_WRITE, XENUS_CAP_FS_EXEC,
            XENUS_CAP_FS_WATCH, XENUS_CAP_NET, XENUS_CAP_DEVICE,
            XENUS_CAP_SPAWN, XENUS_CAP_CONFIG, XENUS_CAP_AUDIT,
            XENUS_CAP_PLUGIN_LOAD
        };
        xenus_security_app_t app;

        if (xenus_security_app_get(sg_app_idx, &app) == XENUS_OK) {
            uint32_t next = app.caps ^ caps[id - 100];

            (void)xenus_security_set_capabilities(app.subject, next);
        }
    } else if (id >= 200 && id < 200 + XENUS_POL_COUNT) {
        int key = id - 200;

        (void)xenus_policy_set(key, !xenus_policy_get(key));
    } else if (id == 210) {
        (void)xenus_policy_reset();
    } else if (id == 31 || id == 32 || id == 33) {
        xenus_security_app_t app;
        int trust = id == 31 ? XENUS_TRUST_TRUSTED
                  : id == 32 ? XENUS_TRUST_UNTRUSTED : XENUS_TRUST_BLOCKED;

        if (xenus_security_app_get(sg_app_idx, &app) == XENUS_OK)
            (void)xenus_security_app_set_trust(app.path, trust);
    } else if (id == 34) {
        xenus_security_app_t app;

        if (xenus_security_app_get(sg_app_idx, &app) == XENUS_OK)
            (void)xenus_trust_forget(app.path);
    } else if (id == 35 || id == 36) {
        int n = xenus_security_app_count();

        if (id == 35 && sg_app_idx > 0)
            sg_app_idx--;
        else if (id == 36 && sg_app_idx + 1 < n)
            sg_app_idx++;
    } else if (id == 20) {
        sg_auth_submit();
        return;
    } else if (id == 21) {
        sg_auth_remove();
        return;
    } else if (id == 22) {
        sg_lock_now();
        return;
    } else if (id == 300) {
        xenus_audit_clear();
        sg_log_off = 0;
    } else if (id == 301) {
        int n = xenus_audit_count();

        if (sg_log_off + SG_AUDIT_ROWS < n)
            sg_log_off++;
    } else if (id == 302) {
        if (sg_log_off > 0)
            sg_log_off--;
    }
    if (sg_app_idx < 0)
        sg_app_idx = 0;
    if (sg_app_idx >= xenus_security_app_count())
        sg_app_idx = xenus_security_app_count() > 0
                         ? xenus_security_app_count() - 1 : 0;
    sg_draw();
}

int security_gui_button(XButtonEvent *ev)
{
    int i;

    if (!sg_open || ev->window != sg_win)
        return 0;
    if (ev->button == Button4 || ev->button == Button5) {
        int n = xenus_audit_count();

        if (sg_tab == 3) {
            if (ev->button == Button4 && sg_log_off + SG_AUDIT_ROWS < n)
                sg_log_off++;
            else if (ev->button == Button5 && sg_log_off > 0)
                sg_log_off--;
            sg_draw();
        }
        return 1;
    }
    if (ev->button != Button1)
        return 1;
    focus_track(sg_win);
    if (sg_tab == 0 && ev->x >= sg_auth_x1 &&
        ev->x < sg_auth_x1 + sg_auth_w1 &&
        ev->y >= sg_auth_y && ev->y < sg_auth_y + 26) {
        sg_auth_focus = 1;
        sg_draw();
        return 1;
    }
    if (sg_tab == 0 && sg_auth_x2 && ev->x >= sg_auth_x2 &&
        ev->x < sg_auth_x2 + sg_auth_w2 &&
        ev->y >= sg_auth_y && ev->y < sg_auth_y + 26) {
        sg_auth_focus = 2;
        sg_draw();
        return 1;
    }
    if (ev->y < SG_TITLE) {
        int cell = 21;
        int left = 8;

        if (ev->x >= left && ev->x < left + 3 * cell) {
            int light = (ev->x - left) / cell;

            if (light == UI_LIGHT_CLOSE)
                security_gui_close();
            else if (light == UI_LIGHT_MIN)
                security_gui_hide();
        } else {
            selfdrag_window(sg_win, ev, &sg_x, &sg_y, SG_W, SG_H);
        }
        return 1;
    }
    sg_auth_focus = 0;
    for (i = 0; i < sg_nbtns; i++) {
        SecBtn *b = &sg_btns[i];

        if (ev->x < b->x || ev->x >= b->x + b->w ||
            ev->y < b->y || ev->y >= b->y + b->h)
            continue;
        sg_run_button(b->id);
        return 1;
    }
    sg_draw();
    return 1;
}

void security_gui_key(XKeyEvent *ev)
{
    char tmp[8];
    KeySym sym = NoSymbol;
    int n;

    if (!sg_open)
        return;
    n = XLookupString(ev, tmp, sizeof(tmp) - 1, &sym, NULL);

    if (sg_auth_focus) {
        char *target = sg_auth_focus == 1 ? sg_auth_password : sg_auth_confirm;
        size_t len = strlen(target);

        if (sym == XK_Escape) {
            sg_wipe(sg_auth_password, sizeof(sg_auth_password));
            sg_wipe(sg_auth_confirm, sizeof(sg_auth_confirm));
            sg_auth_focus = 0;
            sg_draw();
            return;
        }
        if (sym == XK_Tab) {
            if (sg_auth_x2)
                sg_auth_focus = sg_auth_focus == 1 ? 2 : 1;
            sg_draw();
            return;
        }
        if (sym == XK_Return || sym == XK_KP_Enter) {
            if (xenus_auth_enabled()) {
                snprintf(sg_auth_status, sizeof(sg_auth_status),
                         "Press Remove to disable the password");
            } else if (sg_auth_focus == 1) {
                sg_auth_focus = 2;
            } else {
                sg_auth_submit();
                return;
            }
            sg_draw();
            return;
        }
        if (sym == XK_BackSpace) {
            if (len)
                target[len - 1] = '\0';
            sg_draw();
            return;
        }
        if (n > 0) {
            int i;

            for (i = 0; i < n && len < sizeof(sg_auth_password) - 1; i++) {
                unsigned char c = (unsigned char)tmp[i];

                if (c >= 32 && c <= 126)
                    target[len++] = (char)c;
            }
            target[len] = '\0';
            sg_draw();
        }
        return;
    }

    if (sym == XK_Escape || sym == XK_q)
        security_gui_close();
}
