/*
 * Native multimedia engine tests (C ABI against rust/media).
 *
 * Verifies extension classification, probing, image decoding to BGRA, video
 * playback frame delivery, pause/resume, seek, audio spawn path, and hostile
 * path rejection. Fixtures are generated with the same FFmpeg backend the
 * engine requires; no shell is used (fork/execvp directly).
 */
#include <xenus/media.h>

#include <arpa/inet.h>
#include <errno.h>
#include <netinet/in.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static int failures;

#define CHECK(cond, msg) do { \
        if (!(cond)) { \
            fprintf(stderr, "FAIL: %s (%s:%d)\n", msg, __FILE__, __LINE__); \
            failures++; \
        } \
    } while (0)

static int run_argv(char *const argv[])
{
    pid_t pid = fork();
    int status = 0;

    if (pid < 0)
        return -1;
    if (pid == 0) {
        execvp(argv[0], argv);
        _exit(127);
    }
    if (waitpid(pid, &status, 0) < 0)
        return -1;
    if (!WIFEXITED(status) || WEXITSTATUS(status) != 0)
        return -1;
    return 0;
}

static double now_sec(void)
{
    struct timespec ts;

    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec + (double)ts.tv_nsec / 1e9;
}

static int expect_kind(const char *path, int kind)
{
    int got = xenus_media_kind_for_path(path);

    if (got != kind) {
        fprintf(stderr, "kind mismatch for %s: got %d want %d\n",
                path, got, kind);
        return -1;
    }
    return 0;
}

static void test_classification(void)
{
    CHECK(expect_kind("/tmp/a.png", XENUS_MEDIA_KIND_IMAGE) == 0, "png kind");
    CHECK(expect_kind("/tmp/a.JPG", XENUS_MEDIA_KIND_IMAGE) == 0, "JPG kind");
    CHECK(expect_kind("/tmp/a.jpeg", XENUS_MEDIA_KIND_IMAGE) == 0, "jpeg kind");
    CHECK(expect_kind("/tmp/a.webp", XENUS_MEDIA_KIND_IMAGE) == 0, "webp kind");
    CHECK(expect_kind("/tmp/a.gif", XENUS_MEDIA_KIND_IMAGE) == 0, "gif kind");
    CHECK(expect_kind("/tmp/a.mp4", XENUS_MEDIA_KIND_VIDEO) == 0, "mp4 kind");
    CHECK(expect_kind("/tmp/a.MKV", XENUS_MEDIA_KIND_VIDEO) == 0, "MKV kind");
    CHECK(expect_kind("/tmp/a.webm", XENUS_MEDIA_KIND_VIDEO) == 0, "webm kind");
    CHECK(expect_kind("/tmp/a.mp3", XENUS_MEDIA_KIND_AUDIO) == 0, "mp3 kind");
    CHECK(expect_kind("/tmp/a.flac", XENUS_MEDIA_KIND_AUDIO) == 0, "flac kind");
    CHECK(expect_kind("/tmp/a.wav", XENUS_MEDIA_KIND_AUDIO) == 0, "wav kind");
    CHECK(expect_kind("/tmp/a.ogg", XENUS_MEDIA_KIND_AUDIO) == 0, "ogg kind");
    CHECK(expect_kind("/tmp/a.txt", XENUS_MEDIA_KIND_NONE) == 0, "txt none");
    CHECK(xenus_media_kind_for_path(NULL) == XENUS_MEDIA_KIND_NONE,
          "NULL path none");
}

