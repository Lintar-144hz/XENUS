/*
 * XENUS authentication core.
 *
 * The password verifier is a yescrypt (libcrypt) hash stored in
 * ~/.config/xenus/.auth.  Plaintext passwords are never written anywhere.
 * This file also owns the optional XEAR recovery verifier (~/.recovery).
 *
 * Hardening in this revision:
 *   - verifier and state files are opened without following symlinks and
 *     must be regular, single-link files owned by the current user with no
 *     group/other permissions;
 *   - verifier contents are validated as yescrypt strings before use;
 *   - failed attempts are rate limited (progressively longer cooldowns) and
 *     the counter is persisted so a process restart does not reset it;
 *   - password and recovery inputs are length bounded and hash comparisons
 *     are constant time;
 *   - all temporary crypt buffers are wiped before returning.
 */
#define _GNU_SOURCE
#include <crypt.h>
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

#include <xenus/ucore.h>

#define AUTH_FILE ".auth"
#define AUTH_STATE_FILE ".auth_state"
#define AUTH_FAIL_FILE ".auth_fail"
#define AUTH_HASH_SIZE 256
#define AUTH_MAX_PASSWORD 1024
#define AUTH_MAX_FAILURES 5
#define AUTH_MAX_FAIL_COUNT 100
#define AUTH_COOLDOWN_MS 30000LL
#define AUTH_FAIL_RESET_MS (15LL * 60LL * 1000LL)

static struct {
    int initialized;
    int enabled;
    int locked;
    int failures;
    long long last_failure_ms;
    char path[512];
    char fail_path[544];
    char state_path[544];
} auth;

/* ------------------------------------------------------------- utilities -- */

static void secure_wipe(void *ptr, size_t len)
{
    volatile unsigned char *p = (volatile unsigned char *)ptr;

    while (len--)
        *p++ = 0;
}

static long long auth_now_ms(void)
{
    struct timespec ts;

    if (clock_gettime(CLOCK_REALTIME, &ts) != 0)
        return (long long)time(NULL) * 1000LL;

    return (long long)ts.tv_sec * 1000LL + ts.tv_nsec / 1000000LL;
}

static int auth_password_ok(const char *password)
{
    size_t len;

    if (!password)
        return 0;

    len = strnlen(password, AUTH_MAX_PASSWORD + 1);
    return len >= 8 && len <= AUTH_MAX_PASSWORD;
}

static int auth_hash_valid(const char *hash)
{
    size_t len, i;

    if (!hash || strncmp(hash, "$y$", 3) != 0)
        return 0;

    len = strlen(hash);
    if (len < 12 || len >= AUTH_HASH_SIZE)
        return 0;

    for (i = 0; i < len; i++) {
        unsigned char c = (unsigned char)hash[i];

        if ((c >= '0' && c <= '9') ||
            (c >= 'A' && c <= 'Z') ||
            (c >= 'a' && c <= 'z') ||
            c == '$' || c == '.' || c == '/')
            continue;
        return 0;
    }

    /* yescrypt is $y$<params>$<salt>$<hash> */
    return strchr(hash + 3, '$') != NULL;
}

static int auth_ct_equal(const char *a, const char *b)
{
    size_t la, lb, i;
    unsigned char diff = 0;

    if (!a || !b)
        return 0;

    la = strlen(a);
    lb = strlen(b);

    if (la != lb)
        return 0;

    for (i = 0; i < la; i++)
        diff |= (unsigned char)(a[i] ^ b[i]);

    return diff == 0;
}

/* -------------------------------------------------------------- secure IO -- */

/*
 * Read a small, owner-controlled text file.  Returns 1 on success, 0 when
 * the file does not exist and -1 for an insecure or malformed file.
 */
