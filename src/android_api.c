/*
 * XENUS Android API - centralized, asynchronous Termux:API bridge.
 *
 * No daemon, no thread.  Each request forks a short-lived wrapper that
 * runs a Termux helper directly (execv, never /bin/sh -c), captures
 * stdout/stderr/exit status and reports back through the single XENUS
 * poll() loop.  Services are only reported available when the helper is
 * really present and executable; success is only accepted with exit
 * status 0 and a valid non-error response.
 */
#include <xenus/android_api.h>

#include <ctype.h>
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#include <xenus/security.h>

#define ANDROID_MAX_FDS 3
#define ANDROID_MAX_ARGS 10
#define ANDROID_STORE_FILE "permissions.conf"

typedef struct {
    const char *id;
    const char *label;
    const char *helper;
    const char *permission;
    int sensitive;
    int json;
    int timeout_ms;
} android_service_def_t;

static const android_service_def_t svc_defs[XENUS_ANDROID_SVC_COUNT] = {
    { "battery", "Battery", "termux-battery-status",
      "", 0, 1, 3000 },
    { "audio_volume", "Audio volume", "termux-volume",
      "", 0, 1, 3000 },
    { "audio_player", "Audio playback", "termux-media-player",
      "", 0, 0, 4000 },
    { "microphone", "Microphone / recording", "termux-microphone-record",
      "RECORD_AUDIO", 1, 0, 5000 },
    { "notification", "Android notification", "termux-notification",
      "POST_NOTIFICATIONS (Android 13+)", 0, 0, 3000 },
    { "vibrate", "Vibration", "termux-vibrate",
      "VIBRATE", 0, 0, 3000 },
    { "wifi_info", "Wi-Fi connection info", "termux-wifi-connectioninfo",
      "ACCESS_FINE_LOCATION / NEARBY_WIFI_DEVICES", 1, 1, 5000 },
    { "wifi_scan", "Wi-Fi scan", "termux-wifi-scaninfo",
      "ACCESS_FINE_LOCATION / NEARBY_WIFI_DEVICES", 1, 1, 8000 },
    { "location", "Location", "termux-location",
      "ACCESS_FINE_LOCATION / ACCESS_COARSE_LOCATION", 1, 1, 8000 },
    { "camera_info", "Camera info", "termux-camera-info",
      "CAMERA (device dependent)", 1, 1, 4000 },
    { "camera_photo", "Camera photo", "termux-camera-photo",
      "CAMERA", 1, 0, 8000 },
    { "sensors", "Sensors", "termux-sensor",
      "", 1, 1, 5000 },
    { "clipboard_read", "Android clipboard read", "termux-clipboard-get",
      "", 1, 0, 3000 },
    { "clipboard_write", "Android clipboard write", "termux-clipboard-set",
      "", 0, 0, 3000 },
    { "toast", "Android toast", "termux-toast",
      "", 0, 0, 3000 },
    { "torch", "Torch", "termux-torch",
      "CAMERA (device dependent)", 0, 0, 3000 },
    { "tts", "Text to speech", "termux-tts-speak",
      "", 0, 0, 5000 },
    { "brightness", "Brightness", "termux-brightness",
      "WRITE_SETTINGS (device dependent)", 0, 0, 3000 },
    { "telephony_info", "Telephony device info", "termux-telephony-deviceinfo",
      "READ_PHONE_STATE", 1, 1, 5000 }
};

typedef struct {
    int used;
    int id;
    int service;
    int state;
    int consent_notified;
    int exit_code;
    int status_value;
    size_t status_bytes;
    pid_t pid;
    int out_fd, err_fd, status_fd;
    char *argv[ANDROID_MAX_ARGS + 1];
    int argc;
    xenus_android_params_t params;
    char helper_path[XENUS_ANDROID_PATH_MAX];
    char *out;
    size_t out_len;
    int out_trunc;
    char *err;
    size_t err_len;
    int err_trunc;
    int64_t created_ms;
    int64_t deadline_ms;
    xenus_android_cb_t cb;
    void *user;
    int dispatch_final;
    xenus_android_result_t result;
} android_request_t;

enum {
    RQ_FREE = 0,
    RQ_WAIT_CONSENT,
    RQ_RUNNING,
    RQ_FINAL
};

static int android_inited;
static char android_store_dir[XENUS_ANDROID_PATH_MAX];
static char android_store_path[XENUS_ANDROID_PATH_MAX + 64];
static xenus_android_env_t android_env;
static char helper_paths[XENUS_ANDROID_SVC_COUNT][XENUS_ANDROID_PATH_MAX];
static int service_policy[XENUS_ANDROID_SVC_COUNT];
static int service_perm_state[XENUS_ANDROID_SVC_COUNT];
static int service_last_status[XENUS_ANDROID_SVC_COUNT];
static uint64_t service_success[XENUS_ANDROID_SVC_COUNT];
static uint64_t service_failure[XENUS_ANDROID_SVC_COUNT];
static char service_last_error[XENUS_ANDROID_SVC_COUNT][XENUS_ANDROID_ERROR_MAX];
static android_request_t requests[XENUS_ANDROID_MAX_REQUESTS];
static int next_request_id = 1;
static int timeout_override_ms;
static xenus_android_event_fn_t event_hook;
static void *event_hook_user;

/* ------------------------------------------------------------- helpers -- */

static int64_t now_ms(void)
{
    struct timespec ts;

    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0)
        return 0;
    return (int64_t)ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
}

static void copy_str(char *dst, size_t size, const char *src)
{
    size_t n;

    if (!size)
        return;
    if (!src)
        src = "";
    n = strnlen(src, size - 1);
    if (n)
        memcpy(dst, src, n);
    dst[n] = '\0';
}

static char *dup_str(const char *s)
{
    size_t n;
    char *p;

    if (!s)
        s = "";
    n = strlen(s) + 1;
    p = malloc(n);
    if (p)
        memcpy(p, s, n);
    return p;
}

static const android_service_def_t *def_for(int service)
{
    if (service < 0 || service >= XENUS_ANDROID_SVC_COUNT)
        return NULL;
    return &svc_defs[service];
}

static int default_policy(int service)
{
    const android_service_def_t *d = def_for(service);

    if (!d)
        return XENUS_ANDROID_POLICY_DENY;
    return d->sensitive ? XENUS_ANDROID_POLICY_ASK
                        : XENUS_ANDROID_POLICY_ALLOW;
}

/* --------------------------------------------------------- secure dir -- */

static int ensure_dir(const char *path)
{
    char buf[XENUS_ANDROID_PATH_MAX];
    size_t len, i;
    struct stat st;

    if (!path || !*path || path[0] != '/' || strlen(path) >= sizeof(buf))
        return -1;
    snprintf(buf, sizeof(buf), "%s", path);
    len = strlen(buf);
    while (len > 1 && buf[len - 1] == '/')
        buf[--len] = '\0';
    for (i = 1; i <= len; i++) {
        int leaf;
        char saved;

        if (buf[i] != '/' && buf[i] != '\0')
            continue;
        leaf = (i == len);
        saved = buf[i];
        buf[i] = '\0';
        if (mkdir(buf, 0700) != 0 && errno != EEXIST)
            return -1;
        if (lstat(buf, &st) != 0 || !S_ISDIR(st.st_mode) ||
            S_ISLNK(st.st_mode))
            return -1;
        /* Never chmod ancestors such as /tmp; they just need to be real
         * directories we trust (root or current user). */
        if (leaf) {
            if (st.st_uid != geteuid() ||
                ((st.st_mode & 0777) != 0700 && chmod(buf, 0700) != 0))
                return -1;
        } else if (st.st_uid != 0 && st.st_uid != geteuid()) {
            return -1;
        }
        buf[i] = saved;
    }
    return 0;
}

static int resolve_store_dir(const char *dir, char *out, size_t size)
{
    const char *env, *home, *xdg;
    int n;

    if (dir && *dir) {
        n = snprintf(out, size, "%s", dir);
        return n > 0 && (size_t)n < size ? 0 : -1;
    }
    env = getenv("XENUS_ANDROID_DIR");
    if (env && *env) {
        n = snprintf(out, size, "%s", env);
        return n > 0 && (size_t)n < size ? 0 : -1;
    }
    xdg = getenv("XDG_CONFIG_HOME");
    home = getenv("HOME");
    if (xdg && *xdg)
        n = snprintf(out, size, "%s/xenus/android-api", xdg);
    else if (home && *home)
        n = snprintf(out, size, "%s/.config/xenus/android-api", home);
    else
        return -1;
    return n > 0 && (size_t)n < size ? 0 : -1;
}