static void test_bad_inputs(const char *dir)
{
    XenusMediaInfo info;
    char dirpath[512], missing[512], garbage[512], rel[512];
    unsigned char *pix = NULL;
    int w = 0, h = 0;
    FILE *f;

    CHECK(xenus_media_backend() != NULL && xenus_media_backend()[0] != 0,
          "backend string");
    CHECK(strstr(xenus_media_backend(), "FFmpeg") != NULL,
          "backend names FFmpeg");
    CHECK(xenus_media_hwaccel_status() != NULL &&
          xenus_media_hwaccel_status()[0] != 0, "hwaccel status string");

    snprintf(dirpath, sizeof(dirpath), "%s", dir);
    snprintf(missing, sizeof(missing), "%s/does-not-exist.mp4", dir);
    snprintf(garbage, sizeof(garbage), "%s/garbage.png", dir);
    snprintf(rel, sizeof(rel), "relative.png");

    memset(&info, 0xAA, sizeof(info));
    CHECK(xenus_media_probe(missing, &info) == -1, "missing path probe fails");
    CHECK(info.kind == XENUS_MEDIA_KIND_NONE, "failed probe kind none");
    CHECK(info.error[0] != '\0', "failed probe error message");

    memset(&info, 0, sizeof(info));
    CHECK(xenus_media_probe(dirpath, &info) == -1,
          "directory probe rejected");
    CHECK(info.error[0] != '\0', "directory probe error message");

    memset(&info, 0, sizeof(info));
    CHECK(xenus_media_probe(rel, &info) == -1,
          "relative path probe rejected");
    CHECK(xenus_media_probe(NULL, &info) == -1, "NULL probe rejected");
    CHECK(xenus_media_probe(garbage, NULL) == -1, "NULL out rejected");

    f = fopen(garbage, "wb");
    CHECK(f != NULL, "create garbage fixture");
    if (f) {
        fwrite("this is not an image or video", 1, 29, f);
        fclose(f);
    }
    memset(&info, 0, sizeof(info));
    CHECK(xenus_media_probe(garbage, &info) == -1, "garbage probe fails");
    CHECK(info.error[0] != '\0', "garbage probe error message");
    CHECK(xenus_media_image_load(garbage, 64, 64, &pix, &w, &h) == -1,
          "garbage image load fails");
    CHECK(pix == NULL && w == 0 && h == 0, "failed image load clears outputs");
    CHECK(xenus_media_last_error()[0] != '\0', "failed load last_error");
    unlink(garbage);
}

static int generate_fixtures(const char *dir, char *png, size_t png_n,
                             char *mp4, size_t mp4_n,
                             char *avmp4, size_t avmp4_n,
                             char *wav, size_t wav_n)
{
    char col[600];

    snprintf(png, png_n, "%s/sample.png", dir);
    snprintf(mp4, mp4_n, "%s/sample.mp4", dir);
    snprintf(avmp4, avmp4_n, "%s/sample-av.mp4", dir);
    snprintf(wav, wav_n, "%s/sample.wav", dir);

    snprintf(col, sizeof(col), "color=c=0x3366cc:s=64x48:d=1");
    {
        char *argv[] = {
            "ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", col,
            "-frames:v", "1", png, NULL
        };

        if (run_argv(argv) != 0)
            return -1;
    }
    {
        /* Silent video so frame delivery is testable on hosts without a
         * PulseAudio server; audio is covered separately. */
        char *argv[] = {
            "ffmpeg", "-v", "error", "-y", "-f", "lavfi",
            "-i", "testsrc=size=96x64:rate=10:duration=1",
            "-c:v", "mpeg4", "-pix_fmt", "yuv420p", "-an", mp4, NULL
        };

        if (run_argv(argv) != 0)
            return -1;
    }
    {
        char *argv[] = {
            "ffmpeg", "-v", "error", "-y",
            "-f", "lavfi", "-i", "testsrc=size=96x64:rate=10:duration=1",
            "-f", "lavfi", "-i", "sine=frequency=440:duration=1",
            "-c:v", "mpeg4", "-pix_fmt", "yuv420p", "-c:a", "aac",
            "-shortest", avmp4, NULL
        };

        if (run_argv(argv) != 0)
            return -1;
    }
    {
        char *argv[] = {
            "ffmpeg", "-v", "error", "-y", "-f", "lavfi",
            "-i", "sine=frequency=440:duration=1",
            "-c:a", "pcm_s16le", wav, NULL
        };

        if (run_argv(argv) != 0)
            return -1;
    }
    return 0;
}

