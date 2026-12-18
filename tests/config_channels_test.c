/*
 * Config Channels tests: namespaced schema, defaults, validation,
 * persistence and change notifications.
 */
#include <xenus/config_channels.h>
#include <xenus/event.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static int fails;
static int changes;
static char last_change[128];

static void on_event(const xenus_event_t *ev, void *user)
{
    (void)user;
    if (ev->type == XENUS_EVENT_CONFIG_CHANGED) {
        changes++;
        snprintf(last_change, sizeof(last_change), "%s", ev->text);
    }
}

#define CHECK(cond, msg) do { \
    if (!(cond)) { printf("FAIL: %s\n", msg); fails++; } \
    else printf("ok: %s\n", msg); \
} while (0)

int main(void)
{
    char dir[] = "/tmp/xenus-channels-XXXXXX";
    char user[256];
    char buf[256];
    int v;

    if (!mkdtemp(dir)) {
        printf("FAIL: mkdtemp\n");
        return 1;
    }
    snprintf(user, sizeof(user), "%s/config", dir);

    CHECK(xenus_channels_init("/nonexistent/xenus/config", user) == XENUS_OK,
          "init registers channel schema");
    CHECK(xenus_channels_load() == XENUS_OK, "load missing layers uses defaults");
    CHECK(xenus_channels_get_bool(XENUS_CH_SESSION, "restore", &v) == XENUS_OK
              && v == 0, "session.restore default is 0");
    CHECK(xenus_channels_get_int(XENUS_CH_PANEL, "height", &v) == XENUS_OK
              && v == 28, "panel.height default is 28");
    CHECK(xenus_channels_get_string(XENUS_CH_WALLPAPER, "mode", buf,
                                    sizeof(buf)) == XENUS_OK
              && strcmp(buf, "fill") == 0, "wallpaper.mode default is fill");

    CHECK(xenus_event_subscribe(XENUS_EVENT_CONFIG_CHANGED, on_event,
                                NULL) == XENUS_OK, "subscribe to changes");
    CHECK(xenus_channels_set_int(XENUS_CH_PANEL, "height", 32) == XENUS_OK,
          "set panel.height");
    xenus_event_dispatch();
    CHECK(changes == 1, "change event posted");
    CHECK(strstr(last_change, "xenus.panel.height=32") != NULL,
          "event carries namespaced key and value");

    CHECK(xenus_channels_set_int(XENUS_CH_PANEL, "height", 999) != XENUS_OK,
          "out-of-range value rejected");
    CHECK(xenus_channels_set_string(XENUS_CH_WALLPAPER, "mode", "zoom") !=
              XENUS_OK, "choice validation rejects unknown mode");
    CHECK(xenus_channels_set_string(XENUS_CH_PANEL, "modules",
                                    "launcher,clock") == XENUS_OK,
          "string channel set");

    CHECK(xenus_channels_save() == XENUS_OK, "persist user overrides");
    xenus_channels_shutdown();
    CHECK(xenus_channels_init("/nonexistent/xenus/config", user) == XENUS_OK,
          "re-init");
    CHECK(xenus_channels_load() == XENUS_OK, "reload persisted file");
    CHECK(xenus_channels_get_int(XENUS_CH_PANEL, "height", &v) == XENUS_OK
              && v == 32, "panel.height persisted");
    CHECK(xenus_channels_get_string(XENUS_CH_PANEL, "modules", buf,
                                    sizeof(buf)) == XENUS_OK
              && strcmp(buf, "launcher,clock") == 0, "modules persisted");

    CHECK(xenus_channels_reset(XENUS_CH_PANEL, "height") == XENUS_OK,
          "reset one key");
    CHECK(xenus_channels_get_int(XENUS_CH_PANEL, "height", &v) == XENUS_OK
              && v == 28, "reset returns to default");
    CHECK(xenus_channels_reset_channel(XENUS_CH_WALLPAPER) == XENUS_OK,
          "reset whole channel");
    CHECK(xenus_channels_get_string(XENUS_CH_WALLPAPER, "mode", buf,
                                    sizeof(buf)) == XENUS_OK
              && strcmp(buf, "fill") == 0, "channel reset restores default");

    xenus_channels_shutdown();
    unlink(user);
    rmdir(dir);
    printf("%s: %d failure(s)\n", fails ? "FAILED" : "PASSED", fails);
    return fails ? 1 : 0;
}
