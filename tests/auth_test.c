/*
 * Focused XENUS authentication tests.
 *
 * Non-destructive: every scenario gets its own mkdtemp HOME under /tmp.
 * Verifies the real yescrypt/libcrypt path, .auth/.recovery permissions,
 * malformed/symlinked verifier rejection, input bounds, throttling,
 * persistence across re-init, recovery, change and disable flows.
 */
#define _XOPEN_SOURCE 700
#include <xenus/ucore.h>

#include <errno.h>
#include <fcntl.h>
#include <ftw.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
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

static char roots[16][256];
static int root_count;

static void sleep_ms(int ms)
{
    struct timespec ts;

    ts.tv_sec = ms / 1000;
    ts.tv_nsec = (long)(ms % 1000) * 1000000L;
    nanosleep(&ts, NULL);
}

static int fresh_home(char *out, size_t size)
{
    char *dir;

    if (root_count >= (int)(sizeof(roots) / sizeof(roots[0])))
        return -1;

    snprintf(out, size, "/tmp/xenus-authXXXXXX");
    dir = mkdtemp(out);
    if (!dir)
        return -1;

    {
        size_t n = strlen(out);

        if (n >= sizeof(roots[0]))
            n = sizeof(roots[0]) - 1;
        memcpy(roots[root_count], out, n);
        roots[root_count][n] = '\0';
    }
    root_count++;
    setenv("HOME", out, 1);
    return 0;
}

static int remove_entry(const char *path, const struct stat *st,
                        int type, struct FTW *ftw)
{
    (void)st;
    (void)type;
    (void)ftw;
    return remove(path);
}

static void cleanup_homes(void)
{
    int i;

    for (i = 0; i < root_count; i++)
        if (nftw(roots[i], remove_entry, 16, FTW_DEPTH | FTW_PHYS) != 0)
            fprintf(stderr, "warning: cleanup failed for %s\n", roots[i]);
}

static void path_in_home(char *out, size_t size, const char *leaf)
{
    snprintf(out, size, "%s/.config/xenus/%s", getenv("HOME"), leaf);
}

static int read_text(const char *path, char *out, size_t size)
{
    FILE *f = fopen(path, "rb");
    size_t got;

    if (!f)
        return -1;
    got = fread(out, 1, size - 1, f);
    fclose(f);
    out[got] = '\0';
    return 0;
}

static void write_text(const char *path, const char *text, mode_t mode)
{
    int fd = open(path, O_WRONLY | O_CREAT | O_TRUNC, mode);

    if (fd >= 0) {
        (void)!write(fd, text, strlen(text));
        close(fd);
        chmod(path, mode);
    }
}

static int file_mode(const char *path)
{
    struct stat st;

    if (stat(path, &st) != 0)
        return -1;
    return (int)(st.st_mode & 07777);
}

static int exists(const char *path)
{
    return access(path, F_OK) == 0;
}

/* ----------------------------------------------------------- scenarios -- */

static void test_set_and_verify(void)
{
    char home[256], auth[600], text[1024];
    const char *pw = "CorrectHorse9";

    CHECK_INT(fresh_home(home, sizeof(home)), 0, "home");
    (void)home;
    CHECK_INT(xenus_auth_init(), 0, "init without verifier");
    CHECK_INT(xenus_auth_enabled(), 0, "auth disabled initially");
    CHECK_INT(xenus_auth_verify(pw), -1, "verify without verifier");
    CHECK_INT(xenus_auth_set_password("short"), -1, "reject short password");

    CHECK_INT(xenus_auth_set_password(pw), 0, "set password");
    CHECK_INT(xenus_auth_enabled(), 1, "auth enabled");
    CHECK_INT(xenus_auth_locked(), 0, "unlocked after set");

    path_in_home(auth, sizeof(auth), ".auth");
    CHECK_INT(file_mode(auth), 0600, ".auth mode 0600");
    CHECK(read_text(auth, text, sizeof(text)) == 0, "read .auth");
    CHECK(strncmp(text, "$y$", 3) == 0, ".auth is yescrypt");
    CHECK(strstr(text, pw) == NULL, ".auth has no plaintext password");

    CHECK_INT(xenus_auth_verify(pw), 0, "verify correct password");
    CHECK_INT(xenus_auth_verify("WrongHorse9"), -1, "reject wrong password");
    CHECK(xenus_auth_retry_after_ms() > 0, "failure starts cooldown");
    CHECK_INT(xenus_auth_verify(pw), -1,
              "correct password rejected during cooldown");
    sleep_ms(180);
    CHECK_INT(xenus_auth_retry_after_ms(), 0, "cooldown expires");
    CHECK_INT(xenus_auth_verify(pw), 0, "correct password after cooldown");
    CHECK_INT(xenus_auth_retry_after_ms(), 0, "success clears failure state");
}

