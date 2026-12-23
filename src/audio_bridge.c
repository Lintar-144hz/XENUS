/*
 * XENUS PulseAudio bridge for Android/Termux PRoot sessions.
 *
 * Root cause fixed here:
 *   - proot-distro exports PULSE_SERVER=127.0.0.1 while Termux PulseAudio
 *     listens on its own runtime socket, so clients fail with Connection
 *     refused until a loopback TCP listener is loaded.
 *   - the Termux daemon is not started automatically by proot-distro.
 *   - PRoot's /root cookie differs from the Termux user's cookie, so TCP
 *     connections must either share the Termux cookie or fail closed.
 *
 * The bridge uses only loopback 127.0.0.1:4713 with mandatory cookie auth.
 * No shell is invoked and no X11 backend state is touched.
 */
#include <xenus/audio_bridge.h>

#include <arpa/inet.h>
#include <ctype.h>
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <time.h>
#include <unistd.h>

extern void log_msg(const char *fmt, ...);

#define AUDIO_DROPIN_NAME "10-xenus-proot-bridge.pa"
#define AUDIO_DAEMON_CONFIG_NAME "xenus-default.pa"
#define AUDIO_PROFILE_NAME "zz-xenus-pulseaudio.sh"
#define AUDIO_CONFIG_MAX 65536
#define AUDIO_TIMEOUT_DEFAULT_MS 8000
#define AUDIO_TIMEOUT_MAX_MS     10000

static const char *const k_dropin_header =
    "# Managed by XENUS: loopback-only PulseAudio bridge for Ubuntu PRoot.\n"
    "# Cookie authentication remains required; no anonymous or IP-bypass access.\n";
static const char *const k_dropin_tcp =
    "load-module module-native-protocol-tcp listen=127.0.0.1 port=4713\n";

/* Termux's OpenSL ES sink can report RUNNING while Android receives silence
 * (observed on Android 14). Prefer AAudio when the Termux package ships it;
 * default.pa.d is included before default.pa's module-sles-sink line, so
 * AAudio becomes the default sink while an older daemon keeps the fallback. */
static const char *const k_dropin_aaudio =
    "# Prefer Android AAudio when available; module-sles-sink remains as fallback.\n"
    "load-module module-aaudio-sink\n"
    "set-default-sink AAudio_sink\n";

static int g_ready;
static char g_status[256] = "not initialized";
static char g_server[128];
static char g_cookie[512];

/* A path embedded into a shell profile must not be able to add syntax. */
static int safe_profile_path(const char *s)
{
    const char *p;

    if (!s || s[0] != '/' || strstr(s, ".."))
        return 0;
    for (p = s; *p; p++) {
        if (!(isalnum((unsigned char)*p) || *p == '/' || *p == '.' ||
              *p == '_' || *p == '-'))
            return 0;
    }
    return 1;
}

static int valid_helper(const char *path)
{
    struct stat st;

    if (!path || lstat(path, &st) != 0)
        return 0;
    if (!S_ISREG(st.st_mode) || (st.st_mode & 0111) == 0)
        return 0;
    if (st.st_uid != 0 && st.st_uid != geteuid())
        return 0;
    if (st.st_mode & 0022)
        return 0;
    return 1;
}

static int resolve_prefix(char *out, size_t out_size)
{
    static const char *const defaults[] = {
        "/data/data/com.termux/files/usr",
        "/data/user/0/com.termux/files/usr",
        NULL
    };
    const char *override = getenv("XENUS_TERMUX_PREFIX");
    const char *envs[] = {
        getenv("PREFIX"),
        getenv("TERMUX__PREFIX"),
        NULL
    };
    char helper[640];
    int i;

    /* An explicit override pins the lookup (used by tests and non-standard
     * Termux prefixes); never fall back to another prefix behind its back. */
    if (override && override[0]) {
        if (override[0] != '/' || strlen(override) >= out_size ||
            snprintf(helper, sizeof(helper), "%s/bin/pulseaudio",
                     override) >= (int)sizeof(helper))
            return -1;
        if (!safe_profile_path(helper) || !valid_helper(helper))
            return -1;
        snprintf(out, out_size, "%s", override);
        return 0;
    }
    for (i = 0; envs[i]; i++) {
        if (!envs[i][0] || envs[i][0] != '/' ||
            strlen(envs[i]) >= out_size)
            continue;
        if (snprintf(helper, sizeof(helper), "%s/bin/pulseaudio",
                     envs[i]) >= (int)sizeof(helper))
            continue;
        if (!safe_profile_path(helper) || !valid_helper(helper))
            continue;
        snprintf(out, out_size, "%s", envs[i]);
        return 0;
    }
    for (i = 0; defaults[i]; i++) {
        if (snprintf(helper, sizeof(helper), "%s/bin/pulseaudio",
                     defaults[i]) >= (int)sizeof(helper))
            continue;
        if (!valid_helper(helper))
            continue;
        snprintf(out, out_size, "%s", defaults[i]);
        return 0;
    }
    return -1;
}

