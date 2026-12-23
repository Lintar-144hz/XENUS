/*
 * XENUS audio bridge tests: Termux detection, secure loopback config,
 * shared cookie environment and honest readiness reporting.
 *
 * Non-destructive: every path lives in a mkdtemp sandbox under /tmp.  A
 * loopback listener on the bridge port is opened when the port is free so
 * the ready path is deterministic even without a real PulseAudio daemon.
 */
#include <xenus/audio_bridge.h>

#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <signal.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static int checks;
static int fails;
static volatile sig_atomic_t g_listener_fd = -1;

static void on_usr1(int sig)
{
    int fd = (int)g_listener_fd;

    (void)sig;
    if (fd >= 0) {
        close(fd);
        g_listener_fd = -1;
    }
}

#define CHECK(cond, what)                                                   \
    do {                                                                    \
        checks++;                                                           \
        if (!(cond)) {                                                      \
            fails++;                                                        \
            fprintf(stderr, "FAIL %s:%d %s\n", __FILE__, __LINE__, what);   \
        }                                                                   \
    } while (0)

void log_msg(const char *fmt, ...)
{
    va_list ap;

    va_start(ap, fmt);
    fputs("[test-audio] ", stderr);
    vfprintf(stderr, fmt, ap);
    fputc('\n', stderr);
    va_end(ap);
}

static int mkdir_p(const char *path, mode_t mode)
{
    char tmp[600];
    char *p;

    if (snprintf(tmp, sizeof(tmp), "%s", path) >= (int)sizeof(tmp))
        return -1;
    for (p = tmp + 1; *p; p++) {
        if (*p != '/')
            continue;
        *p = '\0';
        if (mkdir(tmp, mode) != 0 && errno != EEXIST)
            return -1;
        *p = '/';
    }
    if (mkdir(tmp, mode) != 0 && errno != EEXIST)
        return -1;
    return 0;
}

static int write_text(const char *path, const char *text, mode_t mode)
{
    int fd = open(path, O_WRONLY | O_CREAT | O_TRUNC, mode);

    if (fd < 0)
        return -1;
    if (write(fd, text, strlen(text)) != (ssize_t)strlen(text)) {
        close(fd);
        return -1;
    }
    if (fchmod(fd, mode) != 0) {
        close(fd);
        return -1;
    }
    return close(fd);
}

static char *read_text(const char *path)
{
    static char buf[8192];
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

static void make_sandbox(const char *root, const char *prefix,
                         const char *home)
{
    char dir[700];

    snprintf(dir, sizeof(dir), "%s/bin", prefix);
    mkdir_p(dir, 0755);
    snprintf(dir, sizeof(dir), "%s/bin/pulseaudio", prefix);
    write_text(dir, "#!/bin/sh\nexit 0\n", 0700);
    snprintf(dir, sizeof(dir), "%s/etc/pulse", prefix);
    mkdir_p(dir, 0755);
    snprintf(dir, sizeof(dir), "%s/tmp", prefix);
    mkdir_p(dir, 0700);
    snprintf(dir, sizeof(dir), "%s/.config/pulse", home);
    mkdir_p(dir, 0700);
    snprintf(dir, sizeof(dir), "%s/.config/pulse/cookie", home);
    write_text(dir, "0123456789abcdef0123456789abcdef", 0600);
    snprintf(dir, sizeof(dir), "%s/profile.d", root);
    mkdir_p(dir, 0755);
}

static int open_test_listener(void)
{
    struct sockaddr_in sa;
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    int one = 1;

    if (fd < 0)
        return -1;
    setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &one, sizeof(one));
    memset(&sa, 0, sizeof(sa));
    sa.sin_family = AF_INET;
    sa.sin_port = htons(XENUS_AUDIO_BRIDGE_PORT);
    inet_pton(AF_INET, XENUS_AUDIO_BRIDGE_HOST, &sa.sin_addr);
    if (bind(fd, (struct sockaddr *)&sa, sizeof(sa)) != 0) {
        if (errno == EADDRINUSE) {
            close(fd);
            return -2; /* a real or external listener is already present */
        }
        close(fd);
        return -1;
    }
    if (listen(fd, 64) != 0) {
        close(fd);
        return -1;
    }
    return fd;
}

