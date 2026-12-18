/*
 * XENUS notification service: org.freedesktop.Notifications over D-Bus.
 *
 * Uses the session bus through libdbus when the build environment provides
 * it.  The service is a library inside the XENUS process, not a daemon.
 * When libdbus headers are not available the same API compiles to a
 * capability-reporting stub instead of silently faking notifications.
 */
#ifndef XENUS_NOTIFICATION_SERVICE_H
#define XENUS_NOTIFICATION_SERVICE_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define XENUS_NOTIFY_PATH "/org/freedesktop/Notifications"
#define XENUS_NOTIFY_NAME "org.freedesktop.Notifications"

/* Returns 0 when the name is owned, a negative code otherwise. */
int notification_service_start(void);
void notification_service_stop(void);
int notification_service_ready(void);
const char *notification_service_status(void);

/* File descriptor for the event loop poll set, or -1. */
int notification_service_fd(void);

/* Dispatch queued D-Bus messages and expire timed-out notifications. */
void notification_service_tick(void);

#ifdef __cplusplus
}
#endif

#endif /* XENUS_NOTIFICATION_SERVICE_H */