static int resolve_home(const char *prefix, char *out, size_t out_size)
{
    const char *env = getenv("XENUS_TERMUX_HOME");
    char derived[640];
    struct stat st;

    if (!env || !env[0])
        env = getenv("TERMUX__HOME");
    if (env && env[0] == '/' && strlen(env) < out_size &&
        safe_profile_path(env) && lstat(env, &st) == 0 &&
        S_ISDIR(st.st_mode)) {
        snprintf(out, out_size, "%s", env);
        return 0;
    }
    /* Termux prefix is <files>/usr and home is <files>/home. */
    if (snprintf(derived, sizeof(derived), "%s", prefix) >=
        (int)sizeof(derived))
        return -1;
    if (strlen(derived) < 4 || strcmp(derived + strlen(derived) - 4, "/usr") != 0)
        return -1;
    derived[strlen(derived) - 4] = '\0';
    if (snprintf(out, out_size, "%s/home", derived) >= (int)out_size)
        return -1;
    if (lstat(out, &st) != 0 || !S_ISDIR(st.st_mode))
        return -1;
    return 0;
}

static int safe_directory(const char *path, int create)
{
    struct stat st;

    if (lstat(path, &st) == 0)
        return S_ISDIR(st.st_mode) ? 0 : -1;
    if (errno != ENOENT || !create)
        return -1;
    if (mkdir(path, 0755) != 0 && errno != EEXIST)
        return -1;
    if (lstat(path, &st) != 0 || !S_ISDIR(st.st_mode))
        return -1;
    return 0;
}

static int write_all(int fd, const char *buf, size_t len)
{
    while (len > 0) {
        ssize_t n = write(fd, buf, len);

        if (n < 0) {
            if (errno == EINTR)
                continue;
            return -1;
        }
        if (n == 0)
            return -1;
        buf += n;
        len -= (size_t)n;
    }
    return 0;
}

/*
 * Write a XENUS-managed file without following a symlink or overwriting a
 * file owned by the user that does not carry the managed marker.
 * Returns 0 when already correct or written, -1 on error, -2 on foreign file.
 */
static int write_managed(const char *path, const char *content,
                         const char *marker, size_t max_size,
                         int *out_changed)
{
    struct stat st;
    char tmp[640];
    static char old[AUDIO_CONFIG_MAX];
    int fd;

    if (out_changed)
        *out_changed = 0;
    if (lstat(path, &st) == 0) {
        size_t used = 0;

        if (!S_ISREG(st.st_mode))
            return -1;
        fd = open(path, O_RDONLY | O_NOFOLLOW);
        if (fd < 0)
            return -1;
        while (used < sizeof(old) - 1 && used < max_size) {
            ssize_t n = read(fd, old + used, sizeof(old) - 1 - used);

            if (n < 0 && errno == EINTR)
                continue;
            if (n <= 0)
                break;
            used += (size_t)n;
        }
        close(fd);
        old[used] = '\0';
        if (used == strlen(content) &&
            memcmp(old, content, used) == 0)
            return 0;
        if (!strstr(old, marker))
            return -2;
    } else if (errno != ENOENT) {
        return -1;
    }

    if (snprintf(tmp, sizeof(tmp), "%s.xenus.%ld", path,
                 (long)getpid()) >= (int)sizeof(tmp))
        return -1;
    fd = open(tmp, O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW, 0644);
    if (fd < 0)
        return -1;
    if (write_all(fd, content, strlen(content)) != 0 ||
        fchmod(fd, 0644) != 0) {
        close(fd);
        unlink(tmp);
        return -1;
    }
    if (close(fd) != 0) {
        unlink(tmp);
        return -1;
    }
    if (rename(tmp, path) != 0) {
        unlink(tmp);
        return -1;
    }
    if (out_changed)
        *out_changed = 1;
    return 0;
}