static void test_non_termux(void)
{
    setenv("XENUS_TERMUX_PREFIX", "/nonexistent/xenus-termux-prefix", 1);
    unsetenv("PREFIX");
    unsetenv("TERMUX__PREFIX");
    unsetenv("XENUS_TERMUX_HOME");
    setenv("PULSE_SERVER", "sentinel-not-touched", 1);
    CHECK(xenus_audio_bridge_init() == 0, "non-Termux init is a no-op");
    CHECK(strstr(xenus_audio_bridge_status(), "not an Android") != NULL,
          "non-Termux status is explicit");
    CHECK(strcmp(getenv("PULSE_SERVER"), "sentinel-not-touched") == 0,
          "non-Termux leaves PULSE_SERVER untouched");
    CHECK(xenus_audio_bridge_server()[0] == '\0',
          "server empty before Termux detection");
}

static void test_invalid_helpers(const char *root)
{
    char base[600], prefix[650], helper[700];

    snprintf(base, sizeof(base), "%s/symlink-prefix", root);
    snprintf(prefix, sizeof(prefix), "%s/usr", base);
    snprintf(helper, sizeof(helper), "%s/bin", prefix);
    mkdir_p(helper, 0755);
    snprintf(helper, sizeof(helper), "%s/bin/pulseaudio", prefix);
    if (symlink("/bin/true", helper) == 0) {
        setenv("XENUS_TERMUX_PREFIX", prefix, 1);
        CHECK(xenus_audio_bridge_init() == 0,
              "symlinked pulseaudio helper is rejected");
    }

    snprintf(base, sizeof(base), "%s/writable-prefix", root);
    snprintf(prefix, sizeof(prefix), "%s/usr", base);
    snprintf(helper, sizeof(helper), "%s/bin", prefix);
    mkdir_p(helper, 0755);
    snprintf(helper, sizeof(helper), "%s/bin/pulseaudio", prefix);
    write_text(helper, "#!/bin/sh\nexit 0\n", 0777);
    setenv("XENUS_TERMUX_PREFIX", prefix, 1);
    CHECK(xenus_audio_bridge_init() == 0,
          "group/other-writable pulseaudio helper is rejected");
}

static void test_ready_bridge(const char *root, const char *prefix,
                              const char *home)
{
    char dropin[700], profile[700], cookie[650], profile_dir[650];
    char *txt;
    const char *srv;

    setenv("XENUS_TERMUX_PREFIX", prefix, 1);
    setenv("XENUS_TERMUX_HOME", home, 1);
    snprintf(profile_dir, sizeof(profile_dir), "%s/profile.d", root);
    setenv("XENUS_AUDIO_BRIDGE_PROFILE_DIR", profile_dir, 1);
    setenv("XENUS_AUDIO_BRIDGE_TIMEOUT_MS", "100", 1);
    setenv("PULSE_SERVER", "127.0.0.1", 1); /* broken proot-distro default */
    unsetenv("PULSE_COOKIE");

    CHECK(xenus_audio_bridge_init() == 1, "fake Termux init reaches ready");
    CHECK(strstr(xenus_audio_bridge_status(), "ready") != NULL,
          "ready status reported");
    srv = xenus_audio_bridge_server();
    CHECK(strcmp(srv, XENUS_AUDIO_BRIDGE_SERVER) == 0,
          "canonical loopback endpoint selected");
    CHECK(strcmp(getenv("PULSE_SERVER"), XENUS_AUDIO_BRIDGE_SERVER) == 0,
          "PULSE_SERVER exported for applications");
    snprintf(cookie, sizeof(cookie), "%s/.config/pulse/cookie", home);
    CHECK(getenv("PULSE_COOKIE") &&
              strcmp(getenv("PULSE_COOKIE"), cookie) == 0,
          "Termux PulseAudio cookie exported");

    snprintf(dropin, sizeof(dropin),
             "%s/etc/pulse/default.pa.d/10-xenus-proot-bridge.pa", prefix);
    txt = read_text(dropin);
    CHECK(txt != NULL, "drop-in config created");
    if (txt) {
        CHECK(strstr(txt, "load-module module-native-protocol-tcp") != NULL,
              "drop-in loads native TCP protocol");
        CHECK(strstr(txt, "listen=127.0.0.1") != NULL,
              "drop-in binds loopback only");
        CHECK(strstr(txt, "port=4713") != NULL, "drop-in uses port 4713");
        CHECK(strstr(txt, "auth-anonymous") == NULL,
              "drop-in forbids anonymous auth");
        CHECK(strstr(txt, "auth-ip-acl") == NULL,
              "drop-in does not bypass cookie auth by IP ACL");
        CHECK(strstr(txt, "Managed by XENUS") != NULL,
              "drop-in carries managed marker");
        CHECK(strstr(txt, "module-aaudio-sink") == NULL,
              "drop-in falls back without AAudio module");
    }

    snprintf(profile, sizeof(profile), "%s/profile.d/%s", root,
             "zz-xenus-pulseaudio.sh");
    txt = read_text(profile);
    CHECK(txt != NULL, "login profile override created");
    if (txt) {
        CHECK(strstr(txt, "export PULSE_SERVER='tcp:127.0.0.1:4713'") != NULL,
              "profile overrides proot-distro PULSE_SERVER");
        CHECK(strstr(txt, "export PULSE_COOKIE=") != NULL,
              "profile exports shared cookie path");
        CHECK(strstr(txt, cookie) != NULL,
              "profile cookie path matches Termux cookie");
        CHECK(strstr(txt, "Managed by XENUS") != NULL,
              "profile carries managed marker");
    }

    /* Managed files may be refreshed when their content changes. */
    if (txt) {
        write_text(profile, "# Managed by XENUS: stale\n", 0644);
        CHECK(xenus_audio_bridge_init() == 1,
              "re-init refreshes managed profile");
        txt = read_text(profile);
        CHECK(txt && strstr(txt, "tcp:127.0.0.1:4713") != NULL,
              "stale managed profile replaced");
    }

    xenus_audio_bridge_shutdown();
    CHECK(strstr(xenus_audio_bridge_status(), "stopped") != NULL,
          "shutdown resets status");
    CHECK(xenus_audio_bridge_server()[0] == '\0',
          "shutdown clears ready server");
}

