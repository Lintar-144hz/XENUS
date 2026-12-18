/*
 * Notification service integration test.
 *
 * Run under dbus-run-session (or any session bus).  It owns the
 * org.freedesktop.Notifications name, then a child calls Notify through a
 * second libdbus connection and the parent verifies the App API ring.
 */
#include <xenus/notification.h>
#include <xenus/notification_service.h>

#include <stdio.h>
#include <stdlib.h>
#include <signal.h>
#include <string.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#ifdef XENUS_HAVE_DBUS
#include <dbus/dbus.h>

static int client_call(void)
{
    DBusError err;
    DBusConnection *conn;
    DBusMessage *msg, *reply;
    DBusMessageIter it, arr, dict, entry;
    const char *app = "xenus-test";
    const char *icon = "";
    const char *summary = "XENUS DBus Test";
    const char *body = "notification body";
    dbus_uint32_t replaces = 0, id = 0;
    dbus_int32_t timeout = 5000;
    dbus_bool_t ok;

    dbus_error_init(&err);
    conn = dbus_bus_get(DBUS_BUS_SESSION, &err);
    if (!conn)
        return 10;

    msg = dbus_message_new_method_call(XENUS_NOTIFY_NAME, XENUS_NOTIFY_PATH,
                                       XENUS_NOTIFY_NAME, "Notify");
    if (!msg)
        return 11;
    dbus_message_iter_init_append(msg, &it);
    dbus_message_iter_append_basic(&it, DBUS_TYPE_STRING, &app);
    dbus_message_iter_append_basic(&it, DBUS_TYPE_UINT32, &replaces);
    dbus_message_iter_append_basic(&it, DBUS_TYPE_STRING, &icon);
    dbus_message_iter_append_basic(&it, DBUS_TYPE_STRING, &summary);
    dbus_message_iter_append_basic(&it, DBUS_TYPE_STRING, &body);
    dbus_message_iter_open_container(&it, DBUS_TYPE_ARRAY, "s", &arr);
    dbus_message_iter_close_container(&it, &arr);
    dbus_message_iter_open_container(&it, DBUS_TYPE_ARRAY, "{sv}", &dict);
    dbus_message_iter_close_container(&it, &dict);
    dbus_message_iter_append_basic(&it, DBUS_TYPE_INT32, &timeout);

    reply = dbus_connection_send_with_reply_and_block(conn, msg, 2000, &err);
    dbus_message_unref(msg);
    if (!reply) {
        dbus_error_free(&err);
        return 12;
    }
    if (!dbus_message_get_args(reply, &err, DBUS_TYPE_UINT32, &id,
                               DBUS_TYPE_INVALID)) {
        dbus_message_unref(reply);
        dbus_error_free(&err);
        return 13;
    }
    dbus_message_unref(reply);
    if (id < 1)
        return 14;

    msg = dbus_message_new_method_call(XENUS_NOTIFY_NAME, XENUS_NOTIFY_PATH,
                                       XENUS_NOTIFY_NAME, "GetCapabilities");
    if (!msg)
        return 15;
    reply = dbus_connection_send_with_reply_and_block(conn, msg, 2000, &err);
    dbus_message_unref(msg);
    if (!reply) {
        dbus_error_free(&err);
        return 16;
    }
    ok = dbus_message_iter_init(reply, &it) &&
         dbus_message_iter_get_arg_type(&it) == DBUS_TYPE_ARRAY;
    dbus_message_iter_recurse(&it, &arr);
    if (ok)
        ok = dbus_message_iter_get_arg_type(&arr) == DBUS_TYPE_STRING;
    (void)entry;
    dbus_message_unref(reply);
    if (!ok)
        return 17;

    dbus_connection_flush(conn);
    dbus_connection_unref(conn);
    return 0;
}
#endif

int main(int argc, char **argv)
{
#ifdef XENUS_HAVE_DBUS
    pid_t child;
    int status = -1, i, rc;
    xenus_notification_t last;
    struct timespec ts = { 0, 50 * 1000 * 1000 };

    if (argc > 1 && strcmp(argv[1], "client") == 0)
        return client_call();

    printf("== notification service ==\n");
    if (notification_service_start() != 0) {
        printf("SKIP: %s\n", notification_service_status());
        return 0;
    }
    child = fork();
    if (child < 0)
        return 1;
    if (child == 0) {
        execl("/proc/self/exe", "notification_service_test", "client",
              (char *)NULL);
        _exit(127);
    }

    for (i = 0; i < 60; i++) {
        notification_service_tick();
        if (waitpid(child, &status, WNOHANG) == child)
            break;
        nanosleep(&ts, NULL);
    }
    if (status == -1) {
        kill(child, SIGKILL);
        waitpid(child, &status, 0);
    }
    rc = WIFEXITED(status) ? WEXITSTATUS(status) : -1;
    printf("client exit: %d\n", rc);
    if (rc != 0) {
        printf("FAIL: D-Bus Notify/GetCapabilities failed\n");
        notification_service_stop();
        return 1;
    }
    if (xenus_notify_count() == 0 ||
        xenus_notify_last(&last) != XENUS_OK ||
        strcmp(last.title, "XENUS DBus Test") != 0) {
        printf("FAIL: notification did not reach the App API\n");
        notification_service_stop();
        return 1;
    }
    printf("ok: org.freedesktop.Notifications Notify -> App API\n");
    notification_service_stop();
    printf("PASSED\n");
    return 0;
#else
    printf("SKIP: libdbus not available at build time\n");
    return 0;
#endif
}