static void test_probe_and_image(const char *png, const char *mp4,
                                 const char *wav)
{
    XenusMediaInfo info;
    unsigned char *pix = NULL;
    int w = 0, h = 0;

    memset(&info, 0, sizeof(info));
    CHECK(xenus_media_probe(png, &info) == 0, "png probe ok");
    CHECK(info.kind == XENUS_MEDIA_KIND_IMAGE, "png probe kind image");
    CHECK(info.width == 64 && info.height == 48, "png probe dimensions");
    CHECK(info.has_video == 1 && info.has_audio == 0, "png streams");
    CHECK(info.video_codec[0] != '\0', "png codec reported");

    CHECK(xenus_media_image_load(png, 32, 32, &pix, &w, &h) == 0,
          "png image load");
    CHECK(pix != NULL, "png pixels returned");
    CHECK(w > 0 && h > 0 && w <= 32 && h <= 32, "png fitted dimensions");
    if (pix && w > 0 && h > 0) {
        size_t bytes = (size_t)w * (size_t)h * 4;
        size_t i;
        int nonzero = 0;

        for (i = 0; i < bytes; i++)
            if (pix[i] != 0) {
                nonzero = 1;
                break;
            }
        CHECK(nonzero, "png pixels are not all zero");
        /* Source is bluish (B > G > R); swscale rounding is allowlisted. */
        CHECK(pix[0] > pix[1] && pix[1] > pix[2] &&
              pix[0] >= 0xc0 && pix[0] <= 0xd4 &&
              pix[2] >= 0x28 && pix[2] <= 0x40,
              "png BGRA channel order");
        CHECK(pix[3] == 0xff, "png alpha opaque");
    }
    xenus_media_image_free(pix, w, h);
    pix = NULL;
    xenus_media_image_free(pix, w, h); /* NULL free must be a no-op */

    memset(&info, 0, sizeof(info));
    CHECK(xenus_media_probe(mp4, &info) == 0, "mp4 probe ok");
    CHECK(info.kind == XENUS_MEDIA_KIND_VIDEO, "mp4 kind video");
    CHECK(info.width == 96 && info.height == 64, "mp4 dimensions");
    CHECK(info.has_video == 1 && info.has_audio == 0, "mp4 silent streams");
    CHECK(info.duration > 0.4 && info.duration < 3.0, "mp4 duration");

    memset(&info, 0, sizeof(info));
    CHECK(xenus_media_probe(wav, &info) == 0, "wav probe ok");
    CHECK(info.kind == XENUS_MEDIA_KIND_AUDIO, "wav kind audio");
    CHECK(info.has_audio == 1 && info.has_video == 0, "wav streams");
    CHECK(info.duration > 0.4 && info.duration < 3.0, "wav duration");
}

static void test_ignored_sigchld(const char *png, const char *mp4)
{
    struct sigaction ign, old;
    XenusMediaInfo info;
    unsigned char *pix = NULL;
    int w = 0, h = 0;
    int fw = 0, fh = 0;
    uint64_t serial = 0;
    double deadline;
    int got_frame = 0, ended = 0, errored = 0;

    /* The XENUS WM installs SIGCHLD=SIG_IGN for fire-and-forget app
     * spawning. The media engine must still probe/decode synchronously and
     * observe playback completion in that environment. */
    memset(&ign, 0, sizeof(ign));
    ign.sa_handler = SIG_IGN;
    sigemptyset(&ign.sa_mask);
    if (sigaction(SIGCHLD, &ign, &old) != 0) {
        CHECK(0, "install SIGCHLD ignore");
        return;
    }
    memset(&info, 0, sizeof(info));
    CHECK(xenus_media_probe(png, &info) == 0,
          "probe works with SIGCHLD ignored");
    CHECK(xenus_media_image_load(png, 32, 32, &pix, &w, &h) == 0,
          "image decode works with SIGCHLD ignored");
    xenus_media_image_free(pix, w, h);

    CHECK(xenus_media_play_start(mp4, XENUS_MEDIA_KIND_VIDEO, 160, 120) == 0,
          "video start works with SIGCHLD ignored");
    deadline = now_sec() + 6.0;
    while (now_sec() < deadline) {
        struct timespec ts = { 0, 20000000 };

        xenus_media_tick();
        if (xenus_media_frame(&fw, &fh, &serial) && fw > 0 && fh > 0)
            got_frame = 1;
        if (xenus_media_play_state() == XENUS_MEDIA_PLAY_ENDED) {
            ended = 1;
            break;
        }
        if (xenus_media_play_state() == XENUS_MEDIA_PLAY_ERROR) {
            errored = 1;
            break;
        }
        nanosleep(&ts, NULL);
    }
    CHECK(got_frame, "video frames arrive with SIGCHLD ignored");
    CHECK(ended && !errored, "video reaches ENDED with SIGCHLD ignored");
    xenus_media_play_stop();
    sigaction(SIGCHLD, &old, NULL);
}

