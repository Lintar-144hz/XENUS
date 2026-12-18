/*
 * XENUS panel module registry.
 *
 * Each panel element has an independent lifecycle and its own visibility
 * and ordering.  Configuration comes from the xenus.panel channel; no
 * module owns a thread or a timer.
 */
#ifndef XENUS_PANEL_MODULES_H
#define XENUS_PANEL_MODULES_H

#ifdef __cplusplus
extern "C" {
#endif

typedef enum {
    PANEL_MOD_LAUNCHER = 0,
    PANEL_MOD_WINDOW_BUTTONS,
    PANEL_MOD_WORKSPACE_SWITCHER,
    PANEL_MOD_CLOCK,
    PANEL_MOD_TRAY,
    PANEL_MOD_COUNT
} PanelModuleId;

/* Read visibility and ordering from the config channels.  Safe to call
 * before channels are ready (uses defaults). */
void panel_modules_init(void);
void panel_modules_shutdown(void);
void panel_modules_reload(void);

int panel_modules_visible(PanelModuleId id);
/* Position in the configured module order (0 = left-most). */
int panel_modules_order(PanelModuleId id);
const char *panel_modules_name(PanelModuleId id);

/* True when `a` should be drawn before `b`. */
int panel_modules_before(PanelModuleId a, PanelModuleId b);

#ifdef __cplusplus
}
#endif

#endif /* XENUS_PANEL_MODULES_H */