static void test_foreign_files_untouched(void)
{
    char base[] = "/tmp/xenus-audio-foreign-XXXXXX";
    char root[256], prefix[400], home[400], path[700];
    const char *orig_drop = "# foreign drop-in\nexit\n";
    const char *orig_prof = "# foreign profile\nexport FOO=1\n";

    if (!mkdtemp(base)) {
        CHECK(0, "foreign sandbox mkdtemp");
        return;
    }
    snprintf(root, sizeof(root), "%s", base);
    snprintf(prefix, sizeof(prefix), "%s/files/usr", root);
    snprintf(home, sizeof(home), "%s/files/home", root);
    make_sandbox(root, prefix, home);
    snprintf(path, sizeof(path), "%s/etc/pulse/default.pa.d", prefix);
    mkdir_p(path, 0755);
    snprintf(path, sizeof(path),
             "%s/etc/pulse/default.pa.d/10-xenus-proot-bridge.pa", prefix);
    write_text(path, orig_drop, 0644);
    snprintf(path, sizeof(path), "%s/profile.d/zz-xenus-pulseaudio.sh", root);
    write_text(path, orig_prof, 0644);

    setenv("XENUS_TERMUX_PREFIX", prefix, 1);
    setenv("XENUS_TERMUX_HOME", home, 1);
    snprintf(path, sizeof(path), "%s/profile.d", root);
    setenv("XENUS_AUDIO_BRIDGE_PROFILE_DIR", path, 1);
    CHECK(xenus_audio_bridge_init() == 1,
          "bridge still ready when foreign config files exist");
    snprintf(path, sizeof(path),
             "%s/etc/pulse/default.pa.d/10-xenus-proot-bridge.pa", prefix);
    CHECK(read_text(path) && strcmp(read_text(path), orig_drop) == 0,
          "foreign PulseAudio drop-in is not overwritten");
    snprintf(path, sizeof(path), "%s/profile.d/zz-xenus-pulseaudio.sh", root);
    CHECK(read_text(path) && strcmp(read_text(path), orig_prof) == 0,
          "foreign profile override is not overwritten");
    xenus_audio_bridge_shutdown();
}

