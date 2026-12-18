/*
 * XENUS namespaced configuration channels.
 *
 * Thin, fixed-size schema layer on top of the existing Config Manager.
 * Channels share the session's user configuration file and post
 * XENUS_EVENT_CONFIG_CHANGED through the existing App API event queue.
 *
 * No daemon, no allocation and no separate file: the manager uses the
 * layered default -> system -> user resolution already provided by
 * <xenus/config_manager.h>.
 */
#ifndef XENUS_CONFIG_CHANNELS_H
#define XENUS_CONFIG_CHANNELS_H

#include <xenus/common.h>
#include <xenus/config_manager.h>

#ifdef __cplusplus
extern "C" {
#endif

#define XENUS_CH_SESSION       "xenus.session"
#define XENUS_CH_PANEL         "xenus.panel"
#define XENUS_CH_KEYBOARD      "xenus.keyboard"
#define XENUS_CH_DISPLAY       "xenus.display"
#define XENUS_CH_SECURITY      "xenus.security"
#define XENUS_CH_NOTIFICATIONS "xenus.notifications"
#define XENUS_CH_WALLPAPER     "xenus.wallpaper"

/* Initialise the shared manager and register every channel schema.
 * Paths follow XENUS_SYSTEM_CONFIG / XENUS_CONFIG and then the usual
 * /etc/xenus/config and ~/.config/xenus/config defaults. */
int xenus_channels_init(const char *system_path, const char *user_path);

/* Load both layers and apply defaults.  Missing files are normal. */
int xenus_channels_load(void);
int xenus_channels_reload(void);

/* Persist user-layer overrides using the merge saver so unrelated lines
 * (comments, menu entries, future keys) are preserved. */
int xenus_channels_save(void);

void xenus_channels_shutdown(void);
int xenus_channels_ready(void);
const char *xenus_channels_error(void);
const xenus_config_manager_t *xenus_channels_manager(void);

/* Typed accessors.  The `key` argument is the short name from the channel
 * schema (for example "restore" for "xenus.session.restore"). */
const char *xenus_channels_get(const char *channel, const char *key);
int xenus_channels_get_string(const char *channel, const char *key,
                              char *out, size_t out_size);
int xenus_channels_get_int(const char *channel, const char *key, int *out);
int xenus_channels_get_bool(const char *channel, const char *key, int *out);

int xenus_channels_set_string(const char *channel, const char *key,
                              const char *value);
int xenus_channels_set_int(const char *channel, const char *key, int value);
int xenus_channels_set_bool(const char *channel, const char *key, int value);
int xenus_channels_reset(const char *channel, const char *key);

/* Reset every user override in one channel (system/defaults still apply). */
int xenus_channels_reset_channel(const char *channel);

#ifdef __cplusplus
}
#endif

#endif /* XENUS_CONFIG_CHANNELS_H */