static int auth_read_secure(const char *path, char *out, size_t size)
{
    struct stat st;
    char buffer[AUTH_HASH_SIZE];
    size_t got = 0;
    int fd;

    if (!path || !out || size < 2)
        return -1;

    fd = open(path, O_RDONLY | O_CLOEXEC | O_NOFOLLOW);
    if (fd < 0)
        return errno == ENOENT ? 0 : -1;

    if (fstat(fd, &st) != 0) {
        close(fd);
        return -1;
    }

    if (!S_ISREG(st.st_mode) || st.st_uid != geteuid() ||
        st.st_nlink != 1 || (st.st_mode & 077) != 0 ||
        st.st_size <= 0 || st.st_size > (off_t)sizeof(buffer)) {
        close(fd);
        return -1;
    }

    while (got < sizeof(buffer)) {
        ssize_t n = read(fd, buffer + got, sizeof(buffer) - got);

        if (n < 0) {
            if (errno == EINTR)
                continue;
            close(fd);
            secure_wipe(buffer, sizeof(buffer));
            return -1;
        }
        if (n == 0)
            break;
        got += (size_t)n;
    }

    if (close(fd) != 0) {
        secure_wipe(buffer, sizeof(buffer));
        return -1;
    }

    if (got == 0 || got >= sizeof(buffer) || got >= size) {
        secure_wipe(buffer, sizeof(buffer));
        return -1;
    }

    buffer[got] = '\0';
    if (memchr(buffer, '\0', got) != NULL) {
        secure_wipe(buffer, sizeof(buffer));
        return -1;
    }

    /* A single trailing newline is tolerated. */
    if (got > 0 && buffer[got - 1] == '\n')
        buffer[--got] = '\0';
    if (got > 0 && buffer[got - 1] == '\r')
        buffer[--got] = '\0';

    if (got == 0 || memchr(buffer, '\n', got) != NULL ||
        memchr(buffer, '\r', got) != NULL) {
        secure_wipe(buffer, sizeof(buffer));
        return -1;
    }

    memcpy(out, buffer, got + 1);
    secure_wipe(buffer, sizeof(buffer));
    return 1;
}

static int auth_write_all(int fd, const char *data, size_t len)
{
    size_t offset = 0;

    while (offset < len) {
        ssize_t written = write(fd, data + offset, len - offset);

        if (written < 0) {
            if (errno == EINTR)
                continue;
            return -1;
        }

        if (written == 0)
            return -1;

        offset += (size_t)written;
    }

    return 0;
}

static void auth_sync_dir(const char *path)
{
    char dir[600];
    char *slash;
    int fd;

    if (snprintf(dir, sizeof(dir), "%s", path) >= (int)sizeof(dir))
        return;

    slash = strrchr(dir, '/');
    if (!slash)
        return;
    *slash = '\0';

    fd = open(dir, O_RDONLY | O_CLOEXEC | O_DIRECTORY);
    if (fd < 0)
        return;

    fsync(fd);
    close(fd);
}

static int auth_write_file(const char *path, const char *value)
{
    char tmp[600];
    int n, fd;
    int ok;

    if (!path || !value)
        return -1;

    n = snprintf(tmp, sizeof(tmp), "%s.tmp.%ld",
                 path, (long)getpid());
    if (n < 0 || (size_t)n >= sizeof(tmp))
        return -1;

    /*
     * O_EXCL + O_NOFOLLOW means a planted symlink or stale temp file makes
     * the write fail instead of being followed/truncated.
     */
    fd = open(tmp, O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC,
              0600);
    if (fd < 0)
        return -1;

    ok = auth_write_all(fd, value, strlen(value)) == 0 &&
         fchmod(fd, 0600) == 0 &&
         fsync(fd) == 0;

    if (close(fd) != 0)
        ok = 0;

    if (!ok || rename(tmp, path) != 0) {
        unlink(tmp);
        return -1;
    }

    auth_sync_dir(path);
    return 0;
}

/* --------------------------------------------------------- failure state -- */

static int auth_round_ms(int failures)
{
    if (failures <= 0)
        return 0;

    if (failures >= AUTH_MAX_FAILURES)
        return (int)AUTH_COOLDOWN_MS;

    return 100 << (failures - 1);       /* 100 .. 1600 ms */
}

int xenus_auth_retry_after_ms(void)
{
    long long now, elapsed;
    int delay;

    if (!auth.initialized || auth.failures <= 0 ||
        auth.last_failure_ms <= 0)
        return 0;

    now = auth_now_ms();
    elapsed = now - auth.last_failure_ms;

    if (elapsed < 0)
        elapsed = 0;

    if (elapsed >= AUTH_FAIL_RESET_MS) {
        auth.failures = 0;
        auth.last_failure_ms = 0;
        unlink(auth.fail_path);
        return 0;
    }

    delay = auth_round_ms(auth.failures);
    if (elapsed >= delay)
        return 0;

    return (int)(delay - elapsed);
}

