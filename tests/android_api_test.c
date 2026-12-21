/*
 * XENUS Android API tests: centralized Termux:API bridge.
 *
 * Non-destructive: fake Termux helpers live in a mkdtemp sandbox under
 * /tmp.  Every service is exercised separately; success/failure/timeout/
 * consent/permission paths and the PRoot-origin PREFIX bridge are checked
 * against real child processes and real responses.
 */
#include <xenus/android_api.h>

#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <time.h>
#include <unistd.h>

static int checks, fails;

#define CHECK(cond, what)                                                   \
    do {                                                                    \
        checks++;                                                           \
        if (!(cond)) {                                                      \
            fails++;                                                        \
            fprintf(stderr, "FAIL %s:%d %s\n", __FILE__, __LINE__, what);   \
        }                                                                   \
    } while (0)

#define CHECK_INT(got, want, what)                                          \
    do {                                                                    \
        int g_ = (int)(got), w_ = (int)(want);                              \
        checks++;                                                           \
        if (g_ != w_) {                                                     \
            fails++;                                                        \
            fprintf(stderr, "FAIL %s:%d %s (got %d want %d)\n",             \
                    __FILE__, __LINE__, what, g_, w_);                      \
        }                                                                   \
    } while (0)

static char root[256];
static char termux_prefix[300];
static char helper_bin[340];
static char empty_prefix[300];
static char cfg_dir[340];
static char cfg_missing[340];
static char log_path[340];

static int64_t now_ms(void)
{
    struct timespec ts;

    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (int64_t)ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
}

static void sleep_ms(int ms)
{
    struct timespec ts;

    ts.tv_sec = ms / 1000;
    ts.tv_nsec = (long)(ms % 1000) * 1000000L;
    nanosleep(&ts, NULL);
}

static int write_file(const char *path, const char *data, mode_t mode)
{
    int fd = open(path, O_WRONLY | O_CREAT | O_TRUNC, mode);

    if (fd < 0)
        return -1;
    if (write(fd, data, strlen(data)) != (ssize_t)strlen(data)) {
        close(fd);
        return -1;
    }
    if (fchmod(fd, mode) != 0) {
        close(fd);
        return -1;
    }
    return close(fd);
}

static char *read_file(const char *path)
{
    static char buf[16384];
    int fd = open(path, O_RDONLY);
    ssize_t n;

    if (fd < 0)
        return NULL;
    n = read(fd, buf, sizeof(buf) - 1);
    close(fd);
    if (n < 0)
        return NULL;
    buf[n] = '\0';
    return buf;
}

static void make_script(const char *dir, const char *name, const char *body)
{
    char path[512];
    char script[4096];

    snprintf(path, sizeof(path), "%s/%s", dir, name);
    snprintf(script, sizeof(script),
             "#!/bin/sh\n"
             "if [ -n \"$XENUS_TEST_LOG\" ]; then\n"
             "  { printf '%%s' \"${0##*/}\"; for a in \"$@\"; do "
             "printf ' [%%s]' \"$a\"; done; printf '\\n'; } "
             ">> \"$XENUS_TEST_LOG\" || exit 1\n"
             "fi\n"
             "case \"${XENUS_TEST_BEHAVIOR:-ok}\" in\n"
             "  fail) echo 'mock helper failure' >&2; exit 2;;\n"
             "  perm) echo 'Permission denied: not granted' >&2; exit 1;;\n"
             "  jsonerr) printf '{\"error\":\"mock failure\"}\\n'; exit 0;;\n"
             "  badjson) printf 'not-json\\n'; exit 0;;\n"
             "  empty) exit 0;;\n"
             "  sleep) sleep 2;;\n"
             "  env) printf '%%s|%%s|%%s\\n' \"$PREFIX\" "
             "\"$TERMUX_API_XENUS_BRIDGE\" \"$PATH\"; exit 0;;\n"
             "esac\n"
             "%s\n", body);
    CHECK(write_file(path, script, 0755) == 0, "write fake helper");
}

static void make_helpers(void)
{
    make_script(helper_bin, "termux-battery-status",
                "printf '%s\\n' '{\"percentage\":87,\"status\":\"CHARGING\","
                "\"plugged\":\"PLUGGED_AC\",\"temperature\":31.5}'");
    make_script(helper_bin, "termux-volume",
                "if [ \"$#\" -eq 0 ]; then printf '%s\\n' "
                "'[{\"stream\":\"music\",\"volume\":6,\"max_volume\":15,"
                "\"muted\":false}]'; fi");
    make_script(helper_bin, "termux-media-player", "exit 0");
    make_script(helper_bin, "termux-microphone-record",
                "printf '%s\\n' '{\"recording\":false}'");
    make_script(helper_bin, "termux-notification", "exit 0");
    make_script(helper_bin, "termux-vibrate", "exit 0");
    make_script(helper_bin, "termux-wifi-connectioninfo",
                "printf '%s\\n' '{\"enabled\":true,\"ssid\":\"TestNet\","
                "\"ip\":\"192.168.1.5\"}'");
    make_script(helper_bin, "termux-wifi-scaninfo",
                "printf '[]\\n'");
    make_script(helper_bin, "termux-location",
                "printf '%s\\n' '{\"latitude\":-6.2,\"longitude\":106.8}'");
    make_script(helper_bin, "termux-camera-info",
                "printf '%s\\n' '[{\"id\":\"0\",\"facing\":\"back\"}]'");
    make_script(helper_bin, "termux-camera-photo", "exit 0");
    make_script(helper_bin, "termux-sensor",
                "if [ \"$1\" = \"-l\" ]; then "
                "printf '%s\\n' '{\"accelerometer\":\"Accelerometer\"}'; "
                "else printf '%s\\n' "
                "'{\"accelerometer\":[0.1,0.2,0.3]}'; fi");
    make_script(helper_bin, "termux-clipboard-get",
                "printf 'clip-value\\n'");
    make_script(helper_bin, "termux-clipboard-set", "exit 0");
    make_script(helper_bin, "termux-toast", "exit 0");
    make_script(helper_bin, "termux-torch", "exit 0");
    make_script(helper_bin, "termux-tts-speak", "exit 0");
    make_script(helper_bin, "termux-brightness", "exit 0");
    make_script(helper_bin, "termux-telephony-deviceinfo",
                "printf '%s\\n' '{\"deviceId\":\"test\"}'");
}

