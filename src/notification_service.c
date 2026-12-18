/*
 * XENUS notification service: org.freedesktop.Notifications.
 *
 * A library inside the existing XENUS process.  No daemon, no thread:
 * the event loop polls notification_service_fd() and calls
 * notification_service_tick().
 */
#include "xenus.h"

#include <xenus/config_channels.h>
#include <xenus/notification.h>
#include <xenus/notification_service.h>
#include <xenus/ucore.h>

#include <stdio.h>
#include <string.h>
#include <time.h>

#ifdef XENUS_HAVE_DBUS
#include <dbus/dbus.h>

#define NS_MAX_PENDING 64

typedef struct {
    uint32_t id;
    int active;
    int64_t expires_ms;         /* 0 = never */
} PendingNote;

static DBusConnection *ns_conn;
static int ns_ready;
static char ns_status[192] = "not started";
static uint32_t ns_next_id = 1;
static PendingNote ns_pending[NS_MAX_PENDING];

static int64_t ns_now_ms(void)
{
    struct timespec ts;

    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (int64_t)ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
}

static void ns_signal_closed(uint32_t id, uint32_t reason)
{
    DBusMessage *sig;
    dbus_uint32_t did = id, dreason = reason;
    dbus_uint32_t serial = 0;

    if (!ns_conn || !ns_ready)
        return;
    sig = dbus_message_new_signal(XENUS_NOTIFY_PATH,
                                  XENUS_NOTIFY_NAME,
                                  "NotificationClosed");
    if (!sig)
        return;
    if (dbus_message_append_args(sig, DBUS_TYPE_UINT32, &did,
                                 DBUS_TYPE_UINT32, &dreason,
                                 DBUS_TYPE_INVALID))
        dbus_connection_send(ns_conn, sig, &serial);
    dbus_message_unref(sig);
}

static PendingNote *ns_find(uint32_t id)
{
    int i;

    for (i = 0; i < NS_MAX_PENDING; i++)
        if (ns_pending[i].active && ns_pending[i].id == id)
            return &ns_pending[i];
    return NULL;
}

static void ns_track(uint32_t id, int timeout_ms)
{
    int i, slot = -1;

    for (i = 0; i < NS_MAX_PENDING; i++) {
        if (!ns_pending[i].active) {
            slot = i;
            break;
        }
    }
    if (slot < 0) {
        slot = 0;
        for (i = 1; i < NS_MAX_PENDING; i++)
            if (ns_pending[i].expires_ms &&
                (ns_pending[slot].expires_ms == 0 ||
                 ns_pending[i].expires_ms < ns_pending[slot].expires_ms))
                slot = i;
    }
    ns_pending[slot].id = id;
    ns_pending[slot].active = 1;
    ns_pending[slot].expires_ms =
        timeout_ms > 0 ? ns_now_ms() + timeout_ms : 0;
}

static int ns_default_timeout_ms(void)
{
    int secs = 6;

    if (xenus_channels_ready())
        (void)xenus_channels_get_int(XENUS_CH_NOTIFICATIONS, "timeout",
                                     &secs);
    if (secs < 1)
        secs = 1;
    if (secs > 60)
        secs = 60;
    return secs * 1000;
}

static void ns_read_string(DBusMessageIter *it, char *out, size_t out_size)
{
    const char *s = "";

    out[0] = '\0';
    if (dbus_message_iter_get_arg_type(it) == DBUS_TYPE_STRING) {
        dbus_message_iter_get_basic(it, &s);
        if (s)
            snprintf(out, out_size, "%s", s);
    }
    dbus_message_iter_next(it);
}