static void test_missing_cookie(void)
{
    char base[] = "/tmp/xenus-audio-nocookie-XXXXXX";
    char root[256], prefix[400], home[400], path[700];

    if (!mkdtemp(base)) {
        CHECK(0, "no-cookie sandbox mkdtemp");
        return;
    }
    snprintf(root, sizeof(root), "%s", base);
    snprintf(prefix, sizeof(prefix), "%s/files/usr", root);
    snprintf(home, sizeof(home), "%s/files/home", root);
    make_sandbox(root, prefix, home);
    snprintf(path, sizeof(path), "%s/.config/pulse/cookie", home);
    unlink(path);
    snprintf(path, sizeof(path), "%s/bin/pulseaudio", prefix);
    write_text(path, "#!/bin/sh\nexit 0\n", 0700);
    setenv("XENUS_TERMUX_PREFIX", prefix, 1);
    setenv("XENUS_TERMUX_HOME", home, 1);
    snprintf(path, sizeof(path), "%s/profile.d", root);
    setenv("XENUS_AUDIO_BRIDGE_PROFILE_DIR", path, 1);
    CHECK(xenus_audio_bridge_init() == -1,
          "missing cookie is reported as not ready");
    CHECK(strstr(xenus_audio_bridge_status(), "cookie is missing") != NULL,
          "missing cookie status is explicit");
    xenus_audio_bridge_shutdown();
}

static void test_aaudio_preferred(const char *self)
{
    char base[] = "/tmp/xenus-audio-aaudio-XXXXXX";
    char root[256], prefix[400], home[400];
    char helper[500], moddir[550], mod[650], args[650], pidfile[650];
    char pulsecfg[650];
    char *txt;
    int listener, pid = 0;

    if (!mkdtemp(base)) {
        CHECK(0, "AAudio sandbox mkdtemp");
        return;
    }
    snprintf(root, sizeof(root), "%s", base);
    snprintf(prefix, sizeof(prefix), "%s/files/usr", root);
    snprintf(home, sizeof(home), "%s/files/home", root);
    make_sandbox(root, prefix, home);
    snprintf(moddir, sizeof(moddir), "%s/lib/pulseaudio/modules", prefix);
    mkdir_p(moddir, 0755);
    snprintf(mod, sizeof(mod), "%s/module-aaudio-sink.so", moddir);
    write_text(mod, "fake module\n", 0700);
    snprintf(pulsecfg, sizeof(pulsecfg), "%s/etc/pulse/default.pa", prefix);
    {
        char cfg[900];

        snprintf(cfg, sizeof(cfg),
                 "load-module module-native-protocol-unix\n"
                 ".include %s/etc/pulse/default.pa.d\n"
                 "load-module module-suspend-on-idle\n"
                 "load-module module-sles-sink\n"
                 "#load-module module-aaudio-sink\n",
                 prefix);
        write_text(pulsecfg, cfg, 0644);
    }
    snprintf(args, sizeof(args), "%s/helper.args", root);
    snprintf(pidfile, sizeof(pidfile), "%s/fake-daemon.pid", root);
    snprintf(helper, sizeof(helper), "%s/bin/pulseaudio", prefix);
    write_text(helper,
               "#!/bin/sh\n"
               "printf '%s\\n' \"$@\" >> \"$XENUS_AUDIO_TEST_ARGS\"\n"
               "if [ \"$1\" = \"--kill\" ]; then\n"
               "    kill -USR1 \"$PPID\"\n"
               "elif [ \"$1\" = \"--start\" ]; then\n"
               "    \"$XENUS_AUDIO_TEST_SELF\" --fake-daemon &\n"
               "    printf '%s\\n' \"$!\" > \"$XENUS_AUDIO_TEST_PID\"\n"
               "fi\n"
               "exit 0\n",
               0700);

    listener = open_test_listener();
    if (listener < 0) {
        /* A real daemon owns the bridge port; do not kill it in a unit test. */
        return;
    }
    g_listener_fd = listener;
    signal(SIGUSR1, on_usr1);
    setenv("XENUS_TERMUX_PREFIX", prefix, 1);
    setenv("XENUS_TERMUX_HOME", home, 1);
    snprintf(mod, sizeof(mod), "%s/profile.d", root);
    setenv("XENUS_AUDIO_BRIDGE_PROFILE_DIR", mod, 1);
    setenv("XENUS_AUDIO_BRIDGE_TIMEOUT_MS", "2000", 1);
    setenv("XENUS_AUDIO_TEST_ARGS", args, 1);
    setenv("XENUS_AUDIO_TEST_PID", pidfile, 1);
    setenv("XENUS_AUDIO_TEST_SELF", self, 1);
    unlink(args);
    unlink(pidfile);

    CHECK(xenus_audio_bridge_init() == 1,
          "AAudio config reloads an existing daemon and becomes ready");
    txt = read_text(args);
    CHECK(txt && strstr(txt, "--kill") != NULL,
          "reload stops the existing daemon once");
    CHECK(txt && strstr(txt, "--start") != NULL,
          "reload starts the daemon with the new config");
    CHECK(txt && strstr(txt, "-n") != NULL &&
              strstr(txt, "xenus-default.pa") != NULL,
          "reload starts the daemon with the managed config");
    snprintf(mod, sizeof(mod), "%s/etc/pulse/xenus-default.pa", prefix);
    txt = read_text(mod);
    CHECK(txt && strstr(txt, "#load-module module-sles-sink # disabled by XENUS") != NULL,
          "managed config disables the silent OpenSL ES sink");
    CHECK(txt && strstr(txt, "\nload-module module-sles-sink") == NULL &&
              strstr(txt, ".include") != NULL,
          "managed config keeps the drop-in include");
    CHECK(txt && strstr(txt, "#load-module module-suspend-on-idle # disabled by XENUS") != NULL &&
              strstr(txt, "\nload-module module-suspend-on-idle") == NULL,
          "managed config disables idle suspend that wedges AAudio");
    snprintf(mod, sizeof(mod),
             "%s/etc/pulse/default.pa.d/10-xenus-proot-bridge.pa", prefix);
    txt = read_text(mod);
    CHECK(txt && strstr(txt, "load-module module-aaudio-sink") != NULL,
          "drop-in loads AAudio when the Termux module exists");
    CHECK(txt && strstr(txt, "set-default-sink AAudio_sink") != NULL,
          "AAudio is selected as the default sink");
    CHECK(txt && strstr(txt, "listen=127.0.0.1") != NULL &&
              strstr(txt, "port=4713") != NULL,
          "AAudio drop-in keeps the loopback bridge");
    {
        const char *aa = txt ? strstr(txt, "load-module module-aaudio-sink") : NULL;
        const char *tcp = txt ? strstr(txt, "load-module module-native-protocol-tcp") : NULL;

        CHECK(aa && tcp && aa < tcp,
              "AAudio loads before the bridge port opens");
    }
    txt = read_text(pidfile);
    if (txt)
        pid = atoi(txt);
    xenus_audio_bridge_shutdown();
    signal(SIGUSR1, SIG_DFL);

    /* Drop-in/socket only grew: the new daemon already has the bridge. */
    setenv("XENUS_AUDIO_BRIDGE_TIMEOUT_MS", "100", 1);
    unlink(args);
    CHECK(xenus_audio_bridge_init() == 1,
          "second init reuses the already configured daemon");
    txt = read_text(args);
    CHECK(txt == NULL, "unchanged config does not restart the daemon");
    xenus_audio_bridge_shutdown();
    if (pid > 0) {
        struct timespec ts = {0, 100000000L};

        kill(pid, SIGTERM);
        nanosleep(&ts, NULL);
        kill(pid, SIGKILL);
    }
}