static void prepare_profile(void)
{
    const char *dir_env = getenv("XENUS_AUDIO_BRIDGE_PROFILE_DIR");
    const char *dir = (dir_env && dir_env[0] == '/') ? dir_env
                                                     : "/etc/profile.d";
    char path[640];
    char content[900];
    int rc;

    if (!safe_profile_path(dir) || safe_directory(dir, 0) != 0)
        return;
    if (snprintf(path, sizeof(path), "%s/%s", dir, AUDIO_PROFILE_NAME) >=
        (int)sizeof(path))
        return;
    if (snprintf(content, sizeof(content),
                 "# Managed by XENUS: keep proot-distro login shells on the\n"
                 "# loopback PulseAudio bridge started by the desktop session.\n"
                 "export PULSE_SERVER='%s'\n"
                 "export PULSE_COOKIE='%s'\n",
                 XENUS_AUDIO_BRIDGE_SERVER, g_cookie) >= (int)sizeof(content))
        return;
    if (!safe_profile_path(g_cookie)) {
        log_msg("audio: refusing unsafe PulseAudio cookie path for profile");
        return;
    }
    rc = write_managed(path, content, "Managed by XENUS", sizeof(content),
                       NULL);
    if (rc == -1)
        log_msg("audio: could not update %s: %s", path, strerror(errno));
    else if (rc == -2)
        log_msg("audio: leaving foreign profile file %s untouched", path);
}

static int aaudio_module_available(const char *prefix)
{
    char path[720];
    struct stat st;

    if (snprintf(path, sizeof(path), "%s/lib/pulseaudio/modules/"
                 "module-aaudio-sink.so", prefix) >= (int)sizeof(path))
        return 0;
    if (lstat(path, &st) != 0 || !S_ISREG(st.st_mode))
        return 0;
    return 1;
}

static int prepare_dropin(const char *prefix, int *aaudio, int *changed)
{
    char dir[640];
    char path[720];
    char content[1200];
    int rc, have_aaudio;

    if (aaudio)
        *aaudio = 0;
    if (changed)
        *changed = 0;
    if (snprintf(dir, sizeof(dir), "%s/etc/pulse", prefix) >= (int)sizeof(dir))
        return -1;
    if (safe_directory(dir, 0) != 0)
        return -1;
    if (snprintf(path, sizeof(path), "%s/default.pa.d", dir) >=
        (int)sizeof(path))
        return -1;
    if (safe_directory(path, 1) != 0)
        return -1;
    if (snprintf(path, sizeof(path), "%s/default.pa.d/%s", dir,
                 AUDIO_DROPIN_NAME) >= (int)sizeof(path))
        return -1;
    have_aaudio = aaudio_module_available(prefix);
    /* Load AAudio before the TCP listener: tcp_listening() is XENUS's
     * readiness probe, so the sink must be initialized before the port opens. */
    if (snprintf(content, sizeof(content), "%s%s%s", k_dropin_header,
                 have_aaudio ? k_dropin_aaudio : "", k_dropin_tcp) >=
        (int)sizeof(content))
        return -1;
    rc = write_managed(path, content, "Managed by XENUS", sizeof(content),
                       changed);
    if (rc == 0) {
        if (aaudio)
            *aaudio = have_aaudio;
        return 0;
    }
    log_msg("audio: cannot manage PulseAudio drop-in %s (%s)",
            path, rc == -2 ? "foreign file" : strerror(errno));
    return -1;
}

static int read_regular_file(const char *path, char *buf, size_t cap,
                             size_t *out_len)
{
    struct stat st;
    size_t used = 0;
    int fd;

    if (!cap || lstat(path, &st) != 0 || !S_ISREG(st.st_mode) ||
        st.st_size <= 0 ||
        (unsigned long long)st.st_size >= (unsigned long long)cap)
        return -1;
    fd = open(path, O_RDONLY | O_NOFOLLOW);
    if (fd < 0)
        return -1;
    if (fstat(fd, &st) != 0 || !S_ISREG(st.st_mode) ||
        st.st_size <= 0 ||
        (unsigned long long)st.st_size >= (unsigned long long)cap) {
        close(fd);
        return -1;
    }
    while (used < (size_t)st.st_size) {
        ssize_t n = read(fd, buf + used, (size_t)st.st_size - used);

        if (n < 0 && errno == EINTR)
            continue;
        if (n <= 0) {
            close(fd);
            return -1;
        }
        used += (size_t)n;
    }
    if (close(fd) != 0)
        return -1;
    if (memchr(buf, '\0', used) != NULL)
        return -1;
    buf[used] = '\0';
    if (out_len)
        *out_len = used;
    return 0;
}