typedef struct {
    int calls;
    int saw_consent;
    int done;
    int id;
    int last_status;
    int exit_code;
    xenus_android_result_t result;
} waiter_t;

static void waiter_cb(int id, int service, const xenus_android_result_t *res,
                      void *user)
{
    waiter_t *w = user;

    (void)service;
    w->calls++;
    w->id = id;
    w->last_status = res->status;
    if (res->status == XENUS_ANDROID_RESULT_CONSENT_REQUIRED) {
        w->saw_consent = 1;
        return;
    }
    w->done = 1;
    w->exit_code = res->exit_code;
    w->result = *res;
}

/* Drain the bridge through the same poll() contract the shell uses. */
static int pump_until(waiter_t *w, int timeout_ms)
{
    int64_t start = now_ms();

    while (!w->done && now_ms() - start < timeout_ms) {
        struct pollfd pfds[XENUS_ANDROID_MAX_POLLFDS];
        int n = xenus_android_pollfds(pfds, XENUS_ANDROID_MAX_POLLFDS);
        int t = xenus_android_timeout_ms();

        if (t < 0 || t > 10)
            t = 10;
        if (n > 0)
            poll(pfds, (nfds_t)n, t);
        else
            sleep_ms(t > 0 ? t : 1);
        xenus_android_tick();
    }
    return w->done;
}

static int pump_consent(waiter_t *w, int timeout_ms)
{
    int64_t start = now_ms();

    while (!w->saw_consent && !w->done && now_ms() - start < timeout_ms) {
        xenus_android_tick();
        if (!w->saw_consent && !w->done)
            sleep_ms(2);
    }
    return w->saw_consent;
}

static int count_log_lines(void)
{
    char *txt = read_file(log_path);
    int lines = 0;

    if (!txt)
        return 0;
    for (; *txt; txt++)
        if (*txt == '\n')
            lines++;
    return lines;
}

static int log_contains(const char *needle)
{
    char *txt = read_file(log_path);

    return txt && strstr(txt, needle) != NULL;
}

static int log_clear(void)
{
    return write_file(log_path, "", 0600) == 0 ? 0 : -1;
}

static int run_request(int svc, const xenus_android_params_t *p,
                       waiter_t *w, int timeout_ms)
{
    int id;

    memset(w, 0, sizeof(*w));
    id = xenus_android_request(svc, p, waiter_cb, w);
    if (id < 0)
        return id;
    if (!pump_until(w, timeout_ms))
        return -999;
    return w->last_status;
}

static int allow_policy(int svc)
{
    return xenus_android_set_policy(svc, XENUS_ANDROID_POLICY_ALLOW) ==
           XENUS_ANDROID_OK;
}

static void test_missing_environment(void)
{
    const xenus_android_env_t *env;
    xenus_android_service_info_t info;
    waiter_t w;
    int id;

    setenv("PREFIX", empty_prefix, 1);
    {
        char empty_bin[400];

        snprintf(empty_bin, sizeof(empty_bin), "%s/bin", empty_prefix);
        setenv("XENUS_TERMUX_API_BIN", empty_bin, 1);
    }
    CHECK(xenus_android_init(cfg_missing) == XENUS_ANDROID_OK,
          "init missing environment");
    env = xenus_android_env();
    CHECK_INT(env->helper_found, 0, "no helpers detected");
    CHECK_INT(env->installed_services, 0, "zero services available");
    CHECK(env->helper_error[0] != '\0', "missing helper error is explicit");
    CHECK(xenus_android_service_get(XENUS_ANDROID_SVC_BATTERY, &info) ==
          XENUS_ANDROID_OK, "service info missing env");
    CHECK_INT(info.available, 0, "battery unavailable without helper");
    memset(&w, 0, sizeof(w));
    id = xenus_android_request(XENUS_ANDROID_SVC_BATTERY, NULL,
                               waiter_cb, &w);
    CHECK(id > 0, "missing helper request accepted for async result");
    CHECK(pump_until(&w, 1000), "missing helper callback completes");
    CHECK_INT(w.last_status, XENUS_ANDROID_RESULT_UNAVAILABLE,
              "missing helper reports unavailable");
    CHECK_INT(w.result.status, XENUS_ANDROID_RESULT_UNAVAILABLE,
              "missing helper result status");
    xenus_android_shutdown();
}

