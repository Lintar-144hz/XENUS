/*
 * XENUS Security Center tests: feature detection, path safety, persistent
 * trust/permission/policy store, capability checks, exec and plugin gates,
 * spawn end-to-end, sandbox tiers and resource limits.
 * Non-destructive: all files live in a mkdtemp sandbox under /tmp.
 *
 * usage: tests/security_test <example.so>
 */
#include "../src/xenus.h"                 /* Xenus sc (spawn linkage) */

#include <xenus/app.h>
#include <xenus/common.h>
#include <xenus/security.h>
#include <xenus/security_resource.h>

#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/wait.h>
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

Xenus sc;

static char root[256];
static char sec_dir[300];
static char payload[300];
static char marker_allow[300];

static int exists(const char *p)
{
    return access(p, F_OK) == 0;
}

static void sleep_ms(int ms)
{
    struct timespec ts;

    ts.tv_sec = ms / 1000;
    ts.tv_nsec = (long)(ms % 1000) * 1000000L;
    nanosleep(&ts, NULL);
}

static int poll_exists(const char *p, int ms)
{
    int i;

    for (i = 0; i < ms / 10; i++) {
        if (exists(p))
            return 1;
        sleep_ms(10);
    }
    return exists(p);
}

static void write_file(const char *path, const char *content, mode_t mode)
{
    int fd = open(path, O_WRONLY | O_CREAT | O_TRUNC, mode);

    if (fd >= 0) {
        (void)!write(fd, content, strlen(content));
        close(fd);
    }
    chmod(path, mode);
}

static int copy_file(const char *src, const char *dst)
{
    int in = open(src, O_RDONLY);
    int out;
    char buf[8192];
    ssize_t n;

    if (in < 0)
        return -1;
    out = open(dst, O_WRONLY | O_CREAT | O_TRUNC, 0755);
    if (out < 0) {
        close(in);
        return -1;
    }
    while ((n = read(in, buf, sizeof(buf))) > 0)
        (void)!write(out, buf, (size_t)n);
    close(in);
    close(out);
    return 0;
}

static int nnp_status(void)
{
    FILE *f = fopen("/proc/self/status", "r");
    char line[128];
    int v = -1;

    if (!f)
        return -1;
    while (fgets(line, sizeof(line), f)) {
        if (strncmp(line, "NoNewPrivs:", 11) == 0) {
            v = atoi(line + 11);
            break;
        }
    }
    fclose(f);
    return v;
}

static int child_run(int (*fn)(void))
{
    pid_t pid = fork();
    int st = 0;

    if (pid < 0)
        return -1;
    if (pid == 0)
        _exit(fn());
    if (waitpid(pid, &st, 0) < 0)
        return -1;
    if (!WIFEXITED(st))
        return -2;
    return WEXITSTATUS(st);
}

static xenus_decision_t expected_untrusted(const xenus_security_features_t *f)
{
    int can_restrict = f->no_new_privs == XENUS_FEATURE_AVAILABLE &&
                       f->rlimit == XENUS_FEATURE_AVAILABLE;
    if (can_restrict && f->seccomp == XENUS_FEATURE_AVAILABLE)
        return XENUS_DECIDE_SANDBOX;
    if (can_restrict)
        return XENUS_DECIDE_RESTRICT;
    return XENUS_DECIDE_DENY;
}

/* ----------------------------------------------------------- features -- */