static void auth_clear_failures(void)
{
    auth.failures = 0;
    auth.last_failure_ms = 0;
    if (auth.fail_path[0])
        unlink(auth.fail_path);
}

static void auth_load_failures(void)
{
    char text[128];
    int failures = 0;
    long long last = 0;

    auth.failures = 0;
    auth.last_failure_ms = 0;

    if (!auth.fail_path[0] ||
        auth_read_secure(auth.fail_path, text, sizeof(text)) != 1)
        return;

    if (sscanf(text, "%d %lld", &failures, &last) != 2 ||
        failures <= 0 || failures > AUTH_MAX_FAIL_COUNT ||
        last <= 0) {
        secure_wipe(text, sizeof(text));
        return;
    }

    auth.failures = failures;
    auth.last_failure_ms = last;
    secure_wipe(text, sizeof(text));
}

static void auth_record_failure(void)
{
    char text[128];
    int n;

    if (auth.failures < AUTH_MAX_FAIL_COUNT)
        auth.failures++;

    auth.last_failure_ms = auth_now_ms();

    if (!auth.fail_path[0])
        return;

    n = snprintf(text, sizeof(text), "%d %lld",
                 auth.failures, auth.last_failure_ms);
    if (n > 0 && (size_t)n < sizeof(text))
        (void)auth_write_file(auth.fail_path, text);

    secure_wipe(text, sizeof(text));
}

/* ---------------------------------------------------------------- paths -- */

static int auth_path(char *out, size_t size)
{
    const char *home = getenv("HOME");
    int n;

    if (!home || !*home)
        return -1;

    n = snprintf(out, size, "%s/.config/xenus/%s", home, AUTH_FILE);
    return n > 0 && (size_t)n < size ? 0 : -1;
}

static int auth_fail_path(char *out, size_t size)
{
    const char *home = getenv("HOME");
    int n;

    if (!home || !*home)
        return -1;

    n = snprintf(out, size, "%s/.config/xenus/%s", home, AUTH_FAIL_FILE);
    return n > 0 && (size_t)n < size ? 0 : -1;
}

static int auth_state_path(char *out, size_t size)
{
    const char *home = getenv("HOME");
    int n;

    if (!home || !*home)
        return -1;

    n = snprintf(out, size, "%s/.config/xenus/%s",
                 home, AUTH_STATE_FILE);
    return n > 0 && (size_t)n < size ? 0 : -1;
}

/*
 * Returns:
 *   0 = no enrollment marker (first-run candidate)
 *   1 = authentication was enabled
 *   2 = authentication was intentionally disabled
 *  -1 = invalid or insecure state
 */
static int auth_state_read(void)
{
    char state[32] = {0};
    int result = auth_read_secure(auth.state_path,
                                  state, sizeof(state));

    if (result != 1)
        return result;

    if (strcmp(state, "ENABLED") == 0)
        return 1;
    if (strcmp(state, "DISABLED") == 0)
        return 2;

    return -1;
}

static int auth_state_write(int enabled)
{
    return auth_write_file(auth.state_path,
                           enabled ? "ENABLED" : "DISABLED");
}

static int auth_read(char *hash, size_t size)
{
    int result = auth_read_secure(auth.path, hash, size);

    if (result != 1)
        return result;

    if (!auth_hash_valid(hash)) {
        secure_wipe(hash, size);
        return -1;
    }

    return 1;
}

static int auth_write(const char *hash)
{
    if (!auth_hash_valid(hash))
        return -1;
    return auth_write_file(auth.path, hash);
}

static int auth_secure_dir(const char *dir)
{
    struct stat st;

    if (lstat(dir, &st) != 0)
        return -1;

    if (!S_ISDIR(st.st_mode) || st.st_uid != geteuid())
        return -1;

    if ((st.st_mode & 077) != 0) {
        if (chmod(dir, 0700) != 0)
            return -1;
        if (lstat(dir, &st) != 0 || (st.st_mode & 077) != 0)
            return -1;
    }

    return 0;
}