static void test_detection_and_bridge(void)
{
    const xenus_android_env_t *env;
    xenus_android_service_info_t info;
    xenus_android_params_t p;
    waiter_t w;
    int s;

    setenv("PREFIX", termux_prefix, 1);
    setenv("PROOT_TMP_DIR", "/tmp", 1);
    unsetenv("XENUS_TERMUX_API_BIN");
    CHECK(xenus_android_init(cfg_dir) == XENUS_ANDROID_OK,
          "init full environment");
    env = xenus_android_env();
    CHECK_INT(env->helper_found, 1, "helpers detected via PREFIX/bin");
    CHECK_INT(env->installed_services, XENUS_ANDROID_SVC_COUNT,
              "all 19 services detected");
    CHECK_INT(env->termux, 1, "Termux environment detected");
    CHECK_INT(env->proot, 1, "PRoot environment detected");
    CHECK(strstr(env->helper_dir, "com.termux") != NULL,
          "helper dir resolved inside Termux prefix");
    CHECK(env->api_app != 0, "Termux:API app visibility is reported");
    for (s = 0; s < XENUS_ANDROID_SVC_COUNT; s++) {
        CHECK(xenus_android_service_get(s, &info) == XENUS_ANDROID_OK &&
              info.available, "service available after detection");
        CHECK(xenus_android_service_from_id(xenus_android_service_id(s)) == s,
              "service id roundtrip");
    }

    /* Sensitive services default to ASK; non-sensitive default ALLOW. */
    CHECK_INT(xenus_android_get_policy(XENUS_ANDROID_SVC_LOCATION),
              XENUS_ANDROID_POLICY_ASK, "location default ask");
    CHECK_INT(xenus_android_get_policy(XENUS_ANDROID_SVC_BATTERY),
              XENUS_ANDROID_POLICY_ALLOW, "battery default allow");
    CHECK_INT(xenus_android_get_policy(XENUS_ANDROID_SVC_TOAST),
              XENUS_ANDROID_POLICY_ALLOW, "toast default allow");

    /* PRoot -> Termux:API bridge: direct exec with PREFIX/PATH exposed. */
    memset(&p, 0, sizeof(p));
    snprintf(p.text, sizeof(p.text), "bridge");
    setenv("XENUS_TEST_BEHAVIOR", "env", 1);
    CHECK_INT(run_request(XENUS_ANDROID_SVC_TOAST, &p, &w, 2000),
              XENUS_ANDROID_RESULT_SUCCESS, "bridge environment request");
    CHECK(strstr(w.result.output, termux_prefix) == w.result.output,
          "child gets Termux PREFIX");
    CHECK(strstr(w.result.output, "|direct-exec|") != NULL,
          "child is direct-exec bridge");
    CHECK(strstr(w.result.output, helper_bin) != NULL,
          "child PATH starts with helper dir");
    unsetenv("XENUS_TEST_BEHAVIOR");

    /* XENUS_TERMUX_API_BIN overrides detection for custom locations. */
    unsetenv("PREFIX");
    setenv("XENUS_TERMUX_API_BIN", helper_bin, 1);
    xenus_android_refresh_detection();
    env = xenus_android_env();
    CHECK_INT(env->installed_services, XENUS_ANDROID_SVC_COUNT,
              "override bin detection");
    unsetenv("XENUS_TERMUX_API_BIN");
    setenv("PREFIX", termux_prefix, 1);
    xenus_android_refresh_detection();

    /* Explicit API error / non-JSON / no response must never be success. */
    setenv("XENUS_TEST_BEHAVIOR", "jsonerr", 1);
    CHECK_INT(run_request(XENUS_ANDROID_SVC_BATTERY, NULL, &w, 2000),
              XENUS_ANDROID_RESULT_FAILED, "JSON error rejected");
    setenv("XENUS_TEST_BEHAVIOR", "badjson", 1);
    CHECK_INT(run_request(XENUS_ANDROID_SVC_BATTERY, NULL, &w, 2000),
              XENUS_ANDROID_RESULT_FAILED, "invalid JSON rejected");
    setenv("XENUS_TEST_BEHAVIOR", "empty", 1);
    CHECK_INT(run_request(XENUS_ANDROID_SVC_BATTERY, NULL, &w, 2000),
              XENUS_ANDROID_RESULT_FAILED, "empty JSON rejected");
    unsetenv("XENUS_TEST_BEHAVIOR");

    /* Invalid arguments are rejected synchronously without forking. */
    memset(&p, 0, sizeof(p));
    CHECK_INT(xenus_android_request(XENUS_ANDROID_SVC_AUDIO_PLAYER, &p,
                                    waiter_cb, &w), XENUS_ANDROID_ERR_ARG,
              "audio path required");
    snprintf(p.path, sizeof(p.path), "/tmp/../etc/passwd");
    CHECK_INT(xenus_android_request(XENUS_ANDROID_SVC_AUDIO_PLAYER, &p,
                                    waiter_cb, &w), XENUS_ANDROID_ERR_ARG,
              "path traversal rejected");
    memset(&p, 0, sizeof(p));
    p.action = XENUS_ANDROID_ACT_READ;
    CHECK_INT(xenus_android_request(XENUS_ANDROID_SVC_SENSORS, &p,
                                    waiter_cb, &w), XENUS_ANDROID_ERR_ARG,
              "sensor name required");
    memset(&p, 0, sizeof(p));
    CHECK_INT(xenus_android_request(XENUS_ANDROID_SVC_TORCH, &p,
                                    waiter_cb, &w), XENUS_ANDROID_ERR_ARG,
              "torch action required");
    CHECK_INT(xenus_android_request(XENUS_ANDROID_SVC_COUNT, NULL,
                                    waiter_cb, &w), XENUS_ANDROID_ERR_ARG,
              "invalid service rejected");
}

