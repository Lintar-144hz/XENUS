/*
 * XENUS wallpaper manager: per-workspace images, four scaling modes,
 * validation and persistent configuration.  Uses the existing X11 root
 * pixmap and the optional feh helper, never a compositor.
 */
#ifndef XENUS_WALLPAPER_H
#define XENUS_WALLPAPER_H

#ifdef __cplusplus
extern "C" {
#endif

enum {
    XENUS_WALL_FILL = 0,
    XENUS_WALL_FIT,
    XENUS_WALL_CENTER,
    XENUS_WALL_STRETCH
};

/* Read configuration and apply the current workspace wallpaper. */
int wallpaper_manager_init(void);
void wallpaper_manager_shutdown(void);

/* Validate an image header (PNG/JPEG/BMP/GIF) without decoding pixels. */
int wallpaper_validate(const char *path, int *width, int *height);
const char *wallpaper_validate_error(int rc);

/* Change the current workspace (or the shared image) and persist it.
 * Validation happens before anything is written. */
int wallpaper_set(const char *path);

/* Remove the configured image and return to the gradient. */
int wallpaper_clear(void);

/* Select the scaling mode by name; persists and re-applies. */
int wallpaper_set_mode_name(const char *mode);
int wallpaper_set_mode(int mode);

/* Apply without changing configuration. */
int wallpaper_apply_current(void);
int wallpaper_apply_workspace(int workspace);

/* Called by the window manager when the active workspace changes. */
void wallpaper_workspace_changed(int workspace);

const char *wallpaper_current_path(void);
int wallpaper_current_mode(void);
const char *wallpaper_last_error(void);

#ifdef __cplusplus
}
#endif

#endif /* XENUS_WALLPAPER_H */