static void reset_service_state(void)
{
    int i;

    for (i = 0; i < XENUS_ANDROID_SVC_COUNT; i++) {
        service_policy[i] = default_policy(i);
        service_perm_state[i] = XENUS_ANDROID_PERM_UNKNOWN;
        service_last_status[i] = -1;
        service_success[i] = 0;
        service_failure[i] = 0;
        service_last_error[i][0] = '\0';
    }
}

static void load_policies(void)
{
    int i;
    int fd;
    struct stat st;
    FILE *f;
    char line[256];

    reset_service_state();
    if (!android_store_path[0])
        return;
    fd = open(android_store_path, O_RDONLY | O_NOFOLLOW);
    if (fd < 0)
        return;
    if (fstat(fd, &st) != 0 || !S_ISREG(st.st_mode) ||
        st.st_uid != geteuid() || (st.st_mode & 0077) != 0) {
        close(fd);
        return;
    }
    f = fdopen(fd, "r");
    if (!f) {
        close(fd);
        return;
    }
    while (fgets(line, sizeof(line), f)) {
        char *eq, *val, *p, *e;

        p = line;
        while (*p && isspace((unsigned char)*p))
            p++;
        eq = strchr(p, '=');
        if (!eq)
            continue;
        *eq = '\0';
        val = eq + 1;
        e = p + strlen(p);
        while (e > p && isspace((unsigned char)e[-1]))
            *--e = '\0';
        while (*val && isspace((unsigned char)*val))
            val++;
        e = val + strlen(val);
        while (e > val && isspace((unsigned char)e[-1]))
            *--e = '\0';
        for (i = 0; i < XENUS_ANDROID_SVC_COUNT; i++) {
            if (strcmp(p, svc_defs[i].id) != 0)
                continue;
            if (strcmp(val, "allow") == 0)
                service_policy[i] = XENUS_ANDROID_POLICY_ALLOW;
            else if (strcmp(val, "deny") == 0)
                service_policy[i] = XENUS_ANDROID_POLICY_DENY;
            else if (strcmp(val, "ask") == 0)
                service_policy[i] = XENUS_ANDROID_POLICY_ASK;
            break;
        }
    }
    fclose(f);
}

int xenus_android_save(void)
{
    char tmp[XENUS_ANDROID_PATH_MAX + 96];
    int fd = -1;
    FILE *f;
    int i, attempt;

    if (!android_store_path[0])
        return XENUS_ANDROID_ERR_STATE;
    if (ensure_dir(android_store_dir) != 0)
        return XENUS_ANDROID_ERR_IO;
    for (attempt = 0; attempt < 10; attempt++) {
        if (attempt == 0)
            snprintf(tmp, sizeof(tmp), "%s/.%s.tmp.%ld",
                     android_store_dir, ANDROID_STORE_FILE,
                     (long)getpid());
        else
            snprintf(tmp, sizeof(tmp), "%s/.%s.tmp.%ld.%d",
                     android_store_dir, ANDROID_STORE_FILE,
                     (long)getpid(), attempt);
        fd = open(tmp, O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW, 0600);
        if (fd >= 0 || errno != EEXIST)
            break;
    }
    if (fd < 0)
        return XENUS_ANDROID_ERR_IO;
    f = fdopen(fd, "w");
    if (!f) {
        close(fd);
        unlink(tmp);
        return XENUS_ANDROID_ERR_IO;
    }
    for (i = 0; i < XENUS_ANDROID_SVC_COUNT; i++) {
        const char *p = service_policy[i] == XENUS_ANDROID_POLICY_ALLOW
            ? "allow" : service_policy[i] == XENUS_ANDROID_POLICY_DENY
            ? "deny" : "ask";

        if (fprintf(f, "%s=%s\n", svc_defs[i].id, p) < 0) {
            fclose(f);
            unlink(tmp);
            return XENUS_ANDROID_ERR_IO;
        }
    }
    if (fflush(f) != 0 || fsync(fileno(f)) != 0) {
        fclose(f);
        unlink(tmp);
        return XENUS_ANDROID_ERR_IO;
    }
    if (fclose(f) != 0) {
        unlink(tmp);
        return XENUS_ANDROID_ERR_IO;
    }
    if (rename(tmp, android_store_path) != 0) {
        unlink(tmp);
        return XENUS_ANDROID_ERR_IO;
    }
    return XENUS_ANDROID_OK;
}

/* ---------------------------------------------------------- detection -- */

static int path_is_dir(const char *path)
{
    struct stat st;

    return path && lstat(path, &st) == 0 && S_ISDIR(st.st_mode) &&
           !S_ISLNK(st.st_mode);
}

static int path_exists(const char *path)
{
    struct stat st;

    return path && lstat(path, &st) == 0;
}

static int valid_helper(const char *path)
{
    struct stat st;

    if (!path || lstat(path, &st) != 0)
        return 0;
    if (!S_ISREG(st.st_mode))
        return 0;
    if (st.st_uid != 0 && st.st_uid != geteuid())
        return 0;
    if ((st.st_mode & 0022) != 0)
        return 0;
    if (access(path, X_OK) != 0)
        return 0;
    return 1;
}

static void add_candidate(const char *dir,
                          char candidates[][XENUS_ANDROID_PATH_MAX],
                          int *count, int max)
{
    int i;

    if (!dir || !*dir || *count >= max)
        return;
    if (strlen(dir) >= XENUS_ANDROID_PATH_MAX)
        return;
    for (i = 0; i < *count; i++)
        if (strcmp(candidates[i], dir) == 0)
            return;
    snprintf(candidates[*count], XENUS_ANDROID_PATH_MAX, "%s", dir);
    (*count)++;
}

static void add_path_candidates(char candidates[][XENUS_ANDROID_PATH_MAX],
                                int *count, int max)
{
    const char *path = getenv("PATH");

    while (path && *path && *count < max) {
        const char *end = strchr(path, ':');
        size_t len = end ? (size_t)(end - path) : strlen(path);
        char dir[XENUS_ANDROID_PATH_MAX];

        if (len > 0 && len < sizeof(dir)) {
            memcpy(dir, path, len);
            dir[len] = '\0';
            add_candidate(dir, candidates, count, max);
        }
        if (!end)
            break;
        path = end + 1;
    }
}

static int detect_android(void)
{
    return path_exists("/system/build.prop") ||
           path_exists("/system/bin/app_process64") ||
           path_exists("/system/bin/app_process32");
}

static int detect_termux(void)
{
    const char *v = getenv("TERMUX_VERSION");
    const char *prefix = getenv("PREFIX");
    const char *path = getenv("PATH");

    if (v && *v)
        return 1;
    if (prefix && strstr(prefix, "com.termux"))
        return 1;
    if (path_is_dir("/data/data/com.termux/files/usr/bin"))
        return 1;
    if (path && strstr(path, "com.termux"))
        return 1;
    return 0;
}

static int detect_proot(void)
{
    const char *tmp = getenv("PROOT_TMP_DIR");
    const char *l2s = getenv("PROOT_L2S_DIR");
    const char *container = getenv("container");
    FILE *f;
    char buf[512];

    if ((tmp && *tmp) || (l2s && *l2s))
        return 1;
    if (container && strstr(container, "proot"))
        return 1;
    f = fopen("/proc/version", "r");
    if (!f)
        return 0;
    if (fgets(buf, sizeof(buf), f) &&
        (strstr(buf, "PRoot") || strstr(buf, "proot"))) {
        fclose(f);
        return 1;
    }
    fclose(f);
    return 0;
}

static int detect_api_app(void)
{
    if (path_is_dir("/data/data/com.termux.api") ||
        path_is_dir("/data/user/0/com.termux.api") ||
        path_is_dir("/data/user_de/0/com.termux.api"))
        return 1;
    return 2;                       /* not visible from this namespace */
}