static void test_services(void)
{
    xenus_android_params_t p;
    waiter_t w;
    int s;

    log_clear();
    setenv("XENUS_TEST_BEHAVIOR", "ok", 1);

    /* Battery */
    CHECK_INT(run_request(XENUS_ANDROID_SVC_BATTERY, NULL, &w, 2000),
              XENUS_ANDROID_RESULT_SUCCESS, "battery success");
    CHECK_INT(w.result.battery_percent, 87, "battery percentage parsed");
    CHECK_INT(w.result.battery_status, 1, "battery charging parsed");
    CHECK_INT(w.result.battery_plugged, 1, "battery plugged parsed");
    CHECK(log_contains("termux-battery-status"), "battery helper invoked");

    /* Audio volume info + set */
    memset(&p, 0, sizeof(p));
    CHECK_INT(run_request(XENUS_ANDROID_SVC_AUDIO_VOLUME, &p, &w, 2000),
              XENUS_ANDROID_RESULT_SUCCESS, "audio volume info");
    CHECK_INT(w.result.volume_percent, 40, "volume percent parsed");
    CHECK_INT(w.result.volume_muted, 0, "mute parsed");
    memset(&p, 0, sizeof(p));
    p.action = XENUS_ANDROID_ACT_SET;
    snprintf(p.subtype, sizeof(p.subtype), "music");
    p.value = 9;
    CHECK_INT(run_request(XENUS_ANDROID_SVC_AUDIO_VOLUME, &p, &w, 2000),
              XENUS_ANDROID_RESULT_SUCCESS, "audio volume set");
    CHECK(log_contains("termux-volume [music] [9]"), "volume set argv");

    /* Audio player play/pause/stop/info */
    memset(&p, 0, sizeof(p));
    p.action = XENUS_ANDROID_ACT_PLAY;
    snprintf(p.path, sizeof(p.path), "/tmp/a b.mp3");
    CHECK_INT(run_request(XENUS_ANDROID_SVC_AUDIO_PLAYER, &p, &w, 2000),
              XENUS_ANDROID_RESULT_SUCCESS, "audio play");
    CHECK(log_contains("termux-media-player [play] [/tmp/a b.mp3]"),
          "audio path stays one argv");
    memset(&p, 0, sizeof(p));
    p.action = XENUS_ANDROID_ACT_PAUSE;
    CHECK_INT(run_request(XENUS_ANDROID_SVC_AUDIO_PLAYER, &p, &w, 2000),
              XENUS_ANDROID_RESULT_SUCCESS, "audio pause");
    p.action = XENUS_ANDROID_ACT_STOP;
    CHECK_INT(run_request(XENUS_ANDROID_SVC_AUDIO_PLAYER, &p, &w, 2000),
              XENUS_ANDROID_RESULT_SUCCESS, "audio stop");
    p.action = XENUS_ANDROID_ACT_INFO;
    CHECK_INT(run_request(XENUS_ANDROID_SVC_AUDIO_PLAYER, &p, &w, 2000),
              XENUS_ANDROID_RESULT_SUCCESS, "audio info");

    /* Notification: shell metacharacters stay literal (no shell used). */
    memset(&p, 0, sizeof(p));
    snprintf(p.text, sizeof(p.text), "Title $(touch %s/marker)", root);
    snprintf(p.body, sizeof(p.body), "line1\nline2; echo injected");
    p.value = 7;
    CHECK_INT(run_request(XENUS_ANDROID_SVC_NOTIFICATION, &p, &w, 2000),
              XENUS_ANDROID_RESULT_SUCCESS, "notification success");
    {
        char marker[400];

        snprintf(marker, sizeof(marker), "%s/marker", root);
        CHECK(access(marker, F_OK) != 0, "no shell expansion in text");
    }
    CHECK(log_contains("termux-notification [--title] [Title $(touch"),
          "notification title passed literally");

    /* Vibrate */
    memset(&p, 0, sizeof(p));
    p.value = 150;
    CHECK_INT(run_request(XENUS_ANDROID_SVC_VIBRATE, &p, &w, 2000),
              XENUS_ANDROID_RESULT_SUCCESS, "vibrate success");
    CHECK(log_contains("termux-vibrate [-d] [150]"), "vibrate argv");

    /* Sensitive services with explicit user policy ALLOW. */
    for (s = 0; s < XENUS_ANDROID_SVC_COUNT; s++) {
        xenus_android_service_info_t info;

        xenus_android_service_get(s, &info);
        if (info.sensitive)
            CHECK(allow_policy(s), "allow policy for sensitive service");
    }

    memset(&p, 0, sizeof(p));
    snprintf(p.path, sizeof(p.path), "/tmp/rec.m4a");
    p.value = 5;
    CHECK_INT(run_request(XENUS_ANDROID_SVC_MICROPHONE, &p, &w, 2000),
              XENUS_ANDROID_RESULT_SUCCESS, "microphone start");
    CHECK(log_contains("termux-microphone-record [-f] [/tmp/rec.m4a] [-l] [5]"),
          "microphone start argv");
    memset(&p, 0, sizeof(p));
    p.action = XENUS_ANDROID_ACT_STOP;
    CHECK_INT(run_request(XENUS_ANDROID_SVC_MICROPHONE, &p, &w, 2000),
              XENUS_ANDROID_RESULT_SUCCESS, "microphone stop");
    CHECK(log_contains("termux-microphone-record [-q]"), "microphone stop argv");
    memset(&p, 0, sizeof(p));
    p.action = XENUS_ANDROID_ACT_INFO;
    CHECK_INT(run_request(XENUS_ANDROID_SVC_MICROPHONE, &p, &w, 2000),
              XENUS_ANDROID_RESULT_SUCCESS, "microphone info");

    CHECK_INT(run_request(XENUS_ANDROID_SVC_WIFI_INFO, NULL, &w, 2000),
              XENUS_ANDROID_RESULT_SUCCESS, "wifi info");
    CHECK_INT(run_request(XENUS_ANDROID_SVC_WIFI_SCAN, NULL, &w, 2000),
              XENUS_ANDROID_RESULT_SUCCESS, "wifi scan");
    CHECK_INT(run_request(XENUS_ANDROID_SVC_LOCATION, NULL, &w, 2000),
              XENUS_ANDROID_RESULT_SUCCESS, "location");
    CHECK(strstr(w.result.output, "latitude") != NULL, "location response");
    CHECK_INT(run_request(XENUS_ANDROID_SVC_CAMERA_INFO, NULL, &w, 2000),
              XENUS_ANDROID_RESULT_SUCCESS, "camera info");
    memset(&p, 0, sizeof(p));
    p.value = 2;
    snprintf(p.path, sizeof(p.path), "/tmp/photo.jpg");
    CHECK_INT(run_request(XENUS_ANDROID_SVC_CAMERA_PHOTO, &p, &w, 2000),
              XENUS_ANDROID_RESULT_SUCCESS, "camera photo");
    CHECK(log_contains("termux-camera-photo [-c] [2] [/tmp/photo.jpg]"),
          "camera photo argv");
    memset(&p, 0, sizeof(p));
    p.action = XENUS_ANDROID_ACT_LIST;
    CHECK_INT(run_request(XENUS_ANDROID_SVC_SENSORS, &p, &w, 2000),
              XENUS_ANDROID_RESULT_SUCCESS, "sensors list");
    memset(&p, 0, sizeof(p));
    p.action = XENUS_ANDROID_ACT_READ;
    snprintf(p.text, sizeof(p.text), "accelerometer");
    p.value = 3;
    CHECK_INT(run_request(XENUS_ANDROID_SVC_SENSORS, &p, &w, 2000),
              XENUS_ANDROID_RESULT_SUCCESS, "sensors read");
    CHECK(log_contains("termux-sensor [-s] [accelerometer] [-n] [3]"),
          "sensor read argv");
    CHECK_INT(run_request(XENUS_ANDROID_SVC_CLIPBOARD_READ, NULL, &w, 2000),
              XENUS_ANDROID_RESULT_SUCCESS, "clipboard read");
    CHECK(strstr(w.result.output, "clip-value") != NULL,
          "clipboard read output");
    memset(&p, 0, sizeof(p));
    snprintf(p.text, sizeof(p.text), "copied $(literal)");
    CHECK_INT(run_request(XENUS_ANDROID_SVC_CLIPBOARD_WRITE, &p, &w, 2000),
              XENUS_ANDROID_RESULT_SUCCESS, "clipboard write");
    CHECK(log_contains("termux-clipboard-set [copied $(literal)]"),
          "clipboard write literal argv");
    CHECK_INT(run_request(XENUS_ANDROID_SVC_TELEPHONY_INFO, NULL, &w, 2000),
              XENUS_ANDROID_RESULT_SUCCESS, "telephony info");

    /* Other Termux:API controls */
    memset(&p, 0, sizeof(p));
    snprintf(p.text, sizeof(p.text), "hello");
    CHECK_INT(run_request(XENUS_ANDROID_SVC_CLIPBOARD_WRITE, &p, &w, 2000),
              XENUS_ANDROID_RESULT_SUCCESS, "clipboard write simple");
    CHECK_INT(run_request(XENUS_ANDROID_SVC_TOAST, &p, &w, 2000),
              XENUS_ANDROID_RESULT_SUCCESS, "toast");
    memset(&p, 0, sizeof(p));
    p.action = XENUS_ANDROID_ACT_ON;
    CHECK_INT(run_request(XENUS_ANDROID_SVC_TORCH, &p, &w, 2000),
              XENUS_ANDROID_RESULT_SUCCESS, "torch on");
    CHECK(log_contains("termux-torch [on]"), "torch argv");
    p.action = XENUS_ANDROID_ACT_OFF;
    CHECK_INT(run_request(XENUS_ANDROID_SVC_TORCH, &p, &w, 2000),
              XENUS_ANDROID_RESULT_SUCCESS, "torch off");
    memset(&p, 0, sizeof(p));
    snprintf(p.text, sizeof(p.text), "spoken text");
    CHECK_INT(run_request(XENUS_ANDROID_SVC_TTS, &p, &w, 2000),
              XENUS_ANDROID_RESULT_SUCCESS, "tts");
    memset(&p, 0, sizeof(p));
    p.value = 120;
    CHECK_INT(run_request(XENUS_ANDROID_SVC_BRIGHTNESS, &p, &w, 2000),
              XENUS_ANDROID_RESULT_SUCCESS, "brightness");
    CHECK(log_contains("termux-brightness [120]"), "brightness argv");
}