/* ------------------------------------------------------------- lifecycle -- */

int xenus_auth_init(void)
{
    char hash[AUTH_HASH_SIZE] = {0};
    char dir[sizeof(auth.path)];
    struct stat st;
    char *slash;
    const char *home = getenv("HOME");
    char config_dir[sizeof(auth.path)];
    int n, result, state_result;

    memset(&auth, 0, sizeof(auth));

    if (auth_path(auth.path, sizeof(auth.path)) != 0 ||
        auth_fail_path(auth.fail_path, sizeof(auth.fail_path)) != 0 ||
        auth_state_path(auth.state_path, sizeof(auth.state_path)) != 0)
        return -1;

    if (!home || !*home)
        return -1;

    snprintf(dir, sizeof(dir), "%s", auth.path);
    slash = strrchr(dir, '/');
    if (!slash)
        return -1;
    *slash = '\0';

    n = snprintf(config_dir, sizeof(config_dir), "%s/.config", home);
    if (n < 0 || (size_t)n >= sizeof(config_dir))
        return -1;

    if (mkdir(config_dir, 0700) != 0 && errno != EEXIST)
        return -1;
    if (mkdir(dir, 0700) != 0 && errno != EEXIST)
        return -1;

    if (lstat(dir, &st) != 0 || !S_ISDIR(st.st_mode))
        return -1;
    if (auth_secure_dir(dir) != 0)
        return -1;

    result = auth_read(hash, sizeof(hash));
    state_result = auth_state_read();

    secure_wipe(hash, sizeof(hash));

    if (state_result < 0)
        return -1;

    if (state_result == 0) {
        /*
         * Legacy installation:
         * - valid verifier: migrate to explicit enrollment state
         * - malformed/inaccessible verifier: fail closed
         * - absent verifier: genuine first-run candidate
         */
        if (result == 1 || result < 0) {
            if (auth_state_write(1) != 0)
                return -1;
            state_result = 1;
        }
    }

    auth.enabled = state_result == 1;
    auth.locked = auth.enabled;
    auth_load_failures();
    auth.initialized = 1;

    return 0;
}

int xenus_auth_enabled(void)
{
    return auth.initialized && auth.enabled;
}

int xenus_auth_locked(void)
{
    return auth.initialized && auth.locked;
}

int xenus_auth_set_password(const char *password)
{
    char salt[CRYPT_GENSALT_OUTPUT_SIZE];
    struct crypt_data data = {0};
    char *hash;
    int rc = -1;

    if (!auth.initialized || !auth_password_ok(password))
        return -1;

    if (!crypt_gensalt_rn("$y$", 0, NULL, 0, salt, sizeof(salt)))
        return -1;

    hash = crypt_r(password, salt, &data);
    if (!hash || !auth_hash_valid(hash))
        goto out;

    if (auth_state_write(1) != 0)
        goto out;

    auth.enabled = 1;
    auth.locked = 1;

    if (auth_write(hash) != 0)
        goto out;

    auth.locked = 0;
    auth_clear_failures();
    rc = 0;

out:
    secure_wipe(salt, sizeof(salt));
    secure_wipe(&data, sizeof(data));
    return rc;
}

int xenus_auth_verify(const char *password)
{
    char stored[AUTH_HASH_SIZE];
    struct crypt_data data = {0};
    char *computed;
    int result, ok = 0;

    if (!auth.initialized || !auth.enabled || !password)
        return -1;

    if (strnlen(password, AUTH_MAX_PASSWORD + 1) > AUTH_MAX_PASSWORD)
        return -1;

    if (xenus_auth_retry_after_ms() > 0)
        return -1;

    result = auth_read(stored, sizeof(stored));
    if (result != 1)
        return -1;

    computed = crypt_r(password, stored, &data);
    if (computed && auth_hash_valid(computed))
        ok = auth_ct_equal(computed, stored);

    secure_wipe(stored, sizeof(stored));
    secure_wipe(&data, sizeof(data));

    if (ok) {
        auth.failures = 0;
        auth.locked = 0;
        auth_clear_failures();
        return 0;
    }

    auth_record_failure();
    return -1;
}