static DBusHandlerResult ns_handle_notify(DBusMessage *msg)
{
    DBusMessageIter it, sub;
    char app[64], icon[256], summary[256], body[1024];
    char actions[512] = "";
    dbus_uint32_t replaces = 0;
    dbus_int32_t timeout = -1;
    dbus_uint32_t id;
    DBusMessage *reply;
    PendingNote *old;
    int tmo_ms;

    if (!dbus_message_iter_init(msg, &it))
        return DBUS_HANDLER_RESULT_NOT_YET_HANDLED;

    ns_read_string(&it, app, sizeof(app));
    if (dbus_message_iter_get_arg_type(&it) == DBUS_TYPE_UINT32) {
        dbus_message_iter_get_basic(&it, &replaces);
        dbus_message_iter_next(&it);
    }
    ns_read_string(&it, icon, sizeof(icon));
    ns_read_string(&it, summary, sizeof(summary));
    ns_read_string(&it, body, sizeof(body));

    /* actions: as */
    if (dbus_message_iter_get_arg_type(&it) == DBUS_TYPE_ARRAY) {
        dbus_message_iter_recurse(&it, &sub);
        while (dbus_message_iter_get_arg_type(&sub) == DBUS_TYPE_STRING) {
            const char *a = "";
            size_t used = strlen(actions);

            dbus_message_iter_get_basic(&sub, &a);
            if (a && *a && used + strlen(a) + 2 < sizeof(actions)) {
                if (used)
                    actions[used++] = ',';
                snprintf(actions + used, sizeof(actions) - used, "%s", a);
            }
            dbus_message_iter_next(&sub);
        }
        dbus_message_iter_next(&it);
    }
    /* hints: a{sv} - consume without interpreting vendor data. */
    if (dbus_message_iter_get_arg_type(&it) == DBUS_TYPE_ARRAY) {
        dbus_message_iter_recurse(&it, &sub);
        while (dbus_message_iter_get_arg_type(&sub) == DBUS_TYPE_DICT_ENTRY) {
            DBusMessageIter entry;

            dbus_message_iter_recurse(&sub, &entry);
            dbus_message_iter_next(&sub);
        }
        dbus_message_iter_next(&it);
    }
    if (dbus_message_iter_get_arg_type(&it) == DBUS_TYPE_INT32) {
        dbus_message_iter_get_basic(&it, &timeout);
        dbus_message_iter_next(&it);
    }

    if (replaces != 0) {
        old = ns_find(replaces);
        if (old) {
            old->active = 0;
            ns_signal_closed(replaces, 1);
        }
    }

    id = ns_next_id++;
    if (id == 0)
        id = ns_next_id++;
    tmo_ms = timeout == -1 ? ns_default_timeout_ms()
        : timeout == 0 ? 0 : (int)timeout;
    ns_track(id, tmo_ms);

    reply = dbus_message_new_method_return(msg);
    if (reply) {
        dbus_message_append_args(reply, DBUS_TYPE_UINT32, &id,
                                 DBUS_TYPE_INVALID);
        dbus_connection_send(ns_conn, reply, NULL);
        dbus_message_unref(reply);
    }

    if (summary[0] || body[0])
        xenus_notify(summary[0] ? summary : (app[0] ? app : "Notification"),
                     body);
    (void)icon;
    (void)actions;
    return DBUS_HANDLER_RESULT_HANDLED;
}

static DBusHandlerResult ns_handle_capabilities(DBusMessage *msg)
{
    static const char *caps[] = { "body", "body-markup", "persistence" };
    DBusMessage *reply = dbus_message_new_method_return(msg);
    DBusMessageIter it, arr;
    int i;

    if (!reply)
        return DBUS_HANDLER_RESULT_HANDLED;
    dbus_message_iter_init_append(reply, &it);
    dbus_message_iter_open_container(&it, DBUS_TYPE_ARRAY, "s", &arr);
    for (i = 0; i < 3; i++)
        dbus_message_iter_append_basic(&arr, DBUS_TYPE_STRING, &caps[i]);
    dbus_message_iter_close_container(&it, &arr);
    dbus_connection_send(ns_conn, reply, NULL);
    dbus_message_unref(reply);
    return DBUS_HANDLER_RESULT_HANDLED;
}