static void test_features(void)
{
    xenus_security_features_t f;
    xenus_security_status_t st;

    CHECK_INT(xenus_security_features(&f), XENUS_OK, "features()");
    CHECK(xenus_feature_state_name(f.kernel_enforcement) != NULL,
          "kernel state name");
    CHECK(xenus_feature_state_name(f.sandbox) != NULL, "sandbox state name");
    CHECK(f.policy_active, "policy gate present");
    CHECK(f.fs_permissions == XENUS_FEATURE_AVAILABLE ||
          f.fs_permissions == XENUS_FEATURE_LIMITED,
          "filesystem permissions detected");
    CHECK(f.uid_gid == XENUS_FEATURE_AVAILABLE ||
          f.uid_gid == XENUS_FEATURE_LIMITED ||
          f.uid_gid == XENUS_FEATURE_UNAVAILABLE,
          "uid/gid probe valid");
    CHECK(f.android == 0 || f.android == 1, "android flag boolean");
    CHECK(f.proot == 0 || f.proot == 1, "proot flag boolean");
    if (f.sandbox == XENUS_FEATURE_AVAILABLE)
        CHECK(f.seccomp == XENUS_FEATURE_AVAILABLE,
              "available sandbox implies seccomp");
    if (f.sandbox == XENUS_FEATURE_UNAVAILABLE)
        CHECK(f.seccomp != XENUS_FEATURE_AVAILABLE,
              "no seccomp means no sandbox");
    if (f.kernel_enforcement == XENUS_FEATURE_AVAILABLE)
        CHECK(f.no_new_privs == XENUS_FEATURE_AVAILABLE &&
              f.seccomp == XENUS_FEATURE_AVAILABLE,
              "kernel enforcement = nnp + seccomp");

    CHECK_INT(xenus_security_status(&st), XENUS_OK, "status()");
    CHECK(st.score >= 0 && st.score <= 100, "score in range");
    CHECK(st.policy_active, "status policy active");
    CHECK(st.headline[0] != '\0', "headline set");
    CHECK(st.detail[0] != '\0', "detail set");
    CHECK_INT(xenus_security_is_protected(), st.score >= 50,
              "is_protected matches score");
}

/* ------------------------------------------------------- path + store -- */

static void test_paths_and_policies(void)
{
    CHECK_INT(xenus_path_is_safe("/usr/bin/true"), XENUS_OK,
              "absolute path safe");
    CHECK(xenus_path_is_safe("relative/path") != XENUS_OK, "relative unsafe");
    CHECK(xenus_path_is_safe("/tmp/../etc/passwd") != XENUS_OK,
          "dot-dot unsafe");
    CHECK(xenus_path_is_safe("/tmp/a\nb") != XENUS_OK,
          "control char unsafe");
    CHECK(xenus_path_is_safe(NULL) != XENUS_OK, "null path unsafe");

    CHECK_INT(xenus_policy_get(XENUS_POL_REQUIRE_TRUSTED_PLUGINS), 1,
              "default require trusted plugins");
    CHECK_INT(xenus_policy_get(XENUS_POL_ALLOW_UNTRUSTED_PLUGINS), 0,
              "default deny untrusted plugin override");
    CHECK_INT(xenus_policy_get(XENUS_POL_DENY_UNTRUSTED_EXEC), 0,
              "default untrusted exec restricted");
    CHECK_INT(xenus_policy_set(XENUS_POL_DENY_UNTRUSTED_EXEC, 1), XENUS_OK,
              "set policy");
    CHECK_INT(xenus_policy_get(XENUS_POL_DENY_UNTRUSTED_EXEC), 1,
              "policy readback");
    CHECK_INT(xenus_policy_set(XENUS_POL_DENY_UNTRUSTED_EXEC, 2),
              XENUS_ERR_ARG, "policy rejects non-boolean");
    CHECK_INT(xenus_policy_reset(), XENUS_OK, "policy reset");
    CHECK_INT(xenus_policy_get(XENUS_POL_DENY_UNTRUSTED_EXEC), 0,
              "reset restores default");
    CHECK(xenus_policy_name(0) != NULL, "policy name");
    CHECK_INT(xenus_policy_default(XENUS_POL_REQUIRE_TRUSTED_PLUGINS), 1,
              "policy default query");
}