/*
 * PulseAudio's Termux default.pa always loads module-sles-sink after
 * default.pa.d. On Android 14 that sink delivers silence alongside AAudio.
 * Keep the Termux file untouched and generate a managed copy with the
 * OpenSL line disabled and suspend-on-idle removed (suspending the AAudio
 * sink can wedge the daemon on wake); the daemon starts with `-n -F <copy>`.
 */
static int prepare_daemon_config(const char *prefix, const char *home,
                                 char *out_path, size_t out_size, int *changed)
{
    static char raw[AUDIO_CONFIG_MAX];
    static char out[AUDIO_CONFIG_MAX + 512];
    char base[720];
    size_t len = 0, used, out_used;
    struct stat st;
    int rc;
    static const char *const sles = "load-module module-sles-sink";
    static const char *const aaudio = "load-module module-aaudio-sink";
    static const char *const suspend = "load-module module-suspend-on-idle";

    if (changed)
        *changed = 0;
    if (out_path && out_size)
        out_path[0] = '\0';
    if (!out_path || !out_size)
        return -1;
    if (snprintf(base, sizeof(base), "%s/etc/pulse/default.pa", prefix) >=
            (int)sizeof(base) ||
        lstat(base, &st) != 0 || !S_ISREG(st.st_mode)) {
        if (!home || snprintf(base, sizeof(base),
                              "%s/.config/pulse/default.pa", home) >=
                          (int)sizeof(base) ||
            lstat(base, &st) != 0 || !S_ISREG(st.st_mode))
            return -1;
    }
    if (read_regular_file(base, raw, sizeof(raw), &len) != 0 || !len)
        return -1;
    if (snprintf(out_path, out_size, "%s/etc/pulse/%s", prefix,
                 AUDIO_DAEMON_CONFIG_NAME) >= (int)out_size)
        return -1;
    {
        int hdr = snprintf(out, sizeof(out),
            "# Managed by XENUS: generated from %s; OpenSL ES and idle\n"
            "# suspend are disabled so Android keeps the AAudio sink usable.\n",
            base);

        if (hdr < 0 || (size_t)hdr >= sizeof(out))
            return -1;
        out_used = (size_t)hdr;
    }
    for (used = 0; used < len; ) {
        char *line = raw + used;
        char *nl = memchr(line, '\n', len - used);
        size_t line_len = nl ? (size_t)(nl - line) + 1 : len - used;
        const char *p = line;
        size_t tlen;
        const char *replacement = NULL;

        while ((size_t)(p - line) < line_len &&
               (*p == ' ' || *p == '\t' || *p == '\r'))
            p++;
        tlen = line_len - (size_t)(p - line);
        while (tlen && (p[tlen - 1] == '\n' || p[tlen - 1] == '\r' ||
                        p[tlen - 1] == ' ' || p[tlen - 1] == '\t'))
            tlen--;
        if (tlen == strlen(sles) && memcmp(p, sles, tlen) == 0)
            replacement =
                "#load-module module-sles-sink # disabled by XENUS (AAudio)\n";
        else if (tlen == strlen(aaudio) && memcmp(p, aaudio, tlen) == 0)
            replacement =
                "#load-module module-aaudio-sink # managed by XENUS drop-in\n";
        else if (tlen >= strlen(suspend) &&
                 memcmp(p, suspend, strlen(suspend)) == 0)
            replacement =
                "#load-module module-suspend-on-idle # disabled by XENUS "
                "(AAudio suspend hangs)\n";
        if (replacement) {
            size_t rlen = strlen(replacement);

            if (out_used + rlen >= sizeof(out))
                return -1;
            memcpy(out + out_used, replacement, rlen);
            out_used += rlen;
        } else {
            if (out_used + line_len >= sizeof(out))
                return -1;
            memcpy(out + out_used, line, line_len);
            out_used += line_len;
        }
        used += line_len;
    }
    out[out_used] = '\0';
    rc = write_managed(out_path, out, "Managed by XENUS", sizeof(out),
                       changed);
    if (rc != 0) {
        log_msg("audio: cannot manage daemon config %s (%s)",
                out_path, rc == -2 ? "foreign file" : strerror(errno));
        out_path[0] = '\0';
        return -1;
    }
    return 0;
}

