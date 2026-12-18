/*
 * XENUS namespaced configuration channels.
 *
 * Extends the existing Config Manager; does not introduce a second store.
 */
#include <xenus/config_channels.h>

#include <stddef.h>
#include <stdio.h>
#include <string.h>

static xenus_config_manager_t channels;
static int ready;

static const char *const wallpaper_modes[] = {
    "fill", "fit", "center", "stretch", NULL
};
static const char *const session_modes[] = {
    "ask", "restore", "fresh", NULL
};

static int define_channels(void)
{
    int rc;

    static const xenus_cfg_spec_t session[] = {
        { "autostart", XENUS_CFG_BOOL, "1", 0, 0, 0, NULL },
        { "restore", XENUS_CFG_BOOL, "0", 0, 0, 0, NULL },
        { "restore_apps", XENUS_CFG_BOOL, "0", 0, 0, 0, NULL },
        { "save_workspaces", XENUS_CFG_BOOL, "1", 0, 0, 0, NULL },
        { "logout_confirm", XENUS_CFG_BOOL, "1", 0, 0, 0, NULL },
        { "startup_timeout", XENUS_CFG_INT, "20", 1, 120, 0, NULL },
        { "startup_mode", XENUS_CFG_STRING, "ask", 0, 0, 16, session_modes }
    };
    static const xenus_cfg_spec_t panel[] = {
        { "height", XENUS_CFG_INT, "28", 16, 64, 0, NULL },
        { "show_clock", XENUS_CFG_BOOL, "1", 0, 0, 0, NULL },
        { "show_tray", XENUS_CFG_BOOL, "1", 0, 0, 0, NULL },
        { "show_launcher", XENUS_CFG_BOOL, "1", 0, 0, 0, NULL },
        { "show_windows", XENUS_CFG_BOOL, "1", 0, 0, 0, NULL },
        { "show_workspaces", XENUS_CFG_BOOL, "1", 0, 0, 0, NULL },
        { "modules", XENUS_CFG_STRING,
          "launcher,window-buttons,workspace-switcher,clock,tray",
          0, 0, 127, NULL },
        { "clock_format", XENUS_CFG_STRING, "%a %d %b  %H:%M",
          0, 0, 63, NULL }
    };
    static const xenus_cfg_spec_t keyboard[] = {
        { "layout", XENUS_CFG_STRING, "us", 0, 0, 31, NULL },
        { "model", XENUS_CFG_STRING, "", 0, 0, 31, NULL },
        { "repeat_delay", XENUS_CFG_INT, "250", 100, 2000, 0, NULL },
        { "repeat_rate", XENUS_CFG_INT, "25", 1, 100, 0, NULL },
        { "focus_follows_mouse", XENUS_CFG_BOOL, "1", 0, 0, 0, NULL }
    };
    static const xenus_cfg_spec_t display[] = {
        { "scale", XENUS_CFG_INT, "100", 50, 300, 0, NULL },
        { "resolution", XENUS_CFG_STRING, "", 0, 0, 31, NULL },
        { "refresh", XENUS_CFG_INT, "0", 0, 360, 0, NULL },
        { "wallpaper_mode", XENUS_CFG_STRING, "fill", 0, 0, 16,
          wallpaper_modes },
        { "primary", XENUS_CFG_STRING, "", 0, 0, 63, NULL }
    };
    static const xenus_cfg_spec_t security[] = {
        { "lock_timeout", XENUS_CFG_INT, "0", 0, 3600, 0, NULL },
        { "scan_mode", XENUS_CFG_STRING, "", 0, 0, 24, NULL },
        { "confirm_delete", XENUS_CFG_BOOL, "1", 0, 0, 0, NULL },
        { "remember_session", XENUS_CFG_BOOL, "0", 0, 0, 0, NULL }
    };
    static const xenus_cfg_spec_t notifications[] = {
        { "enabled", XENUS_CFG_BOOL, "1", 0, 0, 0, NULL },
        { "timeout", XENUS_CFG_INT, "6", 1, 60, 0, NULL },
        { "dnd", XENUS_CFG_BOOL, "0", 0, 0, 0, NULL },
        { "actions", XENUS_CFG_BOOL, "1", 0, 0, 0, NULL },
        { "history", XENUS_CFG_INT, "32", 1, 128, 0, NULL }
    };
    static const xenus_cfg_spec_t wallpaper[] = {
        { "mode", XENUS_CFG_STRING, "fill", 0, 0, 16, wallpaper_modes },
        { "per_workspace", XENUS_CFG_BOOL, "0", 0, 0, 0, NULL },
        { "image", XENUS_CFG_STRING, "", 0, 0, XENUS_CFG_VALUE_LEN - 1, NULL },
        { "workspace0", XENUS_CFG_STRING, "", 0, 0,
          XENUS_CFG_VALUE_LEN - 1, NULL },
        { "workspace1", XENUS_CFG_STRING, "", 0, 0,
          XENUS_CFG_VALUE_LEN - 1, NULL },
        { "workspace2", XENUS_CFG_STRING, "", 0, 0,
          XENUS_CFG_VALUE_LEN - 1, NULL },
        { "workspace3", XENUS_CFG_STRING, "", 0, 0,
          XENUS_CFG_VALUE_LEN - 1, NULL }
    };

    rc = xenus_cfg_define_channel(&channels, XENUS_CH_SESSION, session,
                                  sizeof(session) / sizeof(session[0]));
    if (rc != XENUS_OK)
        return rc;
    rc = xenus_cfg_define_channel(&channels, XENUS_CH_PANEL, panel,
                                  sizeof(panel) / sizeof(panel[0]));
    if (rc != XENUS_OK)
        return rc;
    rc = xenus_cfg_define_channel(&channels, XENUS_CH_KEYBOARD, keyboard,
                                  sizeof(keyboard) / sizeof(keyboard[0]));
    if (rc != XENUS_OK)
        return rc;
    rc = xenus_cfg_define_channel(&channels, XENUS_CH_DISPLAY, display,
                                  sizeof(display) / sizeof(display[0]));
    if (rc != XENUS_OK)
        return rc;
    rc = xenus_cfg_define_channel(&channels, XENUS_CH_SECURITY, security,
                                  sizeof(security) / sizeof(security[0]));
    if (rc != XENUS_OK)
        return rc;
    rc = xenus_cfg_define_channel(&channels, XENUS_CH_NOTIFICATIONS,
                                  notifications,
                                  sizeof(notifications) /
                                      sizeof(notifications[0]));
    if (rc != XENUS_OK)
        return rc;
    return xenus_cfg_define_channel(&channels, XENUS_CH_WALLPAPER, wallpaper,
                                    sizeof(wallpaper) / sizeof(wallpaper[0]));
}