static void test_stale_daemon_restart(const char *self)
{
    char base[] = "/tmp/xenus-audio-stale-XXXXXX";
    char root[256], prefix[400], home[400], helper[500], args[650];
    char pidfile[650];
    char *txt;
    int listener, pid = 0;
    pid_t decoy = 0;

    if (!mkdtemp(base)) {
        CHECK(0, "stale-daemon sandbox mkdtemp");
        return;
    }
    snprintf(root, sizeof(root), "%s", base);
    snprintf(prefix, sizeof(prefix), "%s/files/usr", root);
    snprintf(home, sizeof(home), "%s/files/home", root);
    make_sandbox(root, prefix, home);

    listener = open_test_listener();
    if (listener < 0) {
        /* A real daemon owns the budget port; do not disturb it. */
        return;
    }
    close(listener); /* port now appears not listening, like a hung daemon */

    snprintf(args, sizeof(args), "%s/helper.args", root);
    snprintf(pidfile, sizeof(pidfile), "%s/fake-daemon.pid", root);
    snprintf(helper, sizeof(helper), "%s/bin/pulseaudio", prefix);
    /* First --start mimics pulseaudio --start refusing because a stale
     * daemon holds the PID/port; the retry after --kill starts a listener. */
    write_text(helper,
               "#!/bin/sh\n"
               "printf '%s\\n' \"$1\" >> \"$XENUS_AUDIO_TEST_ARGS\"\n"
               "if [ \"$1\" = \"--start\" ]; then\n"
               "    starts=$(grep -c '^--start$' \"$XENUS_AUDIO_TEST_ARGS\")\n"
               "    if [ \"$starts\" -ge 2 ]; then\n"
               "        \"$XENUS_AUDIO_TEST_SELF\" --fake-daemon &\n"
               "        printf '%s\\n' \"$!\" > \"$XENUS_AUDIO_TEST_PID\"\n"
               "    fi\n"
               "fi\n"
               "exit 0\n",
               0700);
    setenv("XENUS_TERMUX_PREFIX", prefix, 1);
    setenv("XENUS_TERMUX_HOME", home, 1);
    snprintf(root, sizeof(root), "%s/profile.d", base);
    setenv("XENUS_AUDIO_BRIDGE_PROFILE_DIR", root, 1);
    setenv("XENUS_AUDIO_BRIDGE_TIMEOUT_MS", "300", 1);
    setenv("XENUS_AUDIO_TEST_ARGS", args, 1);
    setenv("XENUS_AUDIO_TEST_PID", pidfile, 1);
    setenv("XENUS_AUDIO_TEST_SELF", self, 1);
    unlink(args);
    unlink(pidfile);
    decoy = fork();
    if (decoy == 0) {
        execl("/bin/sh", "sh", "-c", "sleep 3", "pulseaudio", "--start",
              "--exit-idle-time=-1", "xenus-default.pa", (char *)NULL);
        _exit(127);
    }
    CHECK(decoy > 0, "spawn decoy shell mentioning pulseaudio");
    {
        struct timespec ts = {0, 50000000L};

        nanosleep(&ts, NULL);
    }

    CHECK(xenus_audio_bridge_init() == 1,
          "stale unreachable daemon is killed and restarted");
    CHECK(decoy > 0 && kill(decoy, 0) == 0,
          "stale recovery ignores non-pulseaudio processes with matching args");
    CHECK(strstr(xenus_audio_bridge_status(), "ready") != NULL,
          "restarted daemon becomes ready");
    txt = read_text(args);
    CHECK(txt && strstr(txt, "--start\n--kill\n--start\n") != NULL,
          "bridge retries start only after killing the stale daemon");
    txt = read_text(pidfile);
    if (txt)
        pid = atoi(txt);
    xenus_audio_bridge_shutdown();
    if (pid > 0) {
        struct timespec ts = {0, 100000000L};

        kill(pid, SIGTERM);
        nanosleep(&ts, NULL);
        kill(pid, SIGKILL);
    }
    if (decoy > 0) {
        kill(decoy, SIGKILL);
        waitpid(decoy, NULL, 0);
    }
}