static int bridge_timeout_ms(void)
{
    const char *env = getenv("XENUS_AUDIO_BRIDGE_TIMEOUT_MS");
    char *end = NULL;
    long v;

    if (!env || !*env)
        return AUDIO_TIMEOUT_DEFAULT_MS;
    errno = 0;
    v = strtol(env, &end, 10);
    if (errno != 0 || !end || *end != '\0' || v < 1 ||
        v > AUDIO_TIMEOUT_MAX_MS)
        return AUDIO_TIMEOUT_DEFAULT_MS;
    return (int)v;
}

static int tcp_listening(void)
{
    struct sockaddr_in sa;
    struct pollfd pfd;
    int fd;
    int err = 0;
    socklen_t errlen = sizeof(err);

    fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd < 0)
        return 0;
    (void)fcntl(fd, F_SETFD, FD_CLOEXEC);
    (void)fcntl(fd, F_SETFL, O_NONBLOCK);
    memset(&sa, 0, sizeof(sa));
    sa.sin_family = AF_INET;
    sa.sin_port = htons(XENUS_AUDIO_BRIDGE_PORT);
    if (inet_pton(AF_INET, XENUS_AUDIO_BRIDGE_HOST, &sa.sin_addr) != 1) {
        close(fd);
        return 0;
    }
    if (connect(fd, (struct sockaddr *)&sa, sizeof(sa)) == 0) {
        close(fd);
        return 1;
    }
    if (errno != EINPROGRESS) {
        close(fd);
        return 0;
    }
    pfd.fd = fd;
    pfd.events = POLLOUT;
    pfd.revents = 0;
    if (poll(&pfd, 1, 200) <= 0) {
        close(fd);
        return 0;
    }
    if (getsockopt(fd, SOL_SOCKET, SO_ERROR, &err, &errlen) != 0)
        err = errno;
    close(fd);
    return err == 0;
}

static int proc_is_managed_pulseaudio(pid_t pid)
{
    char path[64];
    char buf[1024];
    ssize_t n;
    size_t i;
    int fd;

    if (snprintf(path, sizeof(path), "/proc/%ld/cmdline", (long)pid) >=
        (int)sizeof(path))
        return 0;
    fd = open(path, O_RDONLY | O_CLOEXEC);
    if (fd < 0)
        return 0;
    n = read(fd, buf, sizeof(buf) - 1);
    close(fd);
    if (n <= 0)
        return 0;
    buf[n] = '\0';
    {
        /* Require argv[0] itself to be pulseaudio, never a shell/editor/grep
         * whose arguments merely mention it or the managed config path. */
        size_t a0len = strnlen(buf, (size_t)n);
        const char *base = buf;

        for (i = 0; i < a0len; i++) {
            if (buf[i] == '/')
                base = buf + i + 1;
        }
        if (a0len - (size_t)(base - buf) != strlen("pulseaudio") ||
            memcmp(base, "pulseaudio", strlen("pulseaudio")) != 0)
            return 0;
    }
    for (i = 0; i < (size_t)n; i++) {
        if (buf[i] == '\0')
            buf[i] = ' ';
    }
    return strstr(buf, AUDIO_DAEMON_CONFIG_NAME) != NULL ||
           (strstr(buf, "--start") != NULL &&
            strstr(buf, "--exit-idle-time=-1") != NULL);
}

/* A daemon wedged in its native/AAudio threads can ignore SIGTERM. Once the
 * endpoint is proven unreachable, force-stop only XENUS-managed daemons so a
 * fresh instance can bind port 4713. */