static void test_capabilities(void)
{
    const char *subj = "test:alpha";
    uint32_t caps = 0;

    (void)xenus_security_revoke(subj, 0xffffffffu);
    CHECK_INT(xenus_security_grant(subj,
                                  XENUS_CAP_FS_READ | XENUS_CAP_CONFIG),
              XENUS_OK, "grant read+config");
    CHECK_INT(xenus_security_check(subj, XENUS_CAP_FS_READ), XENUS_OK,
              "granted bit checks");
    CHECK_INT(xenus_security_check(subj, XENUS_CAP_CONFIG), XENUS_OK,
              "second granted bit checks");
    CHECK(xenus_security_check(subj, XENUS_CAP_FS_WRITE) != XENUS_OK,
          "write not granted");
    CHECK(xenus_security_check(subj, XENUS_CAP_SPAWN) != XENUS_OK,
          "spawn never implicit");
    CHECK(xenus_security_check(subj, XENUS_CAP_NET) != XENUS_OK,
          "net never implicit");
    CHECK(xenus_security_check("nobody", XENUS_CAP_FS_READ) != XENUS_OK,
          "unknown subject denied");
    CHECK(xenus_security_has(subj, XENUS_CAP_FS_READ), "has granted bit");

    CHECK_INT(xenus_security_set_capabilities(subj, XENUS_CAP_NET), XENUS_OK,
              "exact capability set");
    CHECK(xenus_security_check(subj, XENUS_CAP_FS_READ) != XENUS_OK,
          "old bits cleared");
    CHECK_INT(xenus_security_check(subj, XENUS_CAP_NET), XENUS_OK,
              "new bit active");
    CHECK_INT(xenus_capability_from_name("net"), XENUS_CAP_NET,
              "capability from name");
    CHECK(strcmp(xenus_capability_name(XENUS_CAP_NET), "net") == 0,
          "capability name");
    CHECK(strcmp(xenus_capability_enforcement(0), "none") == 0,
          "none enforcement label");
    CHECK(strcmp(xenus_capability_enforcement(XENUS_CAP_CONFIG),
                 "BYPASSABLE") == 0,
          "config is policy-only");
    CHECK(xenus_capability_enforcement(XENUS_CAP_NET)[0] != '\0',
          "net has enforcement label");
    CHECK(strcmp(xenus_capability_enforcement(
                     XENUS_CAP_NET | XENUS_CAP_SPAWN), "mixed") == 0,
          "multi-bit is mixed");

    CHECK_INT(xenus_security_revoke(subj, 0xffffffffu), XENUS_OK,
              "revoke all");
    CHECK(xenus_security_check(subj, XENUS_CAP_NET) != XENUS_OK,
          "revoked bit denied");
    (void)caps;
}

/* --------------------------------------------------------- exec gate --- */

static void test_exec_gate(void)
{
    xenus_security_features_t f;
    xenus_decision_t d = XENUS_DECIDE_ALLOW;
    xenus_decision_t exp;
    char script[300], blocked[300], nocap[300];
    char unknown[300];
    uint32_t before;

    (void)xenus_security_features(&f);
    exp = expected_untrusted(&f);

    CHECK_INT(xenus_security_gate_exec(NULL, &d), XENUS_ERR_ARG, "gate null");
    CHECK_INT(d, XENUS_DECIDE_DENY, "gate null -> deny");
    CHECK_INT(xenus_security_gate_exec("", &d), XENUS_ERR_ARG, "gate empty");
    CHECK_INT(xenus_security_gate_exec("/bin/true", NULL), XENUS_ERR_ARG,
              "gate null out");

    d = XENUS_DECIDE_DENY;
    CHECK_INT(xenus_security_gate_exec("/bin/true", &d), XENUS_OK,
              "gate system binary");
    CHECK_INT(d, XENUS_DECIDE_ALLOW, "/bin/true allowed");
    CHECK_INT(xenus_security_gate_exec("/bin/true; echo hi", &d), XENUS_OK,
              "gate shell command");
    CHECK_INT(d, XENUS_DECIDE_DENY, "shell metacharacters denied");

    snprintf(unknown, sizeof(unknown), "%s/unknown.sh", root);
    write_file(unknown, "#!/bin/sh\nexit 0\n", 0755);
    before = xenus_audit_total(XENUS_AUDIT_PROCESS_BLOCKED);
    d = XENUS_DECIDE_ALLOW;
    CHECK_INT(xenus_security_gate_exec(unknown, &d), XENUS_OK,
              "gate unknown script");
    CHECK_INT(d, exp, "unknown script gets expected restriction");
    CHECK(xenus_audit_total(XENUS_AUDIT_PROCESS_BLOCKED) >= before,
          "gate audit counter valid");

    snprintf(script, sizeof(script), "%s/trusted.sh", root);
    snprintf(blocked, sizeof(blocked), "%s/blocked.sh", root);
    snprintf(nocap, sizeof(nocap), "%s/nocap.sh", root);
    write_file(script, "#!/bin/sh\nexit 0\n", 0755);
    write_file(blocked, "#!/bin/sh\nexit 0\n", 0755);
    write_file(nocap, "#!/bin/sh\nexit 0\n", 0755);
    CHECK_INT(xenus_trust_set(script, XENUS_TRUST_TRUSTED), XENUS_OK,
              "trust script");
    d = XENUS_DECIDE_DENY;
    CHECK_INT(xenus_security_gate_exec(script, &d), XENUS_OK,
              "gate trusted script");
    CHECK_INT(d, XENUS_DECIDE_ALLOW, "trusted script allowed");

    CHECK_INT(xenus_trust_set(blocked, XENUS_TRUST_BLOCKED), XENUS_OK,
              "block script");
    d = XENUS_DECIDE_ALLOW;
    before = xenus_audit_total(XENUS_AUDIT_PROCESS_BLOCKED);
    CHECK_INT(xenus_security_gate_exec(blocked, &d), XENUS_OK,
              "gate blocked script");
    CHECK_INT(d, XENUS_DECIDE_DENY, "blocked script denied");
    CHECK(xenus_audit_total(XENUS_AUDIT_PROCESS_BLOCKED) > before,
          "blocked exec audited");

    CHECK_INT(xenus_trust_set(nocap, XENUS_TRUST_TRUSTED), XENUS_OK,
              "trust nocap script");
    {
        char subj[64];

        CHECK_INT(xenus_security_register_app(nocap, "NoCap", subj,
                                              sizeof(subj)), XENUS_OK,
                  "register nocap subject");
        CHECK_INT(xenus_security_set_capabilities(subj, XENUS_CAP_FS_READ),
                  XENUS_OK, "revoke fs.exec from app");
        d = XENUS_DECIDE_ALLOW;
        CHECK_INT(xenus_security_gate_exec(nocap, &d), XENUS_OK,
                  "gate app without fs.exec");
        CHECK_INT(d, XENUS_DECIDE_DENY, "no fs.exec denied");
    }
}