static DBusHandlerResult ns_handle_info(DBusMessage *msg)
{
    const char *name = "XENUS";
    const char *vendor = "XENUS";
    const char *version = "1.0";
    const char *spec = "1.2";
    DBusMessage *reply = dbus_message_new_method_return(msg);

    if (!reply)
        return DBUS_HANDLER_RESULT_HANDLED;
    dbus_message_append_args(reply, DBUS_TYPE_STRING, &name,
                             DBUS_TYPE_STRING, &vendor,
                             DBUS_TYPE_STRING, &version,
                             DBUS_TYPE_STRING, &spec, DBUS_TYPE_INVALID);
    dbus_connection_send(ns_conn, reply, NULL);
    dbus_message_unref(reply);
    return DBUS_HANDLER_RESULT_HANDLED;
}

static DBusHandlerResult ns_handle_close(DBusMessage *msg)
{
    dbus_uint32_t id = 0;
    PendingNote *p;
    DBusMessage *reply;

    dbus_message_get_args(msg, NULL, DBUS_TYPE_UINT32, &id,
                          DBUS_TYPE_INVALID);
    p = ns_find(id);
    if (p) {
        p->active = 0;
        ns_signal_closed(id, 3);
    }
    reply = dbus_message_new_method_return(msg);
    if (reply) {
        dbus_connection_send(ns_conn, reply, NULL);
        dbus_message_unref(reply);
    }
    return DBUS_HANDLER_RESULT_HANDLED;
}

static DBusHandlerResult ns_filter(DBusConnection *conn, DBusMessage *msg,
                                   void *user)
{
    (void)conn;
    (void)user;

    if (dbus_message_is_method_call(msg, XENUS_NOTIFY_NAME, "Notify"))
        return ns_handle_notify(msg);
    if (dbus_message_is_method_call(msg, XENUS_NOTIFY_NAME,
                                    "GetCapabilities"))
        return ns_handle_capabilities(msg);
    if (dbus_message_is_method_call(msg, XENUS_NOTIFY_NAME,
                                    "GetServerInformation"))
        return ns_handle_info(msg);
    if (dbus_message_is_method_call(msg, XENUS_NOTIFY_NAME,
                                    "CloseNotification"))
        return ns_handle_close(msg);
    if (dbus_message_is_signal(msg, "org.freedesktop.DBus", "NameLost")) {
        const char *name = NULL;

        if (dbus_message_get_args(msg, NULL, DBUS_TYPE_STRING, &name,
                                  DBUS_TYPE_INVALID) &&
            name && strcmp(name, XENUS_NOTIFY_NAME) == 0) {
            ns_ready = 0;
            snprintf(ns_status, sizeof(ns_status),
                     "notification name lost to another service");
        }
        return DBUS_HANDLER_RESULT_HANDLED;
    }
    if (dbus_message_get_type(msg) == DBUS_MESSAGE_TYPE_METHOD_CALL) {
        DBusMessage *reply = dbus_message_new_error(
            msg, DBUS_ERROR_UNKNOWN_METHOD, "Unknown XENUS notification method");

        if (reply) {
            dbus_connection_send(ns_conn, reply, NULL);
            dbus_message_unref(reply);
            return DBUS_HANDLER_RESULT_HANDLED;
        }
    }
    return DBUS_HANDLER_RESULT_NOT_YET_HANDLED;
}

static DBusObjectPathVTable ns_vtable = {
    NULL, ns_filter, NULL, NULL, NULL, NULL
};

