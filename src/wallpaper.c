/*
 * XENUS wallpaper manager.
 *
 * Rendering: the shell paints its gradient root pixmap, then the selected
 * image is placed by feh in the requested mode.  feh operates directly on
 * the root window and exits, so there is no compositor and no resident
 * process.  If feh is not installed image wallpapers are reported as
 * unavailable instead of silently succeeding.
 */
#include "xenus.h"

#include <xenus/config_channels.h>
#include <xenus/common.h>
#include <xenus/wallpaper.h>

#include <stdio.h>
#include <string.h>
#include <unistd.h>

/* Exported by rust/ucore/src/wallpaper.rs. */
extern int xenus_wallpaper_probe(const char *path, int *w, int *h);
extern int xenus_wallpaper_mode(const char *name);
extern int xenus_wallpaper_geometry(int mode, int iw, int ih, int sw, int sh,
                                    int *x, int *y, int *w, int *h);

#define WP_PATH_LEN 512

static char wp_path[WP_PATH_LEN];
static char wp_error[192];
static int wp_mode = XENUS_WALL_FILL;
static int wp_applied_ws = -1;
static int wp_applied_mode = -1;
static char wp_applied[WP_PATH_LEN];

static const char *const wp_mode_names[] = {
    "fill", "fit", "center", "stretch"
};
static const char *const wp_feh_flags[] = {
    "--bg-fill", "--bg-max", "--bg-center", "--bg-scale"
};

const char *wallpaper_last_error(void)
{
    return wp_error;
}

const char *wallpaper_validate_error(int rc)
{
    switch (rc) {
    case 0:
        return "image is valid";
    case -1:
        return "file is not readable";
    case -2:
        return "unsupported or corrupt image header";
    default:
        return "wallpaper validation failed";
    }
}

int wallpaper_validate(const char *path, int *width, int *height)
{
    int w = 0, h = 0;
    int rc;

    if (!path || !*path)
        return -1;
    rc = xenus_wallpaper_probe(path, &w, &h);
    if (rc == 0) {
        if (width)
            *width = w;
        if (height)
            *height = h;
        return 0;
    }
    return rc;
}

static int wp_per_workspace(void)
{
    int v = 0;

    if (xenus_channels_ready())
        (void)xenus_channels_get_bool(XENUS_CH_WALLPAPER, "per_workspace",
                                      &v);
    return v ? 1 : 0;
}

static int wp_configured_mode(void)
{
    char name[32] = "";
    int m;

    if (xenus_channels_ready()) {
        if (xenus_channels_get_string(XENUS_CH_WALLPAPER, "mode", name,
                                      sizeof(name)) == XENUS_OK && name[0]) {
            m = xenus_wallpaper_mode(name);
            if (m >= 0)
                return m;
        }
        if (xenus_channels_get_string(XENUS_CH_DISPLAY, "wallpaper_mode",
                                      name, sizeof(name)) == XENUS_OK &&
            name[0]) {
            m = xenus_wallpaper_mode(name);
            if (m >= 0)
                return m;
        }
    }
    return XENUS_WALL_FILL;
}

static void wp_key(int workspace, char *out, size_t out_size)
{
    if (wp_per_workspace() && workspace >= 0 &&
        workspace < XENUS_WORKSPACES)
        snprintf(out, out_size, "workspace%d", workspace);
    else
        snprintf(out, out_size, "image");
}

static int wp_load_path(int workspace, char *out, size_t out_size)
{
    char key[32];
    char value[WP_PATH_LEN] = "";

    out[0] = '\0';
    if (xenus_channels_ready()) {
        wp_key(workspace, key, sizeof(key));
        (void)xenus_channels_get_string(XENUS_CH_WALLPAPER, key, value,
                                        sizeof(value));
        if (value[0]) {
            snprintf(out, out_size, "%s", value);
            return 1;
        }
        /* Fall back to the shared image even when per-workspace is on. */
        (void)xenus_channels_get_string(XENUS_CH_WALLPAPER, "image", value,
                                        sizeof(value));
        if (value[0]) {
            snprintf(out, out_size, "%s", value);
            return 1;
        }
    }
    /* Backward compatibility with the legacy config key. */
    if (cfg.wallpaper[0]) {
        snprintf(out, out_size, "%s", cfg.wallpaper);
        return 1;
    }
    return 0;
}