static void test_video_playback(const char *mp4)
{
    int fd, fw = 0, fh = 0;
    uint64_t serial = 0, last_serial = 0;
    int got_frame = 0;
    int paused_once = 0;
    int ended = 0, errored = 0;
    double deadline;
    int rc;

    rc = xenus_media_play_start(mp4, XENUS_MEDIA_KIND_VIDEO, 160, 120);
    CHECK(rc == 0, "video play_start");
    if (rc != 0)
        return;
    CHECK(xenus_media_play_state() == XENUS_MEDIA_PLAY_PLAYING,
          "video starts playing");
    CHECK(xenus_media_play_duration() > 0.4, "video duration available");

    deadline = now_sec() + 6.0;
    while (now_sec() < deadline) {
        fd = xenus_media_poll_fd();
        if (fd >= 0) {
            struct pollfd pfd = { fd, POLLIN, 0 };
            (void)poll(&pfd, 1, 40);
        } else {
            struct timespec ts = { 0, 20000000 };
            nanosleep(&ts, NULL);
        }
        xenus_media_tick();
        {
            const unsigned char *fr = xenus_media_frame(&fw, &fh, &serial);

            if (fr && fw > 0 && fh > 0) {
                got_frame = 1;
                if (serial != last_serial) {
                    CHECK(serial > last_serial, "frame serial advances");
                    last_serial = serial;
                }
            }
        }
        if (!paused_once && xenus_media_play_state() == XENUS_MEDIA_PLAY_PLAYING) {
            int ns = xenus_media_play_toggle_pause();

            CHECK(ns == XENUS_MEDIA_PLAY_PAUSED, "toggle pause -> paused");
            xenus_media_tick();
            CHECK(xenus_media_play_state() == XENUS_MEDIA_PLAY_PAUSED,
                  "paused state sticks");
            ns = xenus_media_play_toggle_pause();
            CHECK(ns == XENUS_MEDIA_PLAY_PLAYING, "toggle resume -> playing");
            CHECK(xenus_media_play_seek(0.0) == 0, "seek to 0 succeeds");
            CHECK(xenus_media_play_state() == XENUS_MEDIA_PLAY_PLAYING,
                  "seek keeps playing");
            paused_once = 1;
        }
        if (xenus_media_play_state() == XENUS_MEDIA_PLAY_ENDED) {
            ended = 1;
            break;
        }
        if (xenus_media_play_state() == XENUS_MEDIA_PLAY_ERROR) {
            errored = 1;
            break;
        }
    }
    CHECK(got_frame, "video delivered at least one frame");
    CHECK(ended && !errored, "video reached ENDED without error");
    CHECK(xenus_media_play_position() + 0.01 >=
          xenus_media_play_duration(), "ended position at duration");
    xenus_media_play_stop();
    CHECK(xenus_media_play_state() == XENUS_MEDIA_PLAY_STOPPED,
          "stop returns STOPPED");
    CHECK(xenus_media_play_start(mp4, XENUS_MEDIA_KIND_VIDEO, 160, 120) == 0,
          "video restarts");
    CHECK(xenus_media_play_stop() == 0, "second stop ok");
}