int xenus_auth_lock(void)
{
    if (!auth.initialized || !auth.enabled)
        return -1;
    auth.locked = 1;
    return 0;
}

int xenus_auth_disable(const char *password)
{
    if (!auth.initialized || !auth.enabled ||
        xenus_auth_verify(password) != 0)
        return -1;

    if (unlink(auth.path) != 0)
        return -1;

    if (auth_state_write(0) != 0) {
        auth.enabled = 1;
        auth.locked = 1;
        return -1;
    }

    auth.enabled = 0;
    auth.locked = 0;
    auth_clear_failures();
    return 0;
}

int xenus_auth_change_password(const char *old_password,
                               const char *new_password)
{
    char salt[CRYPT_GENSALT_OUTPUT_SIZE];
    struct crypt_data data = {0};
    char *hash;
    int rc = -1;

    if (!auth.initialized || !auth.enabled ||
        !old_password || !auth_password_ok(new_password))
        return -1;

    if (xenus_auth_verify(old_password) != 0)
        return -1;

    if (!crypt_gensalt_rn("$y$", 0, NULL, 0, salt, sizeof(salt)))
        return -1;

    hash = crypt_r(new_password, salt, &data);
    if (!hash || !auth_hash_valid(hash))
        goto out;

    if (auth_write(hash) != 0)
        goto out;

    auth_clear_failures();
    rc = 0;

out:
    secure_wipe(salt, sizeof(salt));
    secure_wipe(&data, sizeof(data));
    return rc;
}

/* ======================= XENUS RECOVERY ======================= */

static int auth_recovery_path(char *out, size_t size)
{
    const char *home = getenv("HOME");
    int n;

    if (!home || !*home)
        return -1;

    n = snprintf(out, size, "%s/.recovery", home);
    return n > 0 && (size_t)n < size ? 0 : -1;
}

static int auth_generate_recovery_key(char *out, size_t size)
{
    static const char hex[] = "0123456789abcdef";
    unsigned char raw[32];
    size_t got = 0;
    int fd;

    if (!out || size < 65)
        return -1;

    fd = open("/dev/urandom", O_RDONLY | O_CLOEXEC);
    if (fd < 0)
        return -1;

    while (got < sizeof(raw)) {
        ssize_t n = read(fd, raw + got, sizeof(raw) - got);

        if (n < 0) {
            if (errno == EINTR)
                continue;
            close(fd);
            secure_wipe(raw, sizeof(raw));
            return -1;
        }
        if (n == 0) {
            close(fd);
            secure_wipe(raw, sizeof(raw));
            return -1;
        }
        got += (size_t)n;
    }
    close(fd);

    for (size_t i = 0; i < sizeof(raw); i++) {
        out[i * 2] = hex[raw[i] >> 4];
        out[i * 2 + 1] = hex[raw[i] & 15];
    }

    out[64] = '\0';
    secure_wipe(raw, sizeof(raw));
    return 0;
}

static int auth_recovery_key_valid(const char *key)
{
    size_t i;

    if (!key || strlen(key) != 64)
        return 0;

    for (i = 0; i < 64; i++) {
        char c = key[i];

        if (!((c >= '0' && c <= '9') ||
              (c >= 'a' && c <= 'f') ||
              (c >= 'A' && c <= 'F')))
            return 0;
    }

    return 1;
}