int wallpaper_apply_workspace(int workspace)
{
    char path[WP_PATH_LEN];
    char q[700];
    char cmd[800];
    int have;

    if (workspace < 0 || workspace >= XENUS_WORKSPACES)
        workspace = workspace_current();
    have = wp_load_path(workspace, path, sizeof(path));
    snprintf(wp_path, sizeof(wp_path), "%s", have ? path : "");
    wp_mode = wp_configured_mode();

    if (!have) {
        snprintf(wp_error, sizeof(wp_error), "no wallpaper configured");
        return 1;               /* gradient remains, not an error */
    }
    if (access(path, R_OK) != 0) {
        snprintf(wp_error, sizeof(wp_error), "wallpaper is not readable: %s",
                 path);
        return -1;
    }
    if (wallpaper_validate(path, NULL, NULL) != 0) {
        snprintf(wp_error, sizeof(wp_error), "wallpaper is invalid: %s", path);
        return -1;
    }
    if (!apps_have("feh")) {
        snprintf(wp_error, sizeof(wp_error),
                 "image wallpaper needs feh; gradient shown instead");
        return -2;
    }
    if (wp_applied_ws == workspace && wp_applied_mode == wp_mode &&
        strcmp(wp_applied, path) == 0)
        return 0;

    shell_quote(q, sizeof(q), path);
    snprintf(cmd, sizeof(cmd), "feh --no-fehbg %s %s",
             wp_feh_flags[wp_mode], q);
    spawn(cmd);
    snprintf(wp_applied, sizeof(wp_applied), "%s", path);
    wp_applied_ws = workspace;
    wp_applied_mode = wp_mode;
    snprintf(wp_error, sizeof(wp_error), "applied %s (%s)", path,
             wp_mode_names[wp_mode]);
    return 0;
}

int wallpaper_apply_current(void)
{
    return wallpaper_apply_workspace(workspace_current());
}

void wallpaper_workspace_changed(int workspace)
{
    (void)wallpaper_apply_workspace(workspace);
}

int wallpaper_set_mode(int mode)
{
    if (mode < 0 || mode > 3)
        return XENUS_ERR_ARG;
    if (xenus_channels_ready()) {
        if (xenus_channels_set_string(XENUS_CH_WALLPAPER, "mode",
                                      wp_mode_names[mode]) != XENUS_OK ||
            xenus_channels_save() != XENUS_OK) {
            snprintf(wp_error, sizeof(wp_error),
                     "could not persist wallpaper mode");
            return XENUS_ERR_IO;
        }
    }
    wp_mode = mode;
    wp_applied_ws = -1;
    return wallpaper_apply_current();
}

int wallpaper_set_mode_name(const char *mode)
{
    int m;

    if (!mode)
        return XENUS_ERR_ARG;
    m = xenus_wallpaper_mode(mode);
    if (m < 0)
        return XENUS_ERR_ARG;
    return wallpaper_set_mode(m);
}

int wallpaper_set(const char *path){
    char key[32];
    char current[32];

    if (!path || !*path) {
        snprintf(wp_error, sizeof(wp_error), "no wallpaper path");
        return XENUS_ERR_ARG;
    }
    if (wallpaper_validate(path, NULL, NULL) != 0) {
        snprintf(wp_error, sizeof(wp_error),
                 "refusing invalid wallpaper: %s", path);
        return XENUS_ERR_ARG;
    }
    if (!xenus_channels_ready()) {
        snprintf(wp_error, sizeof(wp_error),
                 "configuration channels unavailable");
        return XENUS_ERR_STATE;
    }
    wp_key(workspace_current(), key, sizeof(key));
    if (xenus_channels_set_string(XENUS_CH_WALLPAPER, key, path) !=
            XENUS_OK ||
        xenus_channels_save() != XENUS_OK) {
        snprintf(wp_error, sizeof(wp_error),
                 "could not persist wallpaper path");
        return XENUS_ERR_IO;
    }
    /* Keep the shared/display copy in sync for other consumers. */
    (void)xenus_channels_get_string(XENUS_CH_DISPLAY, "wallpaper_mode",
                                    current, sizeof(current));
    if (!current[0])
        (void)xenus_channels_set_string(XENUS_CH_DISPLAY, "wallpaper_mode",
                                        wp_mode_names[wp_mode]);
    wp_applied_ws = -1;
    return wallpaper_apply_current();
}

int wallpaper_clear(void)
{
    char key[32];

    if (!xenus_channels_ready())
        return XENUS_ERR_STATE;
    wp_key(workspace_current(), key, sizeof(key));
    (void)xenus_channels_set_string(XENUS_CH_WALLPAPER, key, "");
    (void)xenus_channels_set_string(XENUS_CH_WALLPAPER, "image", "");
    if (xenus_channels_save() != XENUS_OK) {
        snprintf(wp_error, sizeof(wp_error),
                 "could not persist wallpaper removal");
        return XENUS_ERR_IO;
    }
    wp_path[0] = '\0';
    wp_applied[0] = '\0';
    wp_applied_ws = -1;
    snprintf(wp_error, sizeof(wp_error), "gradient wallpaper active");
    return 0;
}

const char *wallpaper_current_path(void)
{
    return wp_path;
}

int wallpaper_current_mode(void)
{
    return wp_mode;
}

int wallpaper_manager_init(void)
{
    int ws;

    wp_error[0] = '\0';
    wp_mode = wp_configured_mode();
    ws = workspace_current();
    if (ws < 0 || ws >= XENUS_WORKSPACES)
        ws = 0;
    return wallpaper_apply_workspace(ws);
}

void wallpaper_manager_shutdown(void)
{
    wp_path[0] = '\0';
    wp_applied[0] = '\0';
    wp_applied_ws = -1;
    wp_applied_mode = -1;
}