int xenus_android_refresh_detection(void)
{
    char candidates[24][XENUS_ANDROID_PATH_MAX];
    int ncand = 0, i, s, installed = 0;
    const char *env;
    char prefix_dir[XENUS_ANDROID_PATH_MAX];

    memset(&android_env, 0, sizeof(android_env));
    for (i = 0; i < XENUS_ANDROID_SVC_COUNT; i++)
        helper_paths[i][0] = '\0';

    android_env.android = detect_android();
    android_env.termux = detect_termux();
    android_env.proot = detect_proot();
    android_env.api_app = detect_api_app();

    env = getenv("XENUS_TERMUX_API_BIN");
    if (env && *env) {
        /* Explicit override is authoritative: do not fall back to other
         * locations when the caller pins the helper directory. */
        add_candidate(env, candidates, &ncand, 24);
    } else {
        env = getenv("TERMUX_PREFIX");
        if (env && *env) {
            int n = snprintf(prefix_dir, sizeof(prefix_dir), "%s/bin", env);

            if (n > 0 && (size_t)n < sizeof(prefix_dir))
                add_candidate(prefix_dir, candidates, &ncand, 24);
        }
        env = getenv("PREFIX");
        if (env && *env) {
            int n = snprintf(prefix_dir, sizeof(prefix_dir), "%s/bin", env);

            if (n > 0 && (size_t)n < sizeof(prefix_dir))
                add_candidate(prefix_dir, candidates, &ncand, 24);
        }
        add_candidate("/data/data/com.termux/files/usr/bin", candidates,
                      &ncand, 24);
        env = getenv("HOME");
        if (env && *env) {
            int n = snprintf(prefix_dir, sizeof(prefix_dir), "%s/bin", env);

            if (n > 0 && (size_t)n < sizeof(prefix_dir))
                add_candidate(prefix_dir, candidates, &ncand, 24);
        }
        add_path_candidates(candidates, &ncand, 24);
        add_candidate("/usr/local/bin", candidates, &ncand, 24);
        add_candidate("/usr/bin", candidates, &ncand, 24);
        add_candidate("/bin", candidates, &ncand, 24);
    }

    for (s = 0; s < XENUS_ANDROID_SVC_COUNT; s++) {
        for (i = 0; i < ncand; i++) {
            char path[XENUS_ANDROID_PATH_MAX];
            int n = snprintf(path, sizeof(path), "%s/%s", candidates[i],
                             svc_defs[s].helper);

            if (n <= 0 || (size_t)n >= sizeof(path))
                continue;
            if (valid_helper(path)) {
                copy_str(helper_paths[s], sizeof(helper_paths[s]), path);
                if (!android_env.helper_found) {
                    copy_str(android_env.helper_dir,
                             sizeof(android_env.helper_dir), candidates[i]);
                    android_env.helper_found = 1;
                }
                installed++;
                break;
            }
        }
    }
    android_env.installed_services = installed;
    if (!android_env.helper_found) {
        if (android_env.proot || android_env.termux)
            copy_str(android_env.helper_error,
                     sizeof(android_env.helper_error),
                     "Termux:API helpers are not reachable from this PRoot root");
        else
            copy_str(android_env.helper_error,
                     sizeof(android_env.helper_error),
                     "Termux:API helpers not installed or not in the search path");
    }
    return XENUS_ANDROID_OK;
}

/* ---------------------------------------------------------- JSON utils -- */

static const char *json_ws(const char *p)
{
    while (*p == ' ' || *p == '\t' || *p == '\n' || *p == '\r')
        p++;
    return p;
}

static int json_hex(char c)
{
    return (c >= '0' && c <= '9') || (c >= 'a' && c <= 'f') ||
           (c >= 'A' && c <= 'F');
}

static const char *json_string(const char *p)
{
    if (*p != '"')
        return NULL;
    p++;
    while (*p) {
        if ((unsigned char)*p < 0x20)
            return NULL;
        if (*p == '\\') {
            p++;
            switch (*p) {
            case '"': case '\\': case '/': case 'b': case 'f':
            case 'n': case 'r': case 't':
                p++;
                break;
            case 'u':
                if (!json_hex(p[1]) || !json_hex(p[2]) ||
                    !json_hex(p[3]) || !json_hex(p[4]))
                    return NULL;
                p += 5;
                break;
            default:
                return NULL;
            }
            continue;
        }
        if (*p == '"')
            return p + 1;
        p++;
    }
    return NULL;
}

static const char *json_value(const char *p, int depth)
{
    if (depth > 32)
        return NULL;
    p = json_ws(p);
    if (*p == '"')
        return json_string(p);
    if (*p == '{') {
        p = json_ws(p + 1);
        if (*p == '}')
            return p + 1;
        for (;;) {
            p = json_string(p);
            if (!p)
                return NULL;
            p = json_ws(p);
            if (*p != ':')
                return NULL;
            p = json_value(p + 1, depth + 1);
            if (!p)
                return NULL;
            p = json_ws(p);
            if (*p == ',') {
                p = json_ws(p + 1);
                continue;
            }
            if (*p == '}')
                return p + 1;
            return NULL;
        }
    }
    if (*p == '[') {
        p = json_ws(p + 1);
        if (*p == ']')
            return p + 1;
        for (;;) {
            p = json_value(p, depth + 1);
            if (!p)
                return NULL;
            p = json_ws(p);
            if (*p == ',') {
                p = json_ws(p + 1);
                continue;
            }
            if (*p == ']')
                return p + 1;
            return NULL;
        }
    }
    if (strncmp(p, "true", 4) == 0)
        return p + 4;
    if (strncmp(p, "false", 5) == 0)
        return p + 5;
    if (strncmp(p, "null", 4) == 0)
        return p + 4;
    if (*p == '-' || (*p >= '0' && *p <= '9')) {
        if (*p == '-')
            p++;
        if (!(*p >= '0' && *p <= '9'))
            return NULL;
        while (*p >= '0' && *p <= '9')
            p++;
        if (*p == '.') {
            p++;
            if (!(*p >= '0' && *p <= '9'))
                return NULL;
            while (*p >= '0' && *p <= '9')
                p++;
        }
        if (*p == 'e' || *p == 'E') {
            p++;
            if (*p == '+' || *p == '-')
                p++;
            if (!(*p >= '0' && *p <= '9'))
                return NULL;
            while (*p >= '0' && *p <= '9')
                p++;
        }
        return p;
    }
    return NULL;
}

static int json_is_valid(const char *text, const char **end_out)
{
    const char *p;

    if (!text)
        return 0;
    p = json_value(text, 0);
    if (!p)
        return 0;
    p = json_ws(p);
    if (end_out)
        *end_out = p;
    return *p == '\0';
}

/* Find a top-level object key "error" with a non-empty, non-null value. */
static int json_has_error(const char *text)
{
    const char *p = json_ws(text);

    if (*p != '{')
        return 0;
    p = json_ws(p + 1);
    while (*p && *p != '}') {
        const char *key_start, *key_end, *val;
        char key[32];
        size_t klen;

        if (*p != '"')
            break;
        key_start = p + 1;
        key_end = json_string(p);
        if (!key_end)
            break;
        klen = (size_t)(key_end - key_start - 1);
        if (klen < sizeof(key)) {
            memcpy(key, key_start, klen);
            key[klen] = '\0';
        } else {
            key[0] = '\0';
        }
        p = json_ws(key_end);
        if (*p != ':')
            break;
        val = json_ws(p + 1);
        if (strcmp(key, "error") == 0) {
            if (!(strncmp(val, "null", 4) == 0 ||
                  (val[0] == '"' && val[1] == '"')))
                return 1;
        }
        p = json_value(val, 1);
        if (!p)
            break;
        p = json_ws(p);
        if (*p == ',')
            p = json_ws(p + 1);
        else
            break;
    }
    return 0;
}

static int json_key_pos(const char *text, const char *key, const char **at)
{
    char pat[64];
    const char *p;

    snprintf(pat, sizeof(pat), "\"%s\"", key);
    p = text;
    while ((p = strstr(p, pat)) != NULL) {
        const char *q = json_ws(p + strlen(pat));

        if (*q == ':') {
            if (at)
                *at = json_ws(q + 1);
            return 1;
        }
        p++;
    }
    return 0;
}

static int json_get_int(const char *text, const char *key, int *out)
{
    const char *p;
    char *end;
    long v;

    if (!json_key_pos(text, key, &p))
        return 0;
    if (strncmp(p, "null", 4) == 0)
        return 0;
    errno = 0;
    v = strtol(p, &end, 10);
    if (errno != 0 || end == p)
        return 0;
    *out = (int)v;
    return 1;
}

static int json_get_string(const char *text, const char *key, char *out,
                           size_t size)
{
    const char *p, *e;
    size_t n;

    if (!out || size == 0)
        return 0;
    out[0] = '\0';
    if (!json_key_pos(text, key, &p) || *p != '"')
        return 0;
    e = json_string(p);
    if (!e)
        return 0;
    n = (size_t)(e - p - 2);
    if (n >= size)
        n = size - 1;
    memcpy(out, p + 1, n);
    out[n] = '\0';
    return 1;
}

/* --------------------------------------------------- text classifiers -- */

static int contains_ci(const char *hay, const char *needle)
{
    size_t nlen;

    if (!hay || !needle || !*needle)
        return 0;
    nlen = strlen(needle);
    for (; *hay; hay++) {
        size_t i;

        for (i = 0; i < nlen; i++) {
            if (!hay[i] ||
                tolower((unsigned char)hay[i]) !=
                    tolower((unsigned char)needle[i]))
                break;
        }
        if (i == nlen)
            return 1;
    }
    return 0;
}