static void test_async_and_failures(void)
{
    waiter_t w;
    xenus_android_service_info_t info;
    int64_t t0, elapsed;
    int id;

    log_clear();
    setenv("XENUS_TEST_BEHAVIOR", "sleep", 1);
    xenus_android_set_timeout_ms(250);
    memset(&w, 0, sizeof(w));
    t0 = now_ms();
    id = xenus_android_request(XENUS_ANDROID_SVC_BATTERY, NULL,
                               waiter_cb, &w);
    elapsed = now_ms() - t0;
    CHECK(id > 0, "async request accepted");
    CHECK(elapsed < 100, "submit does not block event loop");
    CHECK_INT(xenus_android_pending_count(), 1, "pending while running");
    {
        struct pollfd pfds[XENUS_ANDROID_MAX_POLLFDS];
        int n = xenus_android_pollfds(pfds, XENUS_ANDROID_MAX_POLLFDS);
        int t = xenus_android_timeout_ms();

        CHECK(n >= 1, "running request exposes poll fds");
        CHECK(t >= 0 && t <= 250, "timeout is bounded");
    }
    t0 = now_ms();
    CHECK(pump_until(&w, 2000), "slow request finishes via poll loop");
    elapsed = now_ms() - t0;
    CHECK_INT(w.last_status, XENUS_ANDROID_RESULT_TIMEOUT,
              "slow request times out");
    CHECK(elapsed >= 200 && elapsed < 1500, "timeout fires near deadline");
    CHECK_INT(xenus_android_pending_count(), 0, "slot freed after timeout");
    xenus_android_set_timeout_ms(0);
    unsetenv("XENUS_TEST_BEHAVIOR");

    /* A failed helper reports failure and does not poison the next call. */
    setenv("XENUS_TEST_BEHAVIOR", "fail", 1);
    CHECK_INT(run_request(XENUS_ANDROID_SVC_BATTERY, NULL, &w, 2000),
              XENUS_ANDROID_RESULT_FAILED, "helper failure reported");
    CHECK_INT(w.exit_code, 2, "helper exit code propagated");
    CHECK(strstr(w.result.error, "mock helper failure") != NULL,
          "helper stderr captured");
    xenus_android_service_get(XENUS_ANDROID_SVC_BATTERY, &info);
    CHECK(info.failure_count >= 1, "failure counter updated");
    unsetenv("XENUS_TEST_BEHAVIOR");
    CHECK_INT(run_request(XENUS_ANDROID_SVC_BATTERY, NULL, &w, 2000),
              XENUS_ANDROID_RESULT_SUCCESS, "next call works after failure");
    xenus_android_service_get(XENUS_ANDROID_SVC_BATTERY, &info);
    CHECK(info.success_count >= 1, "success counter updated");

    /* Android permission denial is learned from the real response. */
    CHECK(allow_policy(XENUS_ANDROID_SVC_MICROPHONE), "allow mic");
    setenv("XENUS_TEST_BEHAVIOR", "perm", 1);
    {
        xenus_android_params_t p;

        memset(&p, 0, sizeof(p));
        snprintf(p.path, sizeof(p.path), "/tmp/rec2.m4a");
        CHECK_INT(run_request(XENUS_ANDROID_SVC_MICROPHONE, &p, &w, 2000),
                  XENUS_ANDROID_RESULT_FAILED, "permission failure reported");
        CHECK_INT(w.result.android_permission, XENUS_ANDROID_PERM_DENIED,
                  "permission denial recorded");
        xenus_android_service_get(XENUS_ANDROID_SVC_MICROPHONE, &info);
        CHECK_INT(info.android_permission_state, XENUS_ANDROID_PERM_DENIED,
                  "service info shows denied permission");
        unsetenv("XENUS_TEST_BEHAVIOR");
        CHECK_INT(run_request(XENUS_ANDROID_SVC_MICROPHONE, &p, &w, 2000),
                  XENUS_ANDROID_RESULT_SUCCESS, "mic works after permission grant");
        CHECK_INT(w.result.android_permission, XENUS_ANDROID_PERM_GRANTED,
                  "permission grant learned");
    }
}