/* ------------------------------------------------------- plugin gate --- */

static void test_plugin_gate(const char *example)
{
    char *real_ex = NULL;
    char copy1[300], copy2[300], linkp[300];
    char reason[160];

    snprintf(copy1, sizeof(copy1), "%s/untrusted-copy.so", root);
    snprintf(copy2, sizeof(copy2), "%s/blocked-copy.so", root);
    snprintf(linkp, sizeof(linkp), "%s/link-copy.so", root);
    CHECK_INT(copy_file(example, copy1), 0, "copy 1");
    CHECK_INT(copy_file(example, copy2), 0, "copy 2");
    real_ex = realpath(example, NULL);
    CHECK(real_ex != NULL, "realpath example");

    CHECK(xenus_security_check_plugin(copy1, reason, sizeof(reason)) !=
          XENUS_OK, "untrusted plugin refused");
    CHECK(reason[0] != '\0', "refusal reason set");
    CHECK(xenus_security_check_plugin("relative.so", reason,
                                      sizeof(reason)) != XENUS_OK,
          "relative plugin path refused");

    CHECK_INT(xenus_trust_set(copy2, XENUS_TRUST_BLOCKED), XENUS_OK,
              "block plugin copy");
    CHECK(xenus_security_check_plugin(copy2, reason, sizeof(reason)) !=
          XENUS_OK, "blocked plugin refused");

    CHECK_INT(xenus_trust_set(real_ex, XENUS_TRUST_TRUSTED), XENUS_OK,
              "trust example");
    CHECK_INT(xenus_security_check_plugin(real_ex, reason, sizeof(reason)),
              XENUS_OK, "trusted plugin accepted");

    if (symlink(real_ex, linkp) == 0) {
        CHECK(xenus_security_check_plugin(linkp, reason, sizeof(reason)) !=
              XENUS_OK, "symlink plugin refused");
    }
    free(real_ex);
}

/* ------------------------------------------------------ trust lifecycle */