static int text_is_permission_error(const char *text)
{
    return contains_ci(text, "permission denied") ||
           contains_ci(text, "not granted") ||
           contains_ci(text, "securityexception") ||
           contains_ci(text, "requires permission") ||
           contains_ci(text, "no permission") ||
           (contains_ci(text, "permission") && contains_ci(text, "denied"));
}

static int text_is_error_stderr(const char *text)
{
    if (!text || !*text)
        return 0;
    return text_is_permission_error(text) ||
           contains_ci(text, "error") ||
           contains_ci(text, "failed") ||
           contains_ci(text, "exception") ||
           contains_ci(text, "denied");
}

/* ----------------------------------------------------- validation/build -- */

static int safe_abs_path(const char *path)
{
    size_t len, i;

    if (!path || path[0] != '/')
        return 0;
    len = strnlen(path, XENUS_ANDROID_PATH_MAX);
    if (len == 0 || len >= XENUS_ANDROID_PATH_MAX)
        return 0;
    for (i = 0; i < len; i++) {
        unsigned char c = (unsigned char)path[i];

        if (c < 0x20 || c == 0x7f)
            return 0;
    }
    if (strstr(path, "/../") ||
        (len >= 3 && strcmp(path + len - 3, "/..") == 0))
        return 0;
    return 1;
}

static int safe_text(const char *text, size_t max, int required, int multiline)
{
    size_t len, i;

    if (!text)
        return 0;
    len = strnlen(text, max);
    if (len == max)
        return 0;
    if (required && len == 0)
        return 0;
    for (i = 0; i < len; i++) {
        unsigned char c = (unsigned char)text[i];

        if (c == '\n' || c == '\t') {
            if (!multiline)
                return 0;
            continue;
        }
        if (c < 0x20 || c == 0x7f)
            return 0;
    }
    return 1;
}

static int safe_token(const char *s, size_t max)
{
    size_t len, i;

    if (!s)
        return 0;
    len = strnlen(s, max);
    if (len == 0 || len == max || s[0] == '-')
        return 0;
    for (i = 0; i < len; i++) {
        unsigned char c = (unsigned char)s[i];

        if (!(isalnum(c) || c == '_' || c == '-'))
            return 0;
    }
    return 1;
}

static int req_add_arg(android_request_t *r, const char *arg)
{
    char *copy;

    if (r->argc >= ANDROID_MAX_ARGS)
        return -1;
    copy = dup_str(arg);
    if (!copy)
        return -1;
    r->argv[r->argc++] = copy;
    r->argv[r->argc] = NULL;
    return 0;
}

static int req_add_int(android_request_t *r, const char *prefix, int value)
{
    char buf[48];

    if (prefix)
        snprintf(buf, sizeof(buf), "%s%d", prefix, value);
    else
        snprintf(buf, sizeof(buf), "%d", value);
    return req_add_arg(r, buf);
}

/* Returns 0 on success; fills err on invalid arguments. */
static int build_command(android_request_t *r, char *err, size_t err_size)
{
    const android_service_def_t *d = def_for(r->service);
    const xenus_android_params_t *p = &r->params;
    const char *helper;
    int action;

    if (!d)
        return -1;
    helper = r->helper_path[0] ? r->helper_path : d->helper;
    action = p->action;
    if (req_add_arg(r, helper) != 0) {
        copy_str(err, err_size, "out of memory");
        return -1;
    }

    switch (r->service) {
    case XENUS_ANDROID_SVC_BATTERY:
    case XENUS_ANDROID_SVC_WIFI_INFO:
    case XENUS_ANDROID_SVC_WIFI_SCAN:
    case XENUS_ANDROID_SVC_LOCATION:
    case XENUS_ANDROID_SVC_CAMERA_INFO:
    case XENUS_ANDROID_SVC_CLIPBOARD_READ:
    case XENUS_ANDROID_SVC_TELEPHONY_INFO:
        break;
    case XENUS_ANDROID_SVC_AUDIO_VOLUME:
        if (action == XENUS_ANDROID_ACT_DEFAULT ||
            action == XENUS_ANDROID_ACT_GET)
            break;
        if (action != XENUS_ANDROID_ACT_SET) {
            copy_str(err, err_size, "invalid audio volume action");
            return -1;
        }
        if (!safe_token(p->subtype, sizeof(p->subtype))) {
            copy_str(err, err_size, "invalid audio stream");
            return -1;
        }
        if (p->value < 0 || p->value > 1000) {
            copy_str(err, err_size, "audio level out of range");
            return -1;
        }
        if (req_add_arg(r, p->subtype) != 0 ||
            req_add_int(r, NULL, p->value) != 0) {
            copy_str(err, err_size, "out of memory");
            return -1;
        }
        break;
    case XENUS_ANDROID_SVC_AUDIO_PLAYER:
        if (action == XENUS_ANDROID_ACT_DEFAULT ||
            action == XENUS_ANDROID_ACT_PLAY) {
            if (!safe_abs_path(p->path)) {
                copy_str(err, err_size, "absolute audio path required");
                return -1;
            }
            if (req_add_arg(r, "play") != 0 ||
                req_add_arg(r, p->path) != 0) {
                copy_str(err, err_size, "out of memory");
                return -1;
            }
        } else if (action == XENUS_ANDROID_ACT_PAUSE) {
            if (req_add_arg(r, "pause") != 0)
                return -1;
        } else if (action == XENUS_ANDROID_ACT_STOP) {
            if (req_add_arg(r, "stop") != 0)
                return -1;
        } else if (action == XENUS_ANDROID_ACT_INFO) {
            if (req_add_arg(r, "info") != 0)
                return -1;
        } else {
            copy_str(err, err_size, "invalid media player action");
            return -1;
        }
        break;
    case XENUS_ANDROID_SVC_MICROPHONE:
        if (action == XENUS_ANDROID_ACT_DEFAULT ||
            action == XENUS_ANDROID_ACT_START) {
            if (!safe_abs_path(p->path)) {
                copy_str(err, err_size, "absolute recording path required");
                return -1;
            }
            if (p->value < 0 || p->value > 3600) {
                copy_str(err, err_size, "recording limit out of range");
                return -1;
            }
            if (req_add_arg(r, "-f") != 0 ||
                req_add_arg(r, p->path) != 0) {
                copy_str(err, err_size, "out of memory");
                return -1;
            }
            if (p->value > 0 &&
                (req_add_arg(r, "-l") != 0 ||
                 req_add_int(r, NULL, p->value) != 0)) {
                copy_str(err, err_size, "out of memory");
                return -1;
            }
        } else if (action == XENUS_ANDROID_ACT_STOP) {
            if (req_add_arg(r, "-q") != 0)
                return -1;
        } else if (action == XENUS_ANDROID_ACT_INFO) {
            if (req_add_arg(r, "-i") != 0)
                return -1;
        } else {
            copy_str(err, err_size, "invalid microphone action");
            return -1;
        }
        break;
    case XENUS_ANDROID_SVC_NOTIFICATION:
        if (!safe_text(p->text, sizeof(p->text), 1, 0)) {
            copy_str(err, err_size, "notification title required");
            return -1;
        }
        if (!safe_text(p->body, sizeof(p->body), 0, 1)) {
            copy_str(err, err_size, "invalid notification body");
            return -1;
        }
        if (p->value < 0 || p->value > 1000000) {
            copy_str(err, err_size, "notification id out of range");
            return -1;
        }
        if (req_add_arg(r, "--title") != 0 ||
            req_add_arg(r, p->text) != 0 ||
            req_add_arg(r, "--content") != 0 ||
            req_add_arg(r, p->body[0] ? p->body : " ") != 0) {
            copy_str(err, err_size, "out of memory");
            return -1;
        }
        if (p->value > 0 &&
            (req_add_arg(r, "--id") != 0 ||
             req_add_int(r, NULL, p->value) != 0)) {
            copy_str(err, err_size, "out of memory");
            return -1;
        }
        break;
    case XENUS_ANDROID_SVC_VIBRATE:
        if (p->value < 0 || p->value > 10000) {
            copy_str(err, err_size, "vibration duration out of range");
            return -1;
        }
        if (p->value > 0 &&
            (req_add_arg(r, "-d") != 0 ||
             req_add_int(r, NULL, p->value) != 0)) {
            copy_str(err, err_size, "out of memory");
            return -1;
        }
        break;
    case XENUS_ANDROID_SVC_CAMERA_PHOTO:
        if (p->value < 0 || p->value > 64) {
            copy_str(err, err_size, "camera id out of range");
            return -1;
        }
        if (!safe_abs_path(p->path)) {
            copy_str(err, err_size, "absolute photo path required");
            return -1;
        }
        if (req_add_arg(r, "-c") != 0 ||
            req_add_int(r, NULL, p->value) != 0 ||
            req_add_arg(r, p->path) != 0) {
            copy_str(err, err_size, "out of memory");
            return -1;
        }
        break;
    case XENUS_ANDROID_SVC_SENSORS:
        if (action == XENUS_ANDROID_ACT_DEFAULT ||
            action == XENUS_ANDROID_ACT_LIST) {
            if (req_add_arg(r, "-l") != 0)
                return -1;
        } else if (action == XENUS_ANDROID_ACT_READ) {
            int count = p->value;

            if (!safe_text(p->text, sizeof(p->text), 1, 0) ||
                p->text[0] == '-') {
                copy_str(err, err_size, "sensor name required");
                return -1;
            }
            if (count < 1 || count > 100)
                count = 1;
            if (req_add_arg(r, "-s") != 0 ||
                req_add_arg(r, p->text) != 0 ||
                req_add_arg(r, "-n") != 0 ||
                req_add_int(r, NULL, count) != 0) {
                copy_str(err, err_size, "out of memory");
                return -1;
            }
        } else {
            copy_str(err, err_size, "invalid sensor action");
            return -1;
        }
        break;
    case XENUS_ANDROID_SVC_CLIPBOARD_WRITE:
        if (!safe_text(p->text, sizeof(p->text), 1, 1)) {
            copy_str(err, err_size, "clipboard text required");
            return -1;
        }
        if (req_add_arg(r, p->text) != 0) {
            copy_str(err, err_size, "out of memory");
            return -1;
        }
        break;
    case XENUS_ANDROID_SVC_TOAST:
    case XENUS_ANDROID_SVC_TTS:
        if (!safe_text(p->text, sizeof(p->text), 1, 0)) {
            copy_str(err, err_size, "text required");
            return -1;
        }
        if (req_add_arg(r, p->text) != 0) {
            copy_str(err, err_size, "out of memory");
            return -1;
        }
        break;
    case XENUS_ANDROID_SVC_TORCH:
        if (action == XENUS_ANDROID_ACT_ON) {
            if (req_add_arg(r, "on") != 0)
                return -1;
        } else if (action == XENUS_ANDROID_ACT_OFF) {
            if (req_add_arg(r, "off") != 0)
                return -1;
        } else {
            copy_str(err, err_size, "torch action must be on or off");
            return -1;
        }
        break;
    case XENUS_ANDROID_SVC_BRIGHTNESS:
        if (p->value < 0 || p->value > 255) {
            copy_str(err, err_size, "brightness out of range");
            return -1;
        }
        if (req_add_int(r, NULL, p->value) != 0) {
            copy_str(err, err_size, "out of memory");
            return -1;
        }
        break;
    default:
        copy_str(err, err_size, "unknown service");
        return -1;
    }
    return 0;
}