static int fake_daemon_main(void)
{
    int fd = open_test_listener();

    if (fd < 0)
        return 1;
    for (;;)
        pause();
}

int main(int argc, char **argv)
{
    char base[] = "/tmp/xenus-audio-XXXXXX";
    char root[256], prefix[400], home[400], self[1024];
    int listener;

    if (argc == 2 && strcmp(argv[1], "--fake-daemon") == 0)
        return fake_daemon_main();
    {
        ssize_t n = readlink("/proc/self/exe", self, sizeof(self) - 1);

        if (n > 0) {
            self[n] = '\0';
        } else {
            snprintf(self, sizeof(self), "%s", argv[0]);
        }
    }

    if (!mkdtemp(base)) {
        fprintf(stderr, "FAIL: mkdtemp\n");
        return 1;
    }
    snprintf(root, sizeof(root), "%s", base);
    snprintf(prefix, sizeof(prefix), "%s/files/usr", root);
    snprintf(home, sizeof(home), "%s/files/home", root);
    make_sandbox(root, prefix, home);
    snprintf(root, sizeof(root), "%s", base);
    {
        char helper[500];

        snprintf(helper, sizeof(helper), "%s/bin/pulseaudio", prefix);
        write_text(helper,
                   "#!/bin/sh\n"
                   "printf '%s\\n' \"$@\" > \"$XENUS_AUDIO_TEST_ARGS\"\n"
                   "exit 0\n",
                   0700);
    }

    listener = open_test_listener();
    CHECK(listener >= 0 || listener == -2,
          "test listener bound or an existing listener is present");

    test_non_termux();
    test_invalid_helpers(root);
    test_ready_bridge(root, prefix, home);
    test_foreign_files_untouched();
    test_missing_cookie();

    if (listener >= 0) {
        close(listener);
        listener = -1;
    }
    test_stale_daemon_restart(self);
    test_aaudio_preferred(self);
    printf("audio_bridge_test: %d checks, %d failures\n", checks, fails);
    return fails ? 1 : 0;
}