int xenus_channels_init(const char *system_path, const char *user_path)
{
    int rc;

    if (ready)
        return XENUS_OK;
    xenus_cfg_init(&channels);
    xenus_cfg_set_ignore_unknown(&channels, 1);
    xenus_cfg_set_notify(&channels, 1);

    if (system_path || user_path) {
        rc = xenus_cfg_set_paths(&channels, system_path, user_path);
    } else {
        rc = xenus_cfg_default_paths(&channels);
    }
    if (rc != XENUS_OK)
        return rc;

    rc = define_channels();
    if (rc != XENUS_OK)
        return rc;
    ready = 1;
    return XENUS_OK;
}

int xenus_channels_load(void)
{
    int rc;

    if (!ready)
        return XENUS_ERR_STATE;
    rc = xenus_cfg_load(&channels);
    return rc == XENUS_ERR_IO ? XENUS_ERR_IO : XENUS_OK;
}

int xenus_channels_reload(void)
{
    return xenus_channels_load();
}

int xenus_channels_save(void)
{
    if (!ready)
        return XENUS_ERR_STATE;
    return xenus_cfg_save_user_merge(&channels);
}

void xenus_channels_shutdown(void)
{
    xenus_cfg_init(&channels);
    ready = 0;
}

int xenus_channels_ready(void)
{
    return ready;
}

const char *xenus_channels_error(void)
{
    if (!ready)
        return "configuration channels are not initialised";
    return xenus_cfg_last_error(&channels);
}

const xenus_config_manager_t *xenus_channels_manager(void)
{
    return ready ? &channels : NULL;
}

const char *xenus_channels_get(const char *channel, const char *key)
{
    return xenus_cfg_channel_get(&channels, channel, key);
}

int xenus_channels_get_string(const char *channel, const char *key,
                              char *out, size_t out_size)
{
    return xenus_cfg_channel_get_string(&channels, channel, key, out,
                                        out_size);
}

int xenus_channels_get_int(const char *channel, const char *key, int *out)
{
    return xenus_cfg_channel_get_int(&channels, channel, key, out);
}

int xenus_channels_get_bool(const char *channel, const char *key, int *out)
{
    return xenus_cfg_channel_get_bool(&channels, channel, key, out);
}

int xenus_channels_set_string(const char *channel, const char *key,
                              const char *value)
{
    return xenus_cfg_channel_set_string(&channels, channel, key, value);
}

int xenus_channels_set_int(const char *channel, const char *key, int value)
{
    return xenus_cfg_channel_set_int(&channels, channel, key, value);
}

int xenus_channels_set_bool(const char *channel, const char *key, int value)
{
    return xenus_cfg_channel_set_bool(&channels, channel, key, value);
}

int xenus_channels_reset(const char *channel, const char *key)
{
    return xenus_cfg_channel_reset_user(&channels, channel, key);
}

int xenus_channels_reset_channel(const char *channel)
{
    size_t i, plen;

    if (!ready || !channel)
        return XENUS_ERR_ARG;
    plen = strlen(channel);
    for (i = 0; i < channels.count; i++) {
        const char *key = channels.entries[i].key;

        if (strncmp(key, channel, plen) == 0 && key[plen] == '.')
            (void)xenus_cfg_reset_user(&channels, key);
    }
    return XENUS_OK;
}