static int service_expects_json(int service, int action)
{
    const android_service_def_t *d = def_for(service);

    if (!d || !d->json)
        return 0;
    if (service == XENUS_ANDROID_SVC_AUDIO_VOLUME &&
        action == XENUS_ANDROID_ACT_SET)
        return 0;
    return 1;
}

/* -------------------------------------------------------- child setup -- */

static void set_child_environment(const char *helper_path)
{
    char dir[XENUS_ANDROID_PATH_MAX];
    char prefix[XENUS_ANDROID_PATH_MAX];
    char pathbuf[2048];
    const char *slash, *oldpath;

    copy_str(dir, sizeof(dir), helper_path);
    slash = strrchr(dir, '/');
    if (!slash)
        return;
    dir[slash - dir] = '\0';
    snprintf(prefix, sizeof(prefix), "%s", dir);
    if (strlen(prefix) > 4 &&
        strcmp(prefix + strlen(prefix) - 4, "/bin") == 0)
        prefix[strlen(prefix) - 4] = '\0';
    else
        prefix[0] = '\0';
    if (prefix[0])
        setenv("PREFIX", prefix, 1);

    oldpath = getenv("PATH");
    if (oldpath && *oldpath)
        snprintf(pathbuf, sizeof(pathbuf), "%s:/system/bin:%s", dir,
                 oldpath);
    else
        snprintf(pathbuf, sizeof(pathbuf), "%s:/system/bin:/usr/bin:/bin",
                 dir);
    setenv("PATH", pathbuf, 1);
    if (access("/system/bin", X_OK) == 0)
        setenv("ANDROID_ROOT", "/system", 1);
    setenv("TERMUX_API_XENUS_BRIDGE", "direct-exec", 1);
}

static void close_fds_from(int minfd, int keep)
{
    long maxfd = sysconf(_SC_OPEN_MAX);
    int fd;

    if (maxfd < 3 || maxfd > 4096)
        maxfd = 1024;
    for (fd = minfd; fd < (int)maxfd; fd++) {
        if (fd == keep)
            continue;
        close(fd);
    }
}

static void run_child_wrapper(android_request_t *r, int out_w, int err_w,
                              int status_w)
{
    pid_t worker;
    int status = 1;
    int st;

    signal(SIGCHLD, SIG_DFL);
    signal(SIGPIPE, SIG_DFL);
    setpgid(0, 0);

    worker = fork();
    if (worker < 0) {
        int code = -1;
        ssize_t wr = write(status_w, &code, sizeof(code));
        (void)wr;
        close(status_w);
        _exit(1);
    }
    if (worker == 0) {
        char msg[512];
        int n;

        /* Worker: wire stdout/stderr, keep 0..2, drop inherited fds. */
        if (dup2(out_w, STDOUT_FILENO) < 0 ||
            dup2(err_w, STDERR_FILENO) < 0)
            _exit(126);
        close_fds_from(3, -1);
        set_child_environment(r->helper_path);
        execv(r->helper_path, r->argv);
        n = snprintf(msg, sizeof(msg), "%s: %s\n", r->helper_path,
                     strerror(errno));
        if (n > 0) {
            size_t len = (size_t)n < sizeof(msg) ? (size_t)n : sizeof(msg) - 1;
            ssize_t wr = write(STDERR_FILENO, msg, len);
            (void)wr;
        }
        _exit(127);
    }

    /* Wrapper: drop inherited descriptors (keep status pipe), wait for the
     * worker, publish its exit code.  XENUS ignores SIGCHLD, so the wrapper
     * itself is auto-reaped by the kernel. */
    close_fds_from(0, status_w);
    while (waitpid(worker, &st, 0) < 0) {
        if (errno != EINTR) {
            status = -1;
            break;
        }
    }
    if (status != -1) {
        if (WIFEXITED(st))
            status = WEXITSTATUS(st);
        else if (WIFSIGNALED(st))
            status = 128 + WTERMSIG(st);
        else
            status = 1;
    }
    {
        ssize_t wr = write(status_w, &status, sizeof(status));
        (void)wr;
    }
    close(status_w);
    _exit(0);
}

/* ----------------------------------------------------- request plumbing -- */

static void request_free_argv(android_request_t *r)
{
    int i;

    for (i = 0; i < r->argc && i <= ANDROID_MAX_ARGS; i++) {
        free(r->argv[i]);
        r->argv[i] = NULL;
    }
    r->argc = 0;
}

static void close_request_fds(android_request_t *r)
{
    if (r->out_fd >= 0) {
        close(r->out_fd);
        r->out_fd = -1;
    }
    if (r->err_fd >= 0) {
        close(r->err_fd);
        r->err_fd = -1;
    }
    if (r->status_fd >= 0) {
        close(r->status_fd);
        r->status_fd = -1;
    }
}

static void request_reset(android_request_t *r)
{
    request_free_argv(r);
    close_request_fds(r);
    free(r->out);
    free(r->err);
    memset(r, 0, sizeof(*r));
    r->out_fd = r->err_fd = r->status_fd = -1;
    r->exit_code = -1;
}

static void kill_request(android_request_t *r)
{
    if (r->pid > 0) {
        if (kill(-r->pid, SIGKILL) != 0)
            (void)kill(r->pid, SIGKILL);
        r->pid = 0;
    }
}

static void record_service_result(android_request_t *r,
                                  const xenus_android_result_t *res)
{
    int svc = r->service;

    if (svc < 0 || svc >= XENUS_ANDROID_SVC_COUNT)
        return;
    service_last_status[svc] = res->status;
    if (res->status == XENUS_ANDROID_RESULT_SUCCESS) {
        service_success[svc]++;
    } else {
        service_failure[svc]++;
        copy_str(service_last_error[svc], sizeof(service_last_error[svc]),
                 res->error[0] ? res->error : "request failed");
    }
}