static void drain_until_done(double timeout, int *got_frame,
                             int *ended, int *errored)
{
    double deadline = now_sec() + timeout;

    *got_frame = 0;
    *ended = 0;
    *errored = 0;
    while (now_sec() < deadline) {
        int fd = xenus_media_poll_fd();

        if (fd >= 0) {
            struct pollfd pfd = { fd, POLLIN, 0 };
            (void)poll(&pfd, 1, 20);
        } else {
            struct timespec ts = { 0, 20000000 };
            nanosleep(&ts, NULL);
        }
        xenus_media_tick();
        {
            int fw = 0, fh = 0;
            uint64_t serial = 0;
            const unsigned char *fr = xenus_media_frame(&fw, &fh, &serial);

            if (fr && fw > 0 && fh > 0)
                *got_frame = 1;
        }
        if (xenus_media_play_state() == XENUS_MEDIA_PLAY_ENDED) {
            *ended = 1;
            break;
        }
        if (xenus_media_play_state() == XENUS_MEDIA_PLAY_ERROR) {
            *errored = 1;
            break;
        }
    }
}

/*
 * A broken or hung PulseAudio endpoint must not kill video playback:
 * fall back to the same video frames with audio muted, and expose the
 * muted state so the UI can report it instead of failing the player.
 */
static void test_video_audio_fallback(const char *avmp4)
{
    char saved[512] = "";
    const char *cur = getenv("PULSE_SERVER");
    char bad_uri[256];
    int had_saved = cur != NULL;

    if (cur)
        snprintf(saved, sizeof(saved), "%s", cur);

    snprintf(bad_uri, sizeof(bad_uri), "unix:/tmp/xenus-media-no-pulse-%ld",
             (long)getpid());
    unlink(bad_uri + 5);
    setenv("PULSE_SERVER", bad_uri, 1);
    {
        int got = 0, ended = 0, errored = 0;
        int rc = xenus_media_play_start(avmp4, XENUS_MEDIA_KIND_VIDEO,
                                        160, 120);

        CHECK(rc == 0, "audio video play_start with broken PulseAudio");
        if (rc == 0) {
            CHECK(xenus_media_play_audio_muted() == 0,
                  "audio is attempted before fallback");
            drain_until_done(6.0, &got, &ended, &errored);
            CHECK(got, "video frames still arrive without PulseAudio");
            CHECK(ended && !errored,
                  "video finishes muted instead of reporting fatal error");
            CHECK(xenus_media_play_audio_muted() == 1,
                  "broken PulseAudio fallback reports audio muted");
            CHECK(strcmp(xenus_media_last_error(), "no error") == 0,
                  "muted video fallback is not a fatal error");
            xenus_media_play_stop();
            CHECK(xenus_media_play_audio_muted() == 0,
                  "audio muted flag clears on stop");
        }
    }

    /* A listener that completes TCP connect but never answers the native
     * protocol reproduces a hung PulseAudio daemon (black video + no error
     * while FFmpeg waits for the audio handshake). */
    {
        int lfd = socket(AF_INET, SOCK_STREAM, 0);

        CHECK(lfd >= 0, "create hung PulseAudio socket");
        if (lfd >= 0) {
            struct sockaddr_in sa;
            socklen_t sl = sizeof(sa);
            int ok = 0;

            memset(&sa, 0, sizeof(sa));
            sa.sin_family = AF_INET;
            sa.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
            sa.sin_port = 0;
            if (bind(lfd, (struct sockaddr *)&sa, sizeof(sa)) == 0 &&
                listen(lfd, 1) == 0 &&
                getsockname(lfd, (struct sockaddr *)&sa, &sl) == 0)
                ok = 1;
            CHECK(ok, "bind hung PulseAudio listener");
            if (ok) {
                char uri[128];
                int got = 0, ended = 0, errored = 0;
                int rc;

                snprintf(uri, sizeof(uri), "tcp:127.0.0.1:%u",
                         (unsigned)ntohs(sa.sin_port));
                setenv("PULSE_SERVER", uri, 1);
                rc = xenus_media_play_start(avmp4, XENUS_MEDIA_KIND_VIDEO,
                                            160, 120);
                CHECK(rc == 0,
                      "audio video play_start with hung PulseAudio");
                if (rc == 0) {
                    CHECK(xenus_media_play_audio_muted() == 0,
                          "hung PulseAudio starts with audio attempted");
                    drain_until_done(7.0, &got, &ended, &errored);
                    CHECK(got, "video frames arrive after hung audio timeout");
                    CHECK(ended && !errored,
                          "video finishes muted after hung audio timeout");
                    CHECK(xenus_media_play_audio_muted() == 1,
                          "hung PulseAudio fallback reports audio muted");
                    CHECK(strcmp(xenus_media_last_error(), "no error") == 0,
                          "hung audio timeout is not a fatal error");
                    xenus_media_play_stop();
                }
            }
            close(lfd);
        }
    }

    if (had_saved)
        setenv("PULSE_SERVER", saved, 1);
    else
        unsetenv("PULSE_SERVER");
}