int notification_service_start(void)
{
    DBusError err;
    int request;

    if (ns_conn)
        return ns_ready ? 0 : -1;
    dbus_error_init(&err);
    ns_conn = dbus_bus_get(DBUS_BUS_SESSION, &err);
    if (!ns_conn) {
        snprintf(ns_status, sizeof(ns_status),
                 "session bus unavailable: %s",
                 dbus_error_is_set(&err) ? err.message : "no bus");
        dbus_error_free(&err);
        return -1;
    }
    dbus_connection_set_exit_on_disconnect(ns_conn, FALSE);
    request = dbus_bus_request_name(ns_conn, XENUS_NOTIFY_NAME,
                                    DBUS_NAME_FLAG_DO_NOT_QUEUE, &err);
    if (dbus_error_is_set(&err)) {
        snprintf(ns_status, sizeof(ns_status), "cannot own name: %s",
                 err.message);
        dbus_error_free(&err);
        dbus_connection_unref(ns_conn);
        ns_conn = NULL;
        return -1;
    }
    if (request != DBUS_REQUEST_NAME_REPLY_PRIMARY_OWNER) {
        snprintf(ns_status, sizeof(ns_status),
                 "another notification service owns %s", XENUS_NOTIFY_NAME);
        dbus_connection_unref(ns_conn);
        ns_conn = NULL;
        return -1;
    }
    if (!dbus_connection_register_object_path(ns_conn, XENUS_NOTIFY_PATH,
                                              &ns_vtable, NULL)) {
        snprintf(ns_status, sizeof(ns_status),
                 "cannot register notification object path");
        dbus_bus_release_name(ns_conn, XENUS_NOTIFY_NAME, NULL);
        dbus_connection_unref(ns_conn);
        ns_conn = NULL;
        return -1;
    }
    dbus_connection_add_filter(ns_conn, ns_filter, NULL, NULL);
    ns_ready = 1;
    snprintf(ns_status, sizeof(ns_status), "owning %s", XENUS_NOTIFY_NAME);
    xenus_core_log(0, "notification service: %s", ns_status);
    return 0;
}

void notification_service_stop(void)
{
    if (!ns_conn)
        return;
    if (ns_ready)
        dbus_bus_release_name(ns_conn, XENUS_NOTIFY_NAME, NULL);
    dbus_connection_unregister_object_path(ns_conn, XENUS_NOTIFY_PATH);
    dbus_connection_remove_filter(ns_conn, ns_filter, NULL);
    dbus_connection_flush(ns_conn);
    dbus_connection_unref(ns_conn);
    ns_conn = NULL;
    ns_ready = 0;
    snprintf(ns_status, sizeof(ns_status), "stopped");
}

int notification_service_ready(void)
{
    return ns_ready;
}

const char *notification_service_status(void)
{
    return ns_status;
}

int notification_service_fd(void)
{
    int fd = -1;

    if (!ns_conn || !ns_ready)
        return -1;
    if (!dbus_connection_get_unix_fd(ns_conn, &fd))
        return -1;
    return fd;
}

void notification_service_tick(void)
{
    int i;
    int64_t now;

    if (!ns_conn)
        return;
    if (!dbus_connection_read_write_dispatch(ns_conn, 0)) {
        snprintf(ns_status, sizeof(ns_status), "session bus disconnected");
        ns_ready = 0;
        return;
    }
    if (!ns_ready)
        return;
    now = ns_now_ms();
    for (i = 0; i < NS_MAX_PENDING; i++) {
        if (ns_pending[i].active && ns_pending[i].expires_ms > 0 &&
            now >= ns_pending[i].expires_ms) {
            uint32_t id = ns_pending[i].id;

            ns_pending[i].active = 0;
            ns_signal_closed(id, 2);
        }
    }
}

#else /* !XENUS_HAVE_DBUS */

static const char *ns_status =
    "libdbus not available at build time; D-Bus notifications disabled";

int notification_service_start(void)
{
    return -1;
}

void notification_service_stop(void)
{
}

int notification_service_ready(void)
{
    return 0;
}

const char *notification_service_status(void)
{
    return ns_status;
}

int notification_service_fd(void)
{
    return -1;
}

void notification_service_tick(void)
{
}

#endif