static void complete_request(android_request_t *r, int status, int exit_code,
                             const char *error)
{
    xenus_android_result_t *res = &r->result;

    memset(res, 0, sizeof(*res));
    res->status = status;
    res->service = r->service;
    res->exit_code = exit_code;
    res->duration_ms = (uint64_t)(now_ms() - r->created_ms);
    res->android_permission = (r->service >= 0 &&
                               r->service < XENUS_ANDROID_SVC_COUNT)
        ? service_perm_state[r->service] : XENUS_ANDROID_PERM_UNKNOWN;
    copy_str(res->error, sizeof(res->error), error);
    record_service_result(r, res);
    r->state = RQ_FINAL;
    r->dispatch_final = 1;
}

static void evaluate_request(android_request_t *r)
{
    const android_service_def_t *d = def_for(r->service);
    xenus_android_result_t *res = &r->result;
    const char *trimmed;
    int status = XENUS_ANDROID_RESULT_FAILED;
    char err[XENUS_ANDROID_ERROR_MAX] = "";
    int exit_code = r->exit_code;
    int perm = XENUS_ANDROID_PERM_UNKNOWN;

    memset(res, 0, sizeof(*res));
    res->service = r->service;
    res->exit_code = exit_code;

    trimmed = r->out ? r->out : "";
    while (*trimmed == ' ' || *trimmed == '\t' || *trimmed == '\n' ||
           *trimmed == '\r')
        trimmed++;

    if (exit_code == 0) {
        if (r->out_trunc) {
            copy_str(err, sizeof(err), "response exceeded output limit");
        } else if (r->err && text_is_error_stderr(r->err)) {
            copy_str(err, sizeof(err), r->err);
            if (text_is_permission_error(r->err))
                perm = XENUS_ANDROID_PERM_DENIED;
        } else if (service_expects_json(r->service, r->params.action)) {
            if (!*trimmed) {
                copy_str(err, sizeof(err), "empty JSON response");
            } else if (!json_is_valid(trimmed, NULL)) {
                copy_str(err, sizeof(err), "invalid JSON response");
            } else if (json_has_error(trimmed)) {
                copy_str(err, sizeof(err), trimmed);
                if (text_is_permission_error(trimmed))
                    perm = XENUS_ANDROID_PERM_DENIED;
            } else {
                status = XENUS_ANDROID_RESULT_SUCCESS;
            }
        } else {
            if (*trimmed == '{' && json_is_valid(trimmed, NULL) &&
                json_has_error(trimmed)) {
                copy_str(err, sizeof(err), trimmed);
                if (text_is_permission_error(trimmed))
                    perm = XENUS_ANDROID_PERM_DENIED;
            } else {
                status = XENUS_ANDROID_RESULT_SUCCESS;
            }
        }
    } else {
        if (exit_code < 0)
            copy_str(err, sizeof(err), "helper did not report an exit status");
        else if (r->err && *r->err)
            copy_str(err, sizeof(err), r->err);
        else if (*trimmed)
            copy_str(err, sizeof(err), trimmed);
        else
            snprintf(err, sizeof(err), "helper exited with status %d",
                     exit_code);
        if (text_is_permission_error(err) ||
            (r->err && text_is_permission_error(r->err)) ||
            text_is_permission_error(trimmed))
            perm = XENUS_ANDROID_PERM_DENIED;
    }

    res->status = status;
    if (r->out)
        snprintf(res->output, sizeof(res->output), "%s", r->out);
    if (err[0])
        snprintf(res->error, sizeof(res->error), "%s", err);
    res->duration_ms = (uint64_t)(now_ms() - r->created_ms);

    if (d && d->permission[0]) {
        if (status == XENUS_ANDROID_RESULT_SUCCESS)
            perm = XENUS_ANDROID_PERM_GRANTED;
        else if (perm != XENUS_ANDROID_PERM_DENIED)
            perm = service_perm_state[r->service];
        service_perm_state[r->service] = perm;
    }
    res->android_permission = perm;

    if (status == XENUS_ANDROID_RESULT_SUCCESS) {
        if (r->service == XENUS_ANDROID_SVC_BATTERY) {
            int v;
            char s[32];

            if (json_get_int(trimmed, "percentage", &v)) {
                if (v < 0) v = 0;
                if (v > 100) v = 100;
                res->battery_percent = v;
            }
            if (json_get_string(trimmed, "status", s, sizeof(s))) {
                if (strcasecmp(s, "CHARGING") == 0)
                    res->battery_status = 1;
                else if (strcasecmp(s, "DISCHARGING") == 0)
                    res->battery_status = 2;
                else if (strcasecmp(s, "FULL") == 0)
                    res->battery_status = 3;
                else if (strcasecmp(s, "NOT_CHARGING") == 0)
                    res->battery_status = 4;
            }
            if (json_get_string(trimmed, "plugged", s, sizeof(s))) {
                if (strcasecmp(s, "UNPLUGGED") != 0 &&
                    strcasecmp(s, "PLUGGED_UNKNOWN") != 0)
                    res->battery_plugged = 1;
            }
        } else if (r->service == XENUS_ANDROID_SVC_AUDIO_VOLUME &&
                   r->params.action != XENUS_ANDROID_ACT_SET) {
            const char *region = trimmed;
            const char *music = strstr(trimmed, "\"stream\":\"music\"");
            int vol = 0, max = 0, muted = 0;

            if (music)
                region = music;
            if (json_get_int(region, "volume", &vol) &&
                json_get_int(region, "max_volume", &max) && max > 0) {
                int pct = vol * 100 / max;

                if (pct < 0) pct = 0;
                if (pct > 100) pct = 100;
                res->volume_percent = pct;
            }
            if (json_get_int(region, "muted", &muted) ||
                json_get_int(region, "mute", &muted))
                res->volume_muted = muted ? 1 : 0;
        }
        if (r->service == XENUS_ANDROID_SVC_BATTERY ||
            r->service == XENUS_ANDROID_SVC_AUDIO_VOLUME ||
            r->service == XENUS_ANDROID_SVC_CAMERA_INFO ||
            r->service == XENUS_ANDROID_SVC_WIFI_INFO)
            android_env.api_app = 1;   /* real API response proves the app */
    }

    record_service_result(r, res);
    r->state = RQ_FINAL;
    r->dispatch_final = 1;
}

static void start_request_child(android_request_t *r)
{
    int outp[2] = { -1, -1 }, errp[2] = { -1, -1 }, stp[2] = { -1, -1 };
    pid_t pid;
    int flags;

    r->out = calloc(1, XENUS_ANDROID_OUTPUT_MAX + 1);
    r->err = calloc(1, XENUS_ANDROID_ERROR_MAX + 1);
    if (!r->out || !r->err) {
        complete_request(r, XENUS_ANDROID_RESULT_FAILED, -1,
                         "out of memory");
        return;
    }
    if (pipe(outp) != 0 || pipe(errp) != 0 || pipe(stp) != 0) {
        if (outp[0] >= 0) { close(outp[0]); close(outp[1]); }
        if (errp[0] >= 0) { close(errp[0]); close(errp[1]); }
        if (stp[0] >= 0) { close(stp[0]); close(stp[1]); }
        complete_request(r, XENUS_ANDROID_RESULT_FAILED, -1,
                         "cannot create request pipe");
        return;
    }
    pid = fork();
    if (pid < 0) {
        close(outp[0]); close(outp[1]);
        close(errp[0]); close(errp[1]);
        close(stp[0]); close(stp[1]);
        complete_request(r, XENUS_ANDROID_RESULT_FAILED, -1, "fork failed");
        return;
    }
    if (pid == 0) {
        close(outp[0]);
        close(errp[0]);
        close(stp[0]);
        run_child_wrapper(r, outp[1], errp[1], stp[1]);
        _exit(1);
    }
    close(outp[1]);
    close(errp[1]);
    close(stp[1]);
    flags = fcntl(outp[0], F_GETFL, 0);
    if (flags >= 0)
        fcntl(outp[0], F_SETFL, flags | O_NONBLOCK);
    flags = fcntl(errp[0], F_GETFL, 0);
    if (flags >= 0)
        fcntl(errp[0], F_SETFL, flags | O_NONBLOCK);
    flags = fcntl(stp[0], F_GETFL, 0);
    if (flags >= 0)
        fcntl(stp[0], F_SETFL, flags | O_NONBLOCK);
    r->pid = pid;
    r->out_fd = outp[0];
    r->err_fd = errp[0];
    r->status_fd = stp[0];
    r->status_bytes = 0;
    r->state = RQ_RUNNING;
    r->deadline_ms = now_ms() +
        (timeout_override_ms > 0 ? timeout_override_ms :
         (svc_defs[r->service].timeout_ms > 0
              ? svc_defs[r->service].timeout_ms
              : XENUS_ANDROID_DEFAULT_TIMEOUT_MS));
}