static void test_audio_and_mismatch(const char *wav)
{
    int rc;
    double deadline;

    CHECK(xenus_media_play_start(wav, XENUS_MEDIA_KIND_VIDEO, 320, 200) == -1,
          "kind mismatch rejected");
    CHECK(xenus_media_last_error()[0] != '\0', "mismatch error reported");
    CHECK(xenus_media_play_start(NULL, XENUS_MEDIA_KIND_AUDIO, 320, 200) == -1,
          "NULL playback path rejected");
    rc = xenus_media_play_start(wav, XENUS_MEDIA_KIND_AUDIO, 320, 200);
    CHECK(rc == 0, "audio play_start spawns backend");

    if (rc == 0) {
        /* On hosts without PulseAudio the child exits with an honest ERROR;
         * with the Termux bridge / Pulse server it reaches ENDED. */
        deadline = now_sec() + 3.0;
        while (now_sec() < deadline) {
            int st;

            xenus_media_tick();
            st = xenus_media_play_state();
            if (st == XENUS_MEDIA_PLAY_ENDED ||
                st == XENUS_MEDIA_PLAY_ERROR)
                break;
            {
                struct timespec ts = { 0, 30000000 };
                nanosleep(&ts, NULL);
            }
        }
        {
            int st = xenus_media_play_state();

            CHECK(st == XENUS_MEDIA_PLAY_ENDED ||
                  st == XENUS_MEDIA_PLAY_ERROR,
                  "audio playback ends or reports honest error");
            if (st == XENUS_MEDIA_PLAY_ERROR)
                CHECK(xenus_media_last_error()[0] != '\0',
                      "audio backend error is reported");
        }
        xenus_media_play_stop();
    }
    CHECK(xenus_media_play_toggle_pause() == -1,
          "toggle without playback returns -1");
    CHECK(xenus_media_play_seek(1.0) == -1, "seek without playback returns -1");
    CHECK(xenus_media_poll_fd() == -1, "no poll fd without playback");
    CHECK(xenus_media_timeout_ms() == -1, "no timeout without playback");
}

int main(void)
{
    char dir[256], png[512], mp4[512], avmp4[512], wav[512];

    snprintf(dir, sizeof(dir), "/tmp/xenus-media-test-%ld", (long)getpid());
    if (mkdir(dir, 0700) != 0) {
        fprintf(stderr, "cannot create %s: %s\n", dir, strerror(errno));
        return 2;
    }
    test_classification();
    test_bad_inputs(dir);
    if (generate_fixtures(dir, png, sizeof(png), mp4, sizeof(mp4),
                          avmp4, sizeof(avmp4), wav, sizeof(wav)) != 0) {
        fprintf(stderr, "cannot generate media fixtures with ffmpeg\n");
        rmdir(dir);
        return 2;
    }
    test_probe_and_image(png, mp4, wav);
    test_ignored_sigchld(png, mp4);
    test_video_playback(mp4);
    test_video_audio_fallback(avmp4);
    test_audio_and_mismatch(wav);

    xenus_media_play_stop();
    unlink(png);
    unlink(mp4);
    unlink(avmp4);
    unlink(wav);
    rmdir(dir);

    if (failures) {
        fprintf(stderr, "media_api_test: %d failure(s)\n", failures);
        return 1;
    }
    printf("media_api_test: all checks passed\n");
    return 0;
}