static void test_trust_lifecycle(void)
{
    char path[300], subj[64];
    xenus_security_app_t app;
    int before = xenus_security_app_count();
    uint32_t defcaps = XENUS_CAP_APP_DEFAULT;

    snprintf(path, sizeof(path), "%s/trust-me.sh", root);
    write_file(path, "#!/bin/sh\nexit 0\n", 0755);
    CHECK_INT(xenus_trust_get(path), XENUS_TRUST_UNKNOWN, "default unknown");
    CHECK_INT(xenus_security_register_app(path, "Trust Me", subj,
                                          sizeof(subj)), XENUS_OK,
              "register app");
    CHECK(subj[0] != '\0', "subject generated");
    CHECK_INT(xenus_security_app_count(), before + 1, "app count grows");
    CHECK_INT(xenus_security_app_get(before, &app), XENUS_OK, "app get");
    CHECK_INT(app.trust, XENUS_TRUST_UNKNOWN, "new app unknown trust");
    CHECK_INT(app.caps, defcaps, "new app default caps");
    CHECK(strcmp(app.subject, subj) == 0, "subject matches");

    CHECK_INT(xenus_trust_set(path, XENUS_TRUST_TRUSTED), XENUS_OK,
              "trust trusted");
    CHECK_INT(xenus_trust_get(path), XENUS_TRUST_TRUSTED, "trust read back");
    CHECK_INT(xenus_security_app_set_trust(path, XENUS_TRUST_BLOCKED),
              XENUS_OK, "app set trust");
    CHECK_INT(xenus_trust_get(path), XENUS_TRUST_BLOCKED, "blocked read back");
    CHECK_INT(xenus_trust_forget(path), XENUS_OK, "trust forget");
    CHECK_INT(xenus_trust_get(path), XENUS_TRUST_UNKNOWN,
              "forgotten -> unknown");

    snprintf(path, sizeof(path), "%s/toggle.sh", root);
    write_file(path, "#!/bin/sh\nexit 0\n", 0755);
    CHECK_INT(xenus_security_register_app(path, NULL, subj, sizeof(subj)),
              XENUS_OK, "register toggle");
    CHECK_INT(xenus_security_set_capabilities(subj,
                                              XENUS_CAP_FS_READ |
                                              XENUS_CAP_FS_WRITE),
              XENUS_OK, "set app caps");
    CHECK(xenus_security_app_get(before + 1, &app) == XENUS_OK, "app2 get");
    CHECK_INT(app.caps, XENUS_CAP_FS_READ | XENUS_CAP_FS_WRITE,
              "app caps read back");
}

/* ------------------------------------------------------------- spawn --- */

static void test_spawn(void)
{
    char allow_sh[300];
    char content[320];
    char blocked_sh[300];
    uint32_t blk_before;

    snprintf(allow_sh, sizeof(allow_sh), "%s/spawn-allow.sh", root);
    snprintf(content, sizeof(content), "#!/bin/sh\ntouch %s\n",
             marker_allow);
    write_file(allow_sh, content, 0755);
    CHECK_INT(xenus_trust_set(allow_sh, XENUS_TRUST_TRUSTED), XENUS_OK,
              "trust allow script");
    unlink(marker_allow);
    spawn(allow_sh);
    CHECK(poll_exists(marker_allow, 3000), "trusted spawn created marker");

    snprintf(blocked_sh, sizeof(blocked_sh), "%s/spawn-blocked.sh", root);
    snprintf(content, sizeof(content), "#!/bin/sh\ntouch %s\n",
             marker_allow);
    write_file(blocked_sh, content, 0755);
    CHECK_INT(xenus_trust_set(blocked_sh, XENUS_TRUST_BLOCKED), XENUS_OK,
              "block spawn script");
    unlink(marker_allow);
    blk_before = xenus_audit_total(XENUS_AUDIT_PROCESS_BLOCKED);
    spawn(blocked_sh);
    sleep_ms(300);
    CHECK(!exists(marker_allow), "blocked spawn created nothing");
    CHECK(xenus_audit_total(XENUS_AUDIT_PROCESS_BLOCKED) > blk_before,
          "spawn deny audited");
}

/* ---------------------------------------------------- sandbox tiers ---- */

static int fn_restrict(void)
{
    int rc = 0;
    pid_t p;
    struct rlimit cpu_before;

    if (getrlimit(RLIMIT_CPU, &cpu_before) != 0)
        return 128;
    if (xenus_sandbox_apply(XENUS_SANDBOX_RESTRICT) != XENUS_OK)
        return 1;
    if (nnp_status() != 1)
        rc |= 2;
#ifdef RLIMIT_DATA
    {
        struct rlimit rl;

        if (getrlimit(RLIMIT_DATA, &rl) != 0 || rl.rlim_cur == 0 ||
            rl.rlim_cur > (rlim_t)(3072UL * 1024UL * 1024UL))
            rc |= 32;
    }
#endif
    {
        struct rlimit rl;

        if (getrlimit(RLIMIT_CPU, &rl) != 0 ||
            rl.rlim_cur != cpu_before.rlim_cur ||
            rl.rlim_max != cpu_before.rlim_max)
            rc |= 64;
    }
    if (socket(AF_INET, SOCK_STREAM, 0) < 0)
        rc |= 4;
    p = fork();
    if (p == 0)
        _exit(0);
    if (p < 0)
        rc |= 8;
    else {
        int st = 0;

        waitpid(p, &st, 0);
        if (!WIFEXITED(st) || WEXITSTATUS(st) != 0)
            rc |= 16;
    }
    return rc;
}