static void test_input_bounds(void)
{
    char home[256];
    char *longpw = malloc(1101);

    CHECK_INT(fresh_home(home, sizeof(home)), 0, "home");
    (void)home;
    CHECK_INT(xenus_auth_init(), 0, "init");
    CHECK_INT(xenus_auth_set_password("BoundsPass9"), 0, "set password");

    CHECK(longpw != NULL, "allocate long password");
    if (!longpw)
        return;
    memset(longpw, 'A', 1100);
    longpw[1100] = '\0';

    CHECK_INT(xenus_auth_verify(longpw), -1, "reject oversized password");
    CHECK_INT(xenus_auth_retry_after_ms(), 0,
              "oversized input rejected before hashing");
    CHECK_INT(xenus_auth_verify(NULL), -1, "reject NULL password");
    CHECK_INT(xenus_auth_set_password(longpw), -1,
              "reject oversized new password");
    free(longpw);
}

static void test_persistent_throttle(void)
{
    char home[256];

    CHECK_INT(fresh_home(home, sizeof(home)), 0, "home");
    (void)home;
    CHECK_INT(xenus_auth_init(), 0, "init");
    CHECK_INT(xenus_auth_set_password("PersistPass9"), 0, "set password");
    CHECK_INT(xenus_auth_verify("NoPersist9"), -1, "wrong password");

    CHECK_INT(xenus_auth_init(), 0, "re-init");
    CHECK_INT(xenus_auth_enabled(), 1, "verifier survives re-init");
    CHECK(xenus_auth_retry_after_ms() > 0,
          "cooldown persists across re-init");
    CHECK_INT(xenus_auth_verify("PersistPass9"), -1,
              "re-init does not bypass throttle");
}

static void test_storage_tampering(void)
{
    char home[256], auth[600], dir[600], target[600], link[600];
    char text[1024];

    /* Wrong permissions on .auth: fail closed. */
    CHECK_INT(fresh_home(home, sizeof(home)), 0, "home");
    (void)home;
    CHECK_INT(xenus_auth_init(), 0, "init");
    CHECK_INT(xenus_auth_set_password("TamperPass9"), 0, "set password");
    path_in_home(auth, sizeof(auth), ".auth");
    CHECK_INT(chmod(auth, 0644), 0, "loosen .auth mode");
    CHECK_INT(xenus_auth_init(), -1, "insecure .auth rejected");
    CHECK_INT(xenus_auth_enabled(), 0, "insecure .auth stays disabled");

    /* Symlinked verifier: O_NOFOLLOW must reject it. */
    CHECK_INT(fresh_home(home, sizeof(home)), 0, "home");
    CHECK_INT(xenus_auth_init(), 0, "init");
    CHECK_INT(xenus_auth_set_password("SymlinkPass9"), 0, "set password");
    path_in_home(auth, sizeof(auth), ".auth");
    path_in_home(target, sizeof(target), "target.hash");
    path_in_home(link, sizeof(link), "link.hash");
    CHECK(read_text(auth, text, sizeof(text)) == 0, "read real hash");
    write_text(target, text, 0600);
    CHECK_INT(unlink(auth), 0, "remove .auth");
    CHECK_INT(symlink(target, auth), 0, "plant symlink");
    CHECK_INT(xenus_auth_init(), -1, "symlinked .auth rejected");
    unlink(link);

    /* Malformed verifier content: fail closed. */
    CHECK_INT(fresh_home(home, sizeof(home)), 0, "home");
    CHECK_INT(xenus_auth_init(), 0, "init");
    path_in_home(auth, sizeof(auth), ".auth");
    write_text(auth, "not-a-yescrypt-hash\n", 0600);
    CHECK_INT(xenus_auth_init(), -1, "malformed .auth rejected");

    /* Insecure config directory is repaired to 0700 when possible. */
    CHECK_INT(fresh_home(home, sizeof(home)), 0, "home");
    CHECK_INT(xenus_auth_init(), 0, "init");
    path_in_home(dir, sizeof(dir), "");
    dir[strlen(dir) - 1] = '\0';
    CHECK_INT(chmod(dir, 0755), 0, "loosen config dir");
    CHECK_INT(xenus_auth_init(), 0, "init repairs directory");
    CHECK_INT(file_mode(dir), 0700, "config dir restored to 0700");

    /* A tampered failure file must not crash or bypass the verifier. */
    CHECK_INT(fresh_home(home, sizeof(home)), 0, "home");
    CHECK_INT(xenus_auth_init(), 0, "init");
    CHECK_INT(xenus_auth_set_password("StatePass9"), 0, "set password");
    path_in_home(auth, sizeof(auth), ".auth_fail");
    write_text(auth, "garbage\n", 0600);
    CHECK_INT(xenus_auth_init(), 0, "tampered fail state ignored");
    CHECK_INT(xenus_auth_verify("StatePass9"), 0,
              "tampered fail state cannot block the verifier");
}