int xenus_auth_set_password_recoverable(
    const char *password, char *recovery_key, size_t key_size)
{
    char key[65] = {0};
    char recovery_path[600];
    char password_hash[AUTH_HASH_SIZE] = {0};
    char recovery_hash[AUTH_HASH_SIZE] = {0};
    char salt[CRYPT_GENSALT_OUTPUT_SIZE];
    struct crypt_data data = {0};
    char *hash;
    int rc = -1;

    if (!auth.initialized || auth.enabled || !auth_password_ok(password) ||
        !recovery_key || key_size < 65)
        return -1;

    if (auth_recovery_path(recovery_path, sizeof(recovery_path)) != 0)
        return -1;

    if (auth_generate_recovery_key(key, sizeof(key)) != 0)
        goto out;

    if (!crypt_gensalt_rn("$y$", 0, NULL, 0, salt, sizeof(salt)))
        goto out;

    hash = crypt_r(password, salt, &data);
    if (!hash || !auth_hash_valid(hash))
        goto out;

    snprintf(password_hash, sizeof(password_hash), "%s", hash);

    memset(&data, 0, sizeof(data));
    if (!crypt_gensalt_rn("$y$", 0, NULL, 0, salt, sizeof(salt)))
        goto out;

    hash = crypt_r(key, salt, &data);
    if (!hash || !auth_hash_valid(hash))
        goto out;

    snprintf(recovery_hash, sizeof(recovery_hash), "%s", hash);

    /*
     * Write recovery verifier first, then enrollment marker,
     * then password verifier. A crash after enrollment is fail-closed.
     */
    if (auth_write_file(recovery_path, recovery_hash) != 0)
        goto out;

    if (auth_state_write(1) != 0) {
        unlink(recovery_path);
        goto out;
    }

    auth.enabled = 1;
    auth.locked = 1;

    if (auth_write(password_hash) != 0)
        goto out;

    memcpy(recovery_key, key, sizeof(key));
    auth.locked = 0;
    auth_clear_failures();
    rc = 0;

out:
    secure_wipe(key, sizeof(key));
    secure_wipe(password_hash, sizeof(password_hash));
    secure_wipe(recovery_hash, sizeof(recovery_hash));
    secure_wipe(salt, sizeof(salt));
    secure_wipe(&data, sizeof(data));
    return rc;
}

int xenus_auth_recover(const char *recovery_key)
{
    char recovery_path[600];
    char auth_backup[620];
    char recovery_backup[620];
    char stored[AUTH_HASH_SIZE] = {0};
    struct crypt_data data = {0};
    struct stat st;
    char *computed;
    int valid = 0;
    int result;

    if (!auth.initialized || !auth.enabled)
        return -1;

    if (!auth_recovery_key_valid(recovery_key))
        return -1;

    if (xenus_auth_retry_after_ms() > 0)
        return -1;

    if (auth_recovery_path(recovery_path, sizeof(recovery_path)) != 0)
        return -1;

    result = auth_read_secure(recovery_path, stored, sizeof(stored));
    if (result != 1 || !auth_hash_valid(stored)) {
        secure_wipe(stored, sizeof(stored));
        return -1;
    }

    computed = crypt_r(recovery_key, stored, &data);
    if (computed && auth_hash_valid(computed))
        valid = auth_ct_equal(computed, stored);

    secure_wipe(&data, sizeof(data));
    secure_wipe(stored, sizeof(stored));

    if (!valid) {
        auth_record_failure();
        return -1;
    }

    if (snprintf(auth_backup, sizeof(auth_backup), "%s.recovered",
                 auth.path) >= (int)sizeof(auth_backup) ||
        snprintf(recovery_backup, sizeof(recovery_backup), "%s.recovered",
                 recovery_path) >= (int)sizeof(recovery_backup))
        return -1;

    /* Do not overwrite a backup left behind by a previous recovery. */
    if (lstat(auth_backup, &st) == 0 || errno != ENOENT)
        return -1;

    if (lstat(recovery_backup, &st) == 0 || errno != ENOENT)
        return -1;

    /*
     * The password verifier may be missing or malformed.
     * The recovery verifier is the authority for this operation.
     */
    {
        int auth_present = 0;

        if (lstat(auth.path, &st) == 0) {
            auth_present = 1;
        } else if (errno != ENOENT) {
            return -1;
        }

        /* Do not overwrite backups left by an earlier recovery. */
        if (auth_present && rename(auth.path, auth_backup) != 0)
            return -1;

        if (rename(recovery_path, recovery_backup) != 0) {
            if (auth_present)
                (void)rename(auth_backup, auth.path);
            return -1;
        }

        if (auth_state_write(0) != 0) {
            (void)rename(recovery_backup, recovery_path);
            if (auth_present)
                (void)rename(auth_backup, auth.path);
            return -1;
        }
    }

    auth.enabled = 0;
    auth.locked = 0;
    auth_clear_failures();

    /* The backups are no longer active verifiers. */
    unlink(auth_backup);
    unlink(recovery_backup);

    return 0;
}