static int fn_full(void)
{
    xenus_security_features_t f;
    int rc = 0;
    int s;

    xenus_security_features(&f);
    if (xenus_sandbox_apply(XENUS_SANDBOX_FULL) != XENUS_OK)
        return 1;
    if (nnp_status() != 1)
        rc |= 2;
    s = socket(AF_INET, SOCK_STREAM, 0);
    if (s >= 0) {
        close(s);
        rc |= 4;
    }
    if (fork() >= 0)
        rc |= 8;
    if (f.fs == XENUS_FEATURE_AVAILABLE) {
        if (access("/etc/hosts", R_OK) == 0)
            rc |= 16;
        if (access("/etc/resolv.conf", R_OK) == 0)
            rc |= 32;
    }
    if (access("/bin/sh", X_OK) != 0)
        rc |= 64;
    return rc;
}

static void test_sandbox(void)
{
    xenus_security_features_t f;

    (void)xenus_security_features(&f);
    if (f.no_new_privs == XENUS_FEATURE_AVAILABLE &&
        f.rlimit == XENUS_FEATURE_AVAILABLE)
        CHECK_INT(child_run(fn_restrict), 0,
                  "RESTRICT tier (nnp, net, fork, 3GiB ceiling)");
    else
        fprintf(stderr, "note: RESTRICT mechanisms unavailable, skipped\n");
    if (f.sandbox != XENUS_FEATURE_AVAILABLE || f.seccomp !=
        XENUS_FEATURE_AVAILABLE) {
        fprintf(stderr, "note: FULL sandbox unavailable, skipped\n");
        return;
    }
    CHECK_INT(child_run(fn_full), 0, "FULL tier (seccomp + fs hiding)");
    CHECK(strcmp(xenus_sandbox_tier_name(XENUS_SANDBOX_FULL), "full") == 0,
          "tier name");
}

/* --------------------------------------------------------- audit ------- */

static void test_audit(void)
{
    int i;
    xenus_audit_entry_t e;

    CHECK(xenus_audit_count() > 0, "audit has entries");
    for (i = 1; i < XENUS_AUDIT_EVENT_COUNT; i++) {
        const char *nm = xenus_audit_event_name(i);

        CHECK(nm != NULL && strcmp(nm, "UNKNOWN") != 0, "event name known");
    }
    CHECK(strcmp(xenus_audit_event_name(0), "UNKNOWN") == 0,
          "event 0 stays UNKNOWN");
    CHECK(xenus_audit_total(XENUS_AUDIT_PROCESS_BLOCKED) > 0,
          "blocked exec counter");
    CHECK(xenus_audit_total(XENUS_AUDIT_TRUST_CHANGED) > 0,
          "trust change counter");
    for (i = 0; i < xenus_audit_count(); i++) {
        CHECK_INT(xenus_audit_get(i, &e), XENUS_OK, "audit get");
    }
    CHECK_INT(xenus_audit_log(0, "x", 0, "bad"), XENUS_ERR_ARG,
              "invalid event rejected");
    CHECK_INT(xenus_audit_log(XENUS_AUDIT_EVENT_COUNT, "x", 0, "bad"),
              XENUS_ERR_ARG, "out-of-range event rejected");
    CHECK_INT(xenus_audit_clear(), XENUS_OK, "audit clear");
    CHECK_INT(xenus_audit_count(), 0, "audit ring cleared");
    CHECK_INT(xenus_audit_total(XENUS_AUDIT_PROCESS_BLOCKED), 0,
              "audit counters cleared");
}

/* ------------------------------------------------------ persistence ---- */