/* -------------------------------------------------------------- tick -- */

static void drain_output_fd(android_request_t *r, int *fd, char *buf,
                            size_t cap, size_t *len, int *trunc)
{
    char tmp[1024];

    (void)r;
    if (*fd < 0)
        return;
    for (;;) {
        ssize_t n = read(*fd, tmp, sizeof(tmp));

        if (n > 0) {
            if (*len + (size_t)n <= cap - 1) {
                memcpy(buf + *len, tmp, (size_t)n);
                *len += (size_t)n;
                buf[*len] = '\0';
            } else {
                size_t avail = cap > 0 ? cap - 1 - *len : 0;

                if (avail > 0) {
                    memcpy(buf + *len, tmp, avail);
                    *len += avail;
                    buf[*len] = '\0';
                }
                *trunc = 1;
            }
            continue;
        }
        if (n == 0) {
            close(*fd);
            *fd = -1;
            return;
        }
        if (errno == EINTR)
            continue;
        if (errno == EAGAIN || errno == EWOULDBLOCK)
            return;
        close(*fd);
        *fd = -1;
        return;
    }
}

static void drain_status_fd(android_request_t *r)
{
    if (r->status_fd < 0)
        return;
    for (;;) {
        char tmp[16];
        ssize_t n = read(r->status_fd, tmp, sizeof(tmp));

        if (n > 0) {
            size_t copy;

            if (r->status_bytes < sizeof(r->status_value)) {
                copy = sizeof(r->status_value) - r->status_bytes;
                if (copy > (size_t)n)
                    copy = (size_t)n;
                memcpy((char *)&r->status_value + r->status_bytes, tmp, copy);
            }
            r->status_bytes += (size_t)n;
            continue;
        }
        if (n == 0) {
            close(r->status_fd);
            r->status_fd = -1;
            if (r->status_bytes == sizeof(r->status_value))
                r->exit_code = r->status_value;
            return;
        }
        if (errno == EINTR)
            continue;
        if (errno == EAGAIN || errno == EWOULDBLOCK)
            return;
        close(r->status_fd);
        r->status_fd = -1;
        return;
    }
}

static void dispatch_consent(android_request_t *r)
{
    xenus_android_result_t res;

    memset(&res, 0, sizeof(res));
    res.service = r->service;
    res.status = XENUS_ANDROID_RESULT_CONSENT_REQUIRED;
    res.exit_code = -1;
    res.android_permission = service_perm_state[r->service];
    snprintf(res.error, sizeof(res.error), "%s requires user confirmation",
             svc_defs[r->service].label);
    r->consent_notified = 1;
    if (r->cb)
        r->cb(r->id, r->service, &res, r->user);
    if (event_hook)
        event_hook(r->service, res.status, &res, event_hook_user);
}

static void dispatch_final_request(android_request_t *r)
{
    xenus_android_result_t copy;
    xenus_android_cb_t cb = r->cb;
    void *user = r->user;
    int id = r->id;
    int service = r->service;

    copy = r->result;
    if (r->state == RQ_RUNNING)
        kill_request(r);
    request_free_argv(r);
    close_request_fds(r);
    free(r->out);
    free(r->err);
    memset(r, 0, sizeof(*r));
    r->out_fd = r->err_fd = r->status_fd = -1;
    r->exit_code = -1;
    if (cb)
        cb(id, service, &copy, user);
    if (event_hook)
        event_hook(service, copy.status, &copy, event_hook_user);
}

void xenus_android_tick(void)
{
    int i;
    int64_t now = now_ms();

    if (!android_inited)
        xenus_android_init(NULL);

    for (i = 0; i < XENUS_ANDROID_MAX_REQUESTS; i++) {
        android_request_t *r = &requests[i];

        if (!r->used || r->state == RQ_FREE)
            continue;
        if (r->state == RQ_WAIT_CONSENT) {
            if (!r->consent_notified) {
                dispatch_consent(r);
                if (r->state == RQ_FINAL)
                    continue;
            }
            if (now - r->created_ms > XENUS_ANDROID_CONSENT_TTL_MS) {
                complete_request(r, XENUS_ANDROID_RESULT_CANCELLED, -1,
                                 "confirmation timed out");
            }
            continue;
        }
        if (r->state == RQ_RUNNING) {
            drain_output_fd(r, &r->out_fd, r->out, XENUS_ANDROID_OUTPUT_MAX,
                            &r->out_len, &r->out_trunc);
            drain_output_fd(r, &r->err_fd, r->err, XENUS_ANDROID_ERROR_MAX,
                            &r->err_len, &r->err_trunc);
            drain_status_fd(r);
            if (now >= r->deadline_ms) {
                kill_request(r);
                close_request_fds(r);
                complete_request(r, XENUS_ANDROID_RESULT_TIMEOUT, -1,
                                 "Termux:API request timed out");
                continue;
            }
            if (r->out_fd < 0 && r->err_fd < 0 && r->status_fd < 0) {
                if (r->status_bytes != sizeof(r->status_value))
                    r->exit_code = -1;
                evaluate_request(r);
            }
        }
    }

    for (i = 0; i < XENUS_ANDROID_MAX_REQUESTS; i++) {
        android_request_t *r = &requests[i];

        if (r->used && r->state == RQ_FINAL && r->dispatch_final) {
            r->dispatch_final = 0;
            dispatch_final_request(r);
        }
    }
}

int xenus_android_pollfds(struct pollfd *fds, int max)
{
    int i, n = 0;

    if (!fds || max <= 0)
        return 0;
    for (i = 0; i < XENUS_ANDROID_MAX_REQUESTS && n + ANDROID_MAX_FDS <= max;
         i++) {
        android_request_t *r = &requests[i];

        if (!r->used || r->state != RQ_RUNNING)
            continue;
        if (r->out_fd >= 0) {
            fds[n].fd = r->out_fd;
            fds[n].events = POLLIN;
            fds[n].revents = 0;
            n++;
        }
        if (r->err_fd >= 0) {
            fds[n].fd = r->err_fd;
            fds[n].events = POLLIN;
            fds[n].revents = 0;
            n++;
        }
        if (r->status_fd >= 0) {
            fds[n].fd = r->status_fd;
            fds[n].events = POLLIN;
            fds[n].revents = 0;
            n++;
        }
    }
    return n;
}

int xenus_android_timeout_ms(void)
{
    int i;
    int64_t now = now_ms();
    int64_t best = -1;

    if (!android_inited)
        return -1;
    for (i = 0; i < XENUS_ANDROID_MAX_REQUESTS; i++) {
        android_request_t *r = &requests[i];
        int64_t deadline;

        if (!r->used)
            continue;
        if (r->state == RQ_WAIT_CONSENT)
            deadline = r->created_ms + XENUS_ANDROID_CONSENT_TTL_MS;
        else if (r->state == RQ_RUNNING)
            deadline = r->deadline_ms;
        else
            continue;
        if (best < 0 || deadline < best)
            best = deadline;
    }
    if (best < 0)
        return -1;
    if (best <= now)
        return 0;
    if (best - now > 60000)
        return 60000;
    return (int)(best - now);
}

int xenus_android_pending_count(void)
{
    int i, n = 0;

    for (i = 0; i < XENUS_ANDROID_MAX_REQUESTS; i++)
        if (requests[i].used)
            n++;
    return n;
}

/* ---------------------------------------------------------- public API -- */

int xenus_android_init(const char *dir)
{
    char resolved[XENUS_ANDROID_PATH_MAX];

    if (android_inited)
        return XENUS_ANDROID_OK;
    memset(&android_env, 0, sizeof(android_env));
    android_store_dir[0] = '\0';
    android_store_path[0] = '\0';
    if (resolve_store_dir(dir, resolved, sizeof(resolved)) == 0) {
        if (ensure_dir(resolved) == 0) {
            copy_str(android_store_dir, sizeof(android_store_dir), resolved);
            snprintf(android_store_path, sizeof(android_store_path),
                     "%s/%s", resolved, ANDROID_STORE_FILE);
        }
    }
    load_policies();
    xenus_android_refresh_detection();
    android_inited = 1;
    return XENUS_ANDROID_OK;
}