static void force_kill_stale_pulseaudio(void)
{
    DIR *dir = opendir("/proc");
    struct dirent *ent;
    pid_t self = getpid();
    int killed = 0;

    if (!dir)
        return;
    while ((ent = readdir(dir)) != NULL) {
        char *end = NULL;
        long v;

        if (!isdigit((unsigned char)ent->d_name[0]))
            continue;
        errno = 0;
        v = strtol(ent->d_name, &end, 10);
        if (errno != 0 || !end || *end != '\0' || v <= 1 || v == self)
            continue;
        if (proc_is_managed_pulseaudio((pid_t)v) &&
            kill((pid_t)v, SIGKILL) == 0)
            killed++;
    }
    closedir(dir);
    if (killed > 0)
        log_msg("audio: force-stopped %d stale PulseAudio process(es)",
                killed);
}

static int spawn_pulseaudio_cmd(const char *helper, const char *home,
                                const char *tmpdir, int stop,
                                const char *config)
{
    pid_t pid = fork();

    if (pid < 0)
        return -1;
    if (pid == 0) {
        int devnull;

        /* A daemon must never inherit an invalid client endpoint or refuse
         * to start because PULSE_SERVER was exported by proot-distro. */
        unsetenv("PULSE_SERVER");
        unsetenv("PULSE_COOKIE");
        setenv("HOME", home, 1);
        if (tmpdir && tmpdir[0] == '/')
            setenv("TMPDIR", tmpdir, 1);
        devnull = open("/dev/null", O_RDWR);
        if (devnull >= 0) {
            (void)dup2(devnull, STDIN_FILENO);
            (void)dup2(devnull, STDOUT_FILENO);
            (void)dup2(devnull, STDERR_FILENO);
            if (devnull > STDERR_FILENO)
                close(devnull);
        }
        if (stop) {
            execl(helper, "pulseaudio", "--kill", (char *)NULL);
        } else if (config && config[0]) {
            execl(helper, "pulseaudio", "--start", "--exit-idle-time=-1",
                  "-n", "-F", config, (char *)NULL);
        } else {
            execl(helper, "pulseaudio", "--start", "--exit-idle-time=-1",
                  (char *)NULL);
        }
        _exit(127);
    }
    return (int)pid;
}

static int64_t monotonic_ms(void)
{
    struct timespec ts;

    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0)
        return 0;
    return (int64_t)ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
}

static void wait_ms(int ms)
{
    struct timespec ts;

    ts.tv_sec = ms / 1000;
    ts.tv_nsec = (long)(ms % 1000) * 1000000L;
    while (nanosleep(&ts, &ts) != 0 && errno == EINTR)
        ;
}