static void test_change_and_disable(void)
{
    char home[256], auth[600];

    CHECK_INT(fresh_home(home, sizeof(home)), 0, "home");
    (void)home;
    CHECK_INT(xenus_auth_init(), 0, "init");
    CHECK_INT(xenus_auth_set_password("OldPassword9"), 0, "set old");

    CHECK_INT(xenus_auth_change_password("WrongOld9", "NewPassword9"), -1,
              "change rejects wrong old password");
    sleep_ms(180);
    CHECK_INT(xenus_auth_change_password("OldPassword9", "NewPassword9"), 0,
              "change with old password");
    CHECK_INT(xenus_auth_verify("OldPassword9"), -1, "old password gone");
    sleep_ms(180);
    CHECK_INT(xenus_auth_verify("NewPassword9"), 0, "new password works");
    CHECK_INT(xenus_auth_change_password("NewPassword9", "short"), -1,
              "change rejects short new password");

    CHECK_INT(xenus_auth_disable("WrongPassword9"), -1,
              "disable rejects wrong password");
    sleep_ms(180);
    CHECK_INT(xenus_auth_disable("NewPassword9"), 0, "disable with password");
    path_in_home(auth, sizeof(auth), ".auth");
    CHECK(!exists(auth), "disable removes verifier");
    CHECK_INT(xenus_auth_enabled(), 0, "disabled after removal");
    CHECK_INT(xenus_auth_verify("NewPassword9"), -1, "verify disabled");
}

static void test_recovery(void)
{
    char home[256], auth[600], recovery[600], backup[620];
    char key[65] = {0};
    char wrong[65];
    char text[1024];
    const char *pw = "RecoveryPass9";

    /* Wrong then correct recovery key. */
    CHECK_INT(fresh_home(home, sizeof(home)), 0, "home");
    (void)home;
    CHECK_INT(xenus_auth_init(), 0, "init");
    CHECK_INT(xenus_auth_set_password_recoverable(pw, key, sizeof(key)), 0,
              "set recoverable password");
    CHECK_INT((int)strlen(key), 64, "recovery key is 64 hex chars");
    CHECK_INT(xenus_auth_enabled(), 1, "recoverable auth enabled");

    path_in_home(auth, sizeof(auth), ".auth");
    snprintf(recovery, sizeof(recovery), "%s/.recovery", getenv("HOME"));
    CHECK(exists(auth) && exists(recovery), "both verifiers exist");
    CHECK_INT(file_mode(auth), 0600, "recoverable .auth mode");
    CHECK_INT(file_mode(recovery), 0600, ".recovery mode");
    CHECK(read_text(auth, text, sizeof(text)) == 0, "read recoverable .auth");
    CHECK(strstr(text, pw) == NULL, "recoverable .auth has no plaintext");
    CHECK(read_text(recovery, text, sizeof(text)) == 0, "read .recovery");
    CHECK(strstr(text, key) == NULL, "recovery file stores a hash only");

    CHECK_INT(xenus_auth_recover("deadbeef"), -1, "short key rejected");
    memset(wrong, '0', 64);
    wrong[64] = '\0';
    CHECK_INT(xenus_auth_recover(wrong), -1, "wrong key rejected");
    CHECK_INT(xenus_auth_enabled(), 1, "wrong key leaves auth enabled");
    sleep_ms(180);

    CHECK_INT(xenus_auth_recover(key), 0, "correct key recovers");
    CHECK_INT(xenus_auth_enabled(), 0, "recovery disables auth");
    CHECK(!exists(auth), "recovery removes .auth");
    CHECK(!exists(recovery), "recovery removes .recovery");
    snprintf(backup, sizeof(backup), "%s.recovered", auth);
    CHECK(!exists(backup), "recovery leaves no auth backup");
    snprintf(backup, sizeof(backup), "%s.recovered", recovery);
    CHECK(!exists(backup), "recovery leaves no recovery backup");

    /* Symlinked recovery verifier must fail closed. */
    CHECK_INT(fresh_home(home, sizeof(home)), 0, "home");
    CHECK_INT(xenus_auth_init(), 0, "init");
    CHECK_INT(xenus_auth_set_password_recoverable(pw, key, sizeof(key)), 0,
              "set recoverable password");
    snprintf(recovery, sizeof(recovery), "%s/.recovery", getenv("HOME"));
    {
        char target[620];

        snprintf(target, sizeof(target), "%s.real", recovery);
        CHECK(rename(recovery, target) == 0, "move recovery verifier");
        CHECK(symlink(target, recovery) == 0, "plant recovery symlink");
        CHECK_INT(xenus_auth_recover(key), -1, "symlinked recovery rejected");
    }
}

int main(void)
{
    test_set_and_verify();
    test_input_bounds();
    test_persistent_throttle();
    test_storage_tampering();
    test_change_and_disable();
    test_recovery();
    cleanup_homes();

    printf("auth tests: %d checks, %d failures\n", checks, fails);
    return fails ? 1 : 0;
}