void xenus_android_shutdown(void)
{
    int i;

    for (i = 0; i < XENUS_ANDROID_MAX_REQUESTS; i++) {
        android_request_t *r = &requests[i];

        if (!r->used)
            continue;
        if (r->state == RQ_RUNNING)
            kill_request(r);
        request_reset(r);
    }
    android_inited = 0;
}

const char *xenus_android_dir(void)
{
    return android_store_dir;
}

const xenus_android_env_t *xenus_android_env(void)
{
    if (!android_inited)
        xenus_android_init(NULL);
    return &android_env;
}

int xenus_android_service_count(void)
{
    return XENUS_ANDROID_SVC_COUNT;
}

int xenus_android_service_get(int service, xenus_android_service_info_t *out)
{
    const android_service_def_t *d = def_for(service);

    if (!out || !d)
        return XENUS_ANDROID_ERR_ARG;
    if (!android_inited)
        xenus_android_init(NULL);
    memset(out, 0, sizeof(*out));
    out->service = service;
    out->id = d->id;
    out->label = d->label;
    out->helper = d->helper;
    out->android_permission = d->permission;
    out->sensitive = d->sensitive;
    out->available = helper_paths[service][0] != '\0';
    out->policy = service_policy[service];
    out->android_permission_state = service_perm_state[service];
    out->last_status = service_last_status[service];
    out->success_count = service_success[service];
    out->failure_count = service_failure[service];
    copy_str(out->last_error, sizeof(out->last_error),
             service_last_error[service]);
    return XENUS_ANDROID_OK;
}

const char *xenus_android_service_id(int service)
{
    const android_service_def_t *d = def_for(service);

    return d ? d->id : "";
}

int xenus_android_service_from_id(const char *id)
{
    int i;

    if (!id || !*id)
        return -1;
    for (i = 0; i < XENUS_ANDROID_SVC_COUNT; i++)
        if (strcmp(svc_defs[i].id, id) == 0)
            return i;
    return -1;
}

const char *xenus_android_result_name(int status)
{
    switch (status) {
    case XENUS_ANDROID_RESULT_SUCCESS: return "success";
    case XENUS_ANDROID_RESULT_FAILED: return "failed";
    case XENUS_ANDROID_RESULT_TIMEOUT: return "timeout";
    case XENUS_ANDROID_RESULT_DENIED: return "denied";
    case XENUS_ANDROID_RESULT_CONSENT_REQUIRED: return "consent required";
    case XENUS_ANDROID_RESULT_CANCELLED: return "cancelled";
    case XENUS_ANDROID_RESULT_UNAVAILABLE: return "unavailable";
    default: return "unknown";
    }
}

const char *xenus_android_policy_name(int policy)
{
    switch (policy) {
    case XENUS_ANDROID_POLICY_ALLOW: return "allow";
    case XENUS_ANDROID_POLICY_DENY: return "deny";
    case XENUS_ANDROID_POLICY_ASK: return "ask";
    default: return "?";
    }
}

const char *xenus_android_android_perm_name(int perm)
{
    switch (perm) {
    case XENUS_ANDROID_PERM_GRANTED: return "granted";
    case XENUS_ANDROID_PERM_DENIED: return "denied";
    default: return "unknown";
    }
}

int xenus_android_get_policy(int service)
{
    if (!def_for(service))
        return XENUS_ANDROID_POLICY_DENY;
    if (!android_inited)
        xenus_android_init(NULL);
    return service_policy[service];
}

int xenus_android_set_policy(int service, int policy)
{
    int old;

    if (!def_for(service) || policy < XENUS_ANDROID_POLICY_ASK ||
        policy > XENUS_ANDROID_POLICY_DENY)
        return XENUS_ANDROID_ERR_ARG;
    if (!android_inited)
        xenus_android_init(NULL);
    old = service_policy[service];
    if (old == policy)
        return XENUS_ANDROID_OK;
    service_policy[service] = policy;
    if (android_store_path[0] && xenus_android_save() != XENUS_ANDROID_OK) {
        service_policy[service] = old;
        return XENUS_ANDROID_ERR_IO;
    }
    {
        char subject[64];

        snprintf(subject, sizeof(subject), "android:%s", svc_defs[service].id);
        xenus_audit_log(XENUS_AUDIT_PERMISSION_CHANGED, subject, 0,
                        xenus_android_policy_name(policy));
    }
    return XENUS_ANDROID_OK;
}

int xenus_android_request(int service, const xenus_android_params_t *params,
                          xenus_android_cb_t cb, void *user)
{
    int i, slot = -1;
    android_request_t *r;
    char err[XENUS_ANDROID_ERROR_MAX] = "";

    if (!def_for(service))
        return XENUS_ANDROID_ERR_ARG;
    if (!android_inited)
        xenus_android_init(NULL);
    for (i = 0; i < XENUS_ANDROID_MAX_REQUESTS; i++) {
        if (!requests[i].used) {
            slot = i;
            break;
        }
    }
    if (slot < 0)
        return XENUS_ANDROID_ERR_BUSY;
    r = &requests[slot];
    request_reset(r);
    r->used = 1;
    r->id = next_request_id++;
    if (next_request_id <= 0)
        next_request_id = 1;
    r->service = service;
    r->cb = cb;
    r->user = user;
    r->created_ms = now_ms();
    r->out_fd = r->err_fd = r->status_fd = -1;
    r->exit_code = -1;
    if (params)
        r->params = *params;
    if (helper_paths[service][0])
        copy_str(r->helper_path, sizeof(r->helper_path),
                 helper_paths[service]);

    if (build_command(r, err, sizeof(err)) != 0) {
        request_reset(r);
        return XENUS_ANDROID_ERR_ARG;
    }

    if (!r->helper_path[0]) {
        complete_request(r, XENUS_ANDROID_RESULT_UNAVAILABLE, -1,
                         android_env.helper_error[0]
                             ? android_env.helper_error
                             : "Termux:API helper is not available");
        return r->id;
    }
    if (service_policy[service] == XENUS_ANDROID_POLICY_DENY) {
        char subject[64];

        complete_request(r, XENUS_ANDROID_RESULT_DENIED, -1,
                         "denied by XENUS permission policy");
        snprintf(subject, sizeof(subject), "android:%s", svc_defs[service].id);
        xenus_audit_log(XENUS_AUDIT_CAPABILITY_DENIED, subject, 20,
                        "permission policy deny");
        return r->id;
    }
    if (svc_defs[service].sensitive &&
        service_policy[service] == XENUS_ANDROID_POLICY_ASK) {
        r->state = RQ_WAIT_CONSENT;
        return r->id;
    }
    start_request_child(r);
    return r->id;
}

int xenus_android_confirm(int request_id, int allow, int remember)
{
    int i;

    for (i = 0; i < XENUS_ANDROID_MAX_REQUESTS; i++) {
        android_request_t *r = &requests[i];

        if (!r->used || r->id != request_id ||
            r->state != RQ_WAIT_CONSENT)
            continue;
        if (remember) {
            int policy = allow ? XENUS_ANDROID_POLICY_ALLOW
                               : XENUS_ANDROID_POLICY_DENY;

            if (xenus_android_set_policy(r->service, policy) !=
                XENUS_ANDROID_OK)
                return XENUS_ANDROID_ERR_IO;
        }
        if (!allow) {
            char subject[64];

            close_request_fds(r);
            complete_request(r, XENUS_ANDROID_RESULT_DENIED, -1,
                             "denied by user");
            snprintf(subject, sizeof(subject), "android:%s",
                     svc_defs[r->service].id);
            xenus_audit_log(XENUS_AUDIT_CAPABILITY_DENIED, subject, 10,
                            "denied by user");
            return XENUS_ANDROID_OK;
        }
        start_request_child(r);
        return XENUS_ANDROID_OK;
    }
    return XENUS_ANDROID_ERR_STATE;
}

int xenus_android_cancel(int request_id)
{
    int i;

    for (i = 0; i < XENUS_ANDROID_MAX_REQUESTS; i++) {
        android_request_t *r = &requests[i];

        if (!r->used || r->id != request_id || r->state == RQ_FINAL)
            continue;
        if (r->state == RQ_RUNNING)
            kill_request(r);
        close_request_fds(r);
        complete_request(r, XENUS_ANDROID_RESULT_CANCELLED, -1,
                         "cancelled");
        return XENUS_ANDROID_OK;
    }
    return XENUS_ANDROID_ERR_STATE;
}

int xenus_android_set_timeout_ms(int ms)
{
    if (ms < 0)
        return XENUS_ANDROID_ERR_ARG;
    timeout_override_ms = ms;
    return XENUS_ANDROID_OK;
}

void xenus_android_set_event_hook(xenus_android_event_fn_t fn, void *user)
{
    event_hook = fn;
    event_hook_user = user;
}