int xenus_audio_bridge_init(void)
{
    char prefix[512];
    char home[512];
    char helper[640];
    char tmpdir[640];
    char daemon_config[720];
    int dropin_ok, dropin_changed, aaudio_ok, listening, timeout_ms;
    int daemon_config_ok = 0, daemon_config_changed = 0;

    g_ready = 0;
    g_server[0] = '\0';
    g_cookie[0] = '\0';
    snprintf(g_status, sizeof(g_status), "not initialized");

    if (resolve_prefix(prefix, sizeof(prefix)) != 0) {
        snprintf(g_status, sizeof(g_status),
                 "not an Android/Termux PRoot session");
        return 0;
    }
    if (resolve_home(prefix, home, sizeof(home)) != 0) {
        snprintf(g_status, sizeof(g_status),
                 "Termux home directory not found");
        return -1;
    }
    if (snprintf(helper, sizeof(helper), "%s/bin/pulseaudio",
                 prefix) >= (int)sizeof(helper) ||
        snprintf(g_cookie, sizeof(g_cookie), "%s/.config/pulse/cookie",
                 home) >= (int)sizeof(g_cookie) ||
        snprintf(tmpdir, sizeof(tmpdir), "%s/tmp", prefix) >=
            (int)sizeof(tmpdir)) {
        snprintf(g_status, sizeof(g_status), "Termux paths are too long");
        return -1;
    }
    snprintf(g_server, sizeof(g_server), "%s", XENUS_AUDIO_BRIDGE_SERVER);

    dropin_ok = prepare_dropin(prefix, &aaudio_ok, &dropin_changed) == 0;
    if (dropin_ok && aaudio_ok) {
        if (prepare_daemon_config(prefix, home, daemon_config,
                                  sizeof(daemon_config),
                                  &daemon_config_changed) == 0)
            daemon_config_ok = 1;
        else
            log_msg("audio: keeping Termux default.pa; managed AAudio "
                    "config unavailable");
    }
    prepare_profile();

    /* Export the working endpoint and Termux's cookie for XENUS and all
     * applications launched by the runner, even before readiness is known. */
    setenv("PULSE_SERVER", XENUS_AUDIO_BRIDGE_SERVER, 1);
    setenv("PULSE_COOKIE", g_cookie, 1);

    timeout_ms = bridge_timeout_ms();
    listening = tcp_listening();
    if (listening && dropin_ok && aaudio_ok &&
        (dropin_changed || daemon_config_changed)) {
        /* An older daemon was started before the AAudio config existed.
         * Reload it once so playback no longer goes to the silent OpenSL sink. */
        log_msg("audio: reloading PulseAudio for the AAudio sink");
        if (spawn_pulseaudio_cmd(helper, home, tmpdir, 1, NULL) < 0) {
            snprintf(g_status, sizeof(g_status),
                     "could not stop Termux PulseAudio");
            log_msg("audio: %s: %s", g_status, strerror(errno));
            return -1;
        }
        {
            int64_t deadline = monotonic_ms() + timeout_ms;

            while (tcp_listening() && monotonic_ms() < deadline)
                wait_ms(50);
        }
        listening = tcp_listening();
        if (listening) {
            snprintf(g_status, sizeof(g_status),
                     "could not reload PulseAudio for AAudio");
            log_msg("audio: %s", g_status);
            return -1;
        }
    }

    if (!listening) {
        if (!dropin_ok) {
            snprintf(g_status, sizeof(g_status),
                     "PulseAudio bridge config could not be installed");
            log_msg("audio: %s", g_status);
            return -1;
        }
        if (spawn_pulseaudio_cmd(helper, home, tmpdir, 0,
                                 daemon_config_ok ? daemon_config : NULL) < 0) {
            snprintf(g_status, sizeof(g_status),
                     "could not start Termux PulseAudio");
            log_msg("audio: %s: %s", g_status, strerror(errno));
            return -1;
        }
        {
            int64_t deadline = monotonic_ms() + timeout_ms;

            while (!tcp_listening() && monotonic_ms() < deadline)
                wait_ms(50);
        }
        listening = tcp_listening();
    }

    if (!listening) {
        /* A stale/hung daemon can keep the port/PID without accepting
         * clients, making --start a no-op. Kill it once and start fresh. */
        log_msg("audio: PulseAudio endpoint unreachable; restarting daemon");
        if (spawn_pulseaudio_cmd(helper, home, tmpdir, 1, NULL) < 0) {
            snprintf(g_status, sizeof(g_status),
                     "could not stop stale Termux PulseAudio");
            log_msg("audio: %s: %s", g_status, strerror(errno));
            return -1;
        }
        {
            int64_t deadline = monotonic_ms() + timeout_ms;

            while (tcp_listening() && monotonic_ms() < deadline)
                wait_ms(50);
        }
        wait_ms(150);
        force_kill_stale_pulseaudio();
        wait_ms(100);
        if (spawn_pulseaudio_cmd(helper, home, tmpdir, 0,
                                 daemon_config_ok ? daemon_config : NULL) < 0) {
            snprintf(g_status, sizeof(g_status),
                     "could not start Termux PulseAudio");
            log_msg("audio: %s: %s", g_status, strerror(errno));
            return -1;
        }
        {
            int64_t deadline = monotonic_ms() + timeout_ms;

            while (!tcp_listening() && monotonic_ms() < deadline)
                wait_ms(50);
        }
        listening = tcp_listening();
    }

    if (!listening) {
        snprintf(g_status, sizeof(g_status),
                 "PulseAudio did not listen on tcp:127.0.0.1:4713");
        log_msg("audio: %s", g_status);
        return -1;
    }
    if (access(g_cookie, R_OK) != 0) {
        snprintf(g_status, sizeof(g_status),
                 "PulseAudio bridge ready but cookie is missing");
        log_msg("audio: %s (%s)", g_status, g_cookie);
        return -1;
    }
    g_ready = 1;
    snprintf(g_status, sizeof(g_status), "ready (%s)",
             XENUS_AUDIO_BRIDGE_SERVER);
    return 1;
}

void xenus_audio_bridge_shutdown(void)
{
    g_ready = 0;
    snprintf(g_status, sizeof(g_status), "stopped");
}

const char *xenus_audio_bridge_status(void)
{
    return g_status;
}

const char *xenus_audio_bridge_server(void)
{
    return g_ready ? g_server : "";
}