static void test_persistence(const char *example)
{
    char path[300], subj[64];
    char *real_ex;
    struct stat st;
    char conf[360];
    xenus_security_app_t app;

    snprintf(path, sizeof(path), "%s/persist.sh", root);
    write_file(path, "#!/bin/sh\nexit 0\n", 0755);
    CHECK_INT(xenus_security_register_app(path, "Persist", subj,
                                          sizeof(subj)), XENUS_OK,
              "register persist app");
    CHECK_INT(xenus_trust_set(path, XENUS_TRUST_TRUSTED), XENUS_OK,
              "persist trust");
    CHECK_INT(xenus_security_set_capabilities(subj,
                                              XENUS_CAP_FS_READ |
                                              ((uint32_t)1u << 20)),
              XENUS_ERR_ARG, "bad cap rejected");
    CHECK_INT(xenus_security_set_capabilities(subj,
                                              XENUS_CAP_FS_READ),
              XENUS_OK, "persist caps");
    CHECK_INT(xenus_policy_set(XENUS_POL_DENY_UNTRUSTED_EXEC, 1), XENUS_OK,
              "persist policy");

    real_ex = realpath(example, NULL);
    CHECK(real_ex != NULL, "realpath for plugin trust");
    if (real_ex)
        CHECK_INT(xenus_trust_set(real_ex, XENUS_TRUST_TRUSTED), XENUS_OK,
                  "trust example persisted");

    snprintf(conf, sizeof(conf), "%s/security.conf", sec_dir);
    CHECK_INT(xenus_security_save(), XENUS_OK, "explicit save");
    CHECK(stat(conf, &st) == 0, "store file exists");
    CHECK((st.st_mode & 0777) == 0600, "store file mode 0600");
    CHECK(strstr(xenus_security_dir(), sec_dir) != NULL, "dir exposed");

    xenus_security_shutdown();
    CHECK_INT(xenus_security_init(sec_dir), XENUS_OK, "re-init from store");
    CHECK_INT(xenus_trust_get(path), XENUS_TRUST_TRUSTED, "trust persisted");
    CHECK(xenus_security_app_count() > 0, "apps persisted");
    {
        int found = 0;
        int i;
        int n = xenus_security_app_count();

        for (i = 0; i < n; i++) {
            if (xenus_security_app_get(i, &app) == XENUS_OK &&
                strcmp(app.path, path) == 0) {
                found = 1;
                break;
            }
        }
        CHECK(found, "app lookup after reload");
        CHECK(strcmp(app.subject, subj) == 0, "app subject persisted");
        CHECK_INT(app.caps, XENUS_CAP_FS_READ, "caps persisted");
    }
    CHECK_INT(xenus_policy_get(XENUS_POL_DENY_UNTRUSTED_EXEC), 1,
              "policy persisted");
    if (real_ex) {
        char reason[160];
        CHECK_INT(xenus_security_check_plugin(real_ex, reason, sizeof(reason)),
                  XENUS_OK, "trusted plugin still accepted after reload");
        free(real_ex);
    }
    xenus_security_shutdown();
}

int main(int argc, char **argv)
{
    char content[320];
    const char *example = argc > 1 ? argv[1] : "";

    if (argc < 2 || !example[0] || !exists(example)) {
        fprintf(stderr, "usage: %s <example.so>\n", argv[0]);
        return 2;
    }
    snprintf(root, sizeof(root), "/tmp/xenus-sec-XXXXXX");
    if (!mkdtemp(root)) {
        perror("mkdtemp");
        return 2;
    }
    snprintf(sec_dir, sizeof(sec_dir), "%s/security", root);
    snprintf(payload, sizeof(payload), "%s/payload.sh", root);
    snprintf(marker_allow, sizeof(marker_allow), "%s/allowed.marker", root);
    snprintf(content, sizeof(content), "#!/bin/sh\ntouch %s\n",
             marker_allow);
    write_file(payload, content, 0755);

    CHECK_INT(xenus_security_init(sec_dir), XENUS_OK, "security init");

    test_features();
    test_paths_and_policies();
    test_capabilities();
    test_exec_gate();
    test_plugin_gate(example);
    test_trust_lifecycle();
    test_spawn();
    test_sandbox();
    test_audit();
    test_persistence(example);

    printf("security_test: %d checks, %d failures\n", checks, fails);
    (void)payload;
    return fails ? 1 : 0;
}