static void test_consent_and_persistence(void)
{
    waiter_t w;
    struct stat st;
    int id;
    char path[512];

    CHECK(xenus_android_set_policy(XENUS_ANDROID_SVC_LOCATION,
                                   XENUS_ANDROID_POLICY_ASK) ==
          XENUS_ANDROID_OK, "location set ask");

    /* 1. policy ASK -> consent required, deny -> helper never runs. */
    log_clear();
    memset(&w, 0, sizeof(w));
    id = xenus_android_request(XENUS_ANDROID_SVC_LOCATION, NULL,
                               waiter_cb, &w);
    CHECK(id > 0, "sensitive request queued");
    CHECK(pump_consent(&w, 1000), "consent required callback");
    CHECK_INT(w.calls, 1, "consent callback invoked once");
    CHECK_INT(count_log_lines(), 0, "helper not run before consent");
    CHECK(xenus_android_confirm(w.id, 0, 0) == XENUS_ANDROID_OK,
          "deny pending request");
    CHECK(pump_until(&w, 1000), "deny callback completes");
    CHECK_INT(w.last_status, XENUS_ANDROID_RESULT_DENIED,
              "user denial reported");
    CHECK_INT(count_log_lines(), 0, "denied request never forks");

    /* 2. allow once -> runs, policy remains ASK. */
    memset(&w, 0, sizeof(w));
    id = xenus_android_request(XENUS_ANDROID_SVC_LOCATION, NULL,
                               waiter_cb, &w);
    CHECK(id > 0 && pump_consent(&w, 1000), "second consent prompt");
    CHECK(xenus_android_confirm(w.id, 1, 0) == XENUS_ANDROID_OK,
          "allow once");
    CHECK(pump_until(&w, 2000), "allow once completes");
    CHECK_INT(w.last_status, XENUS_ANDROID_RESULT_SUCCESS,
              "allowed request succeeds");
    CHECK_INT(count_log_lines(), 1, "helper ran exactly once");
    CHECK_INT(xenus_android_get_policy(XENUS_ANDROID_SVC_LOCATION),
              XENUS_ANDROID_POLICY_ASK, "allow once does not persist");

    /* 3. allow + remember -> persisted to 0600 file; survives restart. */
    memset(&w, 0, sizeof(w));
    id = xenus_android_request(XENUS_ANDROID_SVC_LOCATION, NULL,
                               waiter_cb, &w);
    CHECK(id > 0 && pump_consent(&w, 1000), "third consent prompt");
    CHECK(xenus_android_confirm(w.id, 1, 1) == XENUS_ANDROID_OK,
          "allow and remember");
    CHECK(pump_until(&w, 2000), "remembered request completes");
    CHECK_INT(w.last_status, XENUS_ANDROID_RESULT_SUCCESS,
              "remembered request succeeds");
    CHECK_INT(xenus_android_get_policy(XENUS_ANDROID_SVC_LOCATION),
              XENUS_ANDROID_POLICY_ALLOW, "remember updates policy");
    snprintf(path, sizeof(path), "%s/permissions.conf", cfg_dir);
    CHECK(stat(path, &st) == 0 && S_ISREG(st.st_mode), "policy store exists");
    CHECK_INT(st.st_mode & 0777, 0600, "policy store is 0600");
    CHECK(stat(cfg_dir, &st) == 0 && (st.st_mode & 0777) == 0700,
          "policy dir is 0700");
    {
        char *txt = read_file(path);

        CHECK(txt && strstr(txt, "location=allow") != NULL,
              "policy persisted on disk");
    }

    xenus_android_shutdown();
    CHECK(xenus_android_init(cfg_dir) == XENUS_ANDROID_OK,
          "re-init persisted policy");
    CHECK_INT(xenus_android_get_policy(XENUS_ANDROID_SVC_LOCATION),
              XENUS_ANDROID_POLICY_ALLOW, "persisted policy loaded");
    {
        const xenus_android_env_t *env = xenus_android_env();

        CHECK(env->helper_found, "helpers redetected after re-init");
    }

    /* 4. policy DENY blocks without consent or fork. */
    CHECK(xenus_android_set_policy(XENUS_ANDROID_SVC_LOCATION,
                                   XENUS_ANDROID_POLICY_DENY) ==
          XENUS_ANDROID_OK, "location set deny");
    log_clear();
    memset(&w, 0, sizeof(w));
    id = xenus_android_request(XENUS_ANDROID_SVC_LOCATION, NULL,
                               waiter_cb, &w);
    CHECK(id > 0 && pump_until(&w, 1000), "deny callback completes");
    CHECK_INT(w.last_status, XENUS_ANDROID_RESULT_DENIED,
              "policy deny reported");
    CHECK(!w.saw_consent, "deny does not prompt");
    CHECK_INT(count_log_lines(), 0, "policy deny never forks");
    CHECK(xenus_android_set_policy(XENUS_ANDROID_SVC_LOCATION,
                                   XENUS_ANDROID_POLICY_ASK) ==
          XENUS_ANDROID_OK, "location restore ask");

    /* 5. cancel pending consent and running helper. */
    log_clear();
    memset(&w, 0, sizeof(w));
    id = xenus_android_request(XENUS_ANDROID_SVC_LOCATION, NULL,
                               waiter_cb, &w);
    CHECK(id > 0 && pump_consent(&w, 1000), "consent prompt for cancel");
    CHECK(xenus_android_cancel(w.id) == XENUS_ANDROID_OK, "cancel consent");
    CHECK(pump_until(&w, 1000), "cancel callback completes");
    CHECK_INT(w.last_status, XENUS_ANDROID_RESULT_CANCELLED,
              "cancelled status");
    setenv("XENUS_TEST_BEHAVIOR", "sleep", 1);
    memset(&w, 0, sizeof(w));
    id = xenus_android_request(XENUS_ANDROID_SVC_BATTERY, NULL,
                               waiter_cb, &w);
    CHECK(id > 0, "running request submitted for cancel");
    CHECK(xenus_android_cancel(id) == XENUS_ANDROID_OK,
          "cancel running request");
    CHECK(pump_until(&w, 1000), "cancelled running request completes");
    CHECK_INT(w.last_status, XENUS_ANDROID_RESULT_CANCELLED,
              "running cancel status");
    unsetenv("XENUS_TEST_BEHAVIOR");

    /* 6. Symlinked policy file fails closed (ignored -> defaults). */
    {
        char symcfg[340], target[400], linkpath[400];

        xenus_android_shutdown();
        snprintf(symcfg, sizeof(symcfg), "%s/cfg-symlink", root);
        CHECK(mkdir(symcfg, 0700) == 0, "make symlink cfg dir");
        snprintf(target, sizeof(target), "%s/target.conf", root);
        snprintf(linkpath, sizeof(linkpath), "%s/permissions.conf", symcfg);
        CHECK(write_file(target, "battery=deny\nlocation=allow\n", 0600) == 0,
              "write symlink target");
        CHECK(symlink(target, linkpath) == 0, "symlink policy file");
        CHECK(xenus_android_init(symcfg) == XENUS_ANDROID_OK,
              "init with symlink store");
        CHECK_INT(xenus_android_get_policy(XENUS_ANDROID_SVC_BATTERY),
                  XENUS_ANDROID_POLICY_ALLOW, "symlink store ignored");
        CHECK_INT(xenus_android_get_policy(XENUS_ANDROID_SVC_LOCATION),
                  XENUS_ANDROID_POLICY_ASK, "symlink deny not loaded");
        xenus_android_shutdown();
        CHECK(xenus_android_init(cfg_dir) == XENUS_ANDROID_OK,
              "restore cfg dir");
    }

    /* 7. Refresh detects a missing helper instead of claiming availability. */
    {
        char toast[512];
        xenus_android_service_info_t info;
        int rc;

        /* Pin the helper directory so this host's Termux helpers (if any)
         * cannot satisfy a service after the test removes its fixture. */
        setenv("XENUS_TERMUX_API_BIN", helper_bin, 1);
        xenus_android_refresh_detection();
        snprintf(toast, sizeof(toast), "%s/termux-toast", helper_bin);
        CHECK(unlink(toast) == 0, "remove one helper");
        xenus_android_refresh_detection();
        CHECK(xenus_android_service_get(XENUS_ANDROID_SVC_TOAST, &info) ==
              XENUS_ANDROID_OK, "toast info after removal");
        CHECK_INT(info.available, 0, "missing helper marked unavailable");
        CHECK(xenus_android_service_get(XENUS_ANDROID_SVC_BATTERY, &info) ==
              XENUS_ANDROID_OK && info.available,
              "other services remain available");
        {
            xenus_android_params_t p;
            waiter_t tw;

            memset(&p, 0, sizeof(p));
            snprintf(p.text, sizeof(p.text), "gone");
            rc = run_request(XENUS_ANDROID_SVC_TOAST, &p, &tw, 1000);
            CHECK_INT(rc, XENUS_ANDROID_RESULT_UNAVAILABLE,
                      "missing helper request unavailable");
        }
        make_script(helper_bin, "termux-toast", "exit 0");
        xenus_android_refresh_detection();
        CHECK(xenus_android_service_get(XENUS_ANDROID_SVC_TOAST, &info) ==
              XENUS_ANDROID_OK && info.available,
              "restored helper detected again");
        unsetenv("XENUS_TERMUX_API_BIN");
        setenv("PREFIX", termux_prefix, 1);
        xenus_android_refresh_detection();
    }
}

static void remove_tree(const char *path)
{
    struct stat st;
    DIR *d;
    struct dirent *de;

    if (lstat(path, &st) != 0)
        return;
    if (S_ISDIR(st.st_mode) && !S_ISLNK(st.st_mode)) {
        d = opendir(path);
        if (!d)
            return;
        while ((de = readdir(d)) != NULL) {
            char child[1024];

            if (strcmp(de->d_name, ".") == 0 ||
                strcmp(de->d_name, "..") == 0)
                continue;
            snprintf(child, sizeof(child), "%s/%s", path, de->d_name);
            remove_tree(child);
        }
        closedir(d);
        rmdir(path);
    } else {
        unlink(path);
    }
}

static int mkdir_chain(const char *path)
{
    char buf[512];
    char *p;

    snprintf(buf, sizeof(buf), "%s", path);
    for (p = buf + 1; *p; p++) {
        if (*p != '/')
            continue;
        *p = '\0';
        if (mkdir(buf, 0755) != 0 && errno != EEXIST)
            return -1;
        *p = '/';
    }
    if (mkdir(buf, 0755) != 0 && errno != EEXIST)
        return -1;
    return 0;
}

int main(void)
{
    char tmpl[] = "/tmp/xenus-android-test-XXXXXX";
    char *base;

    base = mkdtemp(tmpl);
    if (!base) {
        perror("mkdtemp");
        return 1;
    }
    snprintf(root, sizeof(root), "%s", base);
    snprintf(termux_prefix, sizeof(termux_prefix),
             "%s/com.termux/files/usr", root);
    snprintf(helper_bin, sizeof(helper_bin), "%s/bin", termux_prefix);
    snprintf(empty_prefix, sizeof(empty_prefix), "%s/empty-prefix", root);
    snprintf(cfg_dir, sizeof(cfg_dir), "%s/cfg", root);
    snprintf(cfg_missing, sizeof(cfg_missing), "%s/cfg-missing", root);
    snprintf(log_path, sizeof(log_path), "%s/helpers.log", root);

    CHECK(mkdir_chain(helper_bin) == 0, "helper bin created");
    CHECK(mkdir_chain(empty_prefix) == 0, "empty prefix created");
    {
        char p[400];

        snprintf(p, sizeof(p), "%s/bin", empty_prefix);
        CHECK(mkdir(p, 0755) == 0, "empty bin created");
    }
    log_clear();
    make_helpers();
    setenv("XENUS_TEST_LOG", log_path, 1);

    test_missing_environment();
    test_detection_and_bridge();
    test_services();
    test_async_and_failures();
    test_consent_and_persistence();

    xenus_android_shutdown();
    remove_tree(root);
    printf("android_api_test: %d checks, %d failures\n", checks, fails);
    return fails ? 1 : 0;
}
