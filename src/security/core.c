#define _DEFAULT_SOURCE
/*
 * XENUS Security Center - core: lifecycle, protection status, plugin gate
 * and exec gate.  Every decision defaults to DENY; only verified kernel
 * mechanisms may reduce it to RESTRICT/SANDBOX.
 */
#include <xenus/security.h>

#include "security_internal.h"

#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

static int inited;
static int initing;

void xenus__ensure(void)
{
    if (inited || initing)
        return;
    initing = 1;
    (void)xenus__store_start(NULL, 0);
    inited = 1;
    initing = 0;
}

int xenus_security_init(const char *dir)
{
    if (initing)
        return XENUS_ERR_STATE;
    initing = 1;
    (void)xenus__store_start(dir, 1);
    inited = 1;
    initing = 0;
    (void)xenus_security_features(NULL);
    return XENUS_OK;
}

void xenus_security_shutdown(void)
{
    if (!inited)
        return;
    xenus__store_stop();
    xenus_audit_clear();
    inited = 0;
}

const char *xenus_security_dir(void)
{
    xenus__ensure();
    return xenus__store_dir();
}

/* ------------------------------------------------------------- status -- */

static int restrict_ready(const xenus_security_features_t *f)
{
    return f->no_new_privs == XENUS_FEATURE_AVAILABLE &&
           f->rlimit == XENUS_FEATURE_AVAILABLE;
}

static int full_ready(const xenus_security_features_t *f)
{
    return restrict_ready(f) && f->seccomp == XENUS_FEATURE_AVAILABLE;
}

int xenus_security_status(xenus_security_status_t *out)
{
    xenus_security_features_t f;
    int score = 30;                 /* access-control gate + audit ring */
    int i;
    int n = xenus_security_app_count();

    if (!out)
        return XENUS_ERR_ARG;
    xenus__ensure();
    memset(out, 0, sizeof(*out));
    (void)xenus_security_features(&f);

    if (f.no_new_privs == XENUS_FEATURE_AVAILABLE)
        score += 10;
    if (f.rlimit == XENUS_FEATURE_AVAILABLE)
        score += 10;
    if (f.seccomp == XENUS_FEATURE_AVAILABLE)
        score += 20;
    if (f.fs == XENUS_FEATURE_AVAILABLE)
        score += 10;
    if (f.fs_permissions == XENUS_FEATURE_AVAILABLE)
        score += 10;
    if (f.uid_gid == XENUS_FEATURE_AVAILABLE)
        score += 5;
    if (f.apparmor_enforced)
        score += 5;
    if (score > 100)
        score = 100;
    out->score = score;
    out->policy_active = f.policy_active;
    out->sandbox_ready = restrict_ready(&f);
    out->audit_events = xenus_audit_count();
    for (i = 0; i < n; i++) {
        xenus_security_app_t app;

        if (xenus_security_app_get(i, &app) != XENUS_OK)
            continue;
        out->tracked_apps++;
        if (app.trust == XENUS_TRUST_TRUSTED)
            out->trusted_apps++;
        else if (app.trust == XENUS_TRUST_BLOCKED)
            out->blocked_apps++;
    }
    if (score >= 85)
        snprintf(out->headline, sizeof(out->headline), "Protected");
    else if (score >= 60)
        snprintf(out->headline, sizeof(out->headline), "Protected (limited)");
    else if (score >= 40)
        snprintf(out->headline, sizeof(out->headline), "Basic protection");
    else
        snprintf(out->headline, sizeof(out->headline), "Limited protection");

    snprintf(out->detail, sizeof(out->detail),
             "Access control + audit active. Sandbox %s; seccomp %s; "
             "AppArmor %s; fs permissions %s; UID/GID %s%s%s",
             xenus_feature_state_name(f.sandbox),
             xenus_feature_state_name(f.seccomp),
             f.apparmor_enforced ? "confined"
             : f.apparmor == XENUS_FEATURE_AVAILABLE ? "supported (no profile)"
                                                    : "unavailable",
             xenus_feature_state_name(f.fs_permissions),
             xenus_feature_state_name(f.uid_gid),
             f.proot ? "; PRoot" : "",
             f.android ? "; Android" : "");
    return XENUS_OK;
}

int xenus_security_is_protected(void)
{
    xenus_security_status_t st;

    if (xenus_security_status(&st) != XENUS_OK)
        return 0;
    return st.score >= 50;
}

/* --------------------------------------------------------- plugin gate -- */

static void set_reason(char *reason, size_t len, const char *text)
{
    if (reason && len)
        snprintf(reason, len, "%s", text ? text : "");
}

int xenus_security_check_plugin(const char *path, char *reason,
                                size_t reason_len)
{
    struct stat st;
    int trust;

    set_reason(reason, reason_len, "rejected");
    xenus__ensure();
    if (xenus_path_is_safe(path) != XENUS_OK) {
        xenus_audit_log(XENUS_AUDIT_PLUGIN_REJECTED, path ? path : "-", 90,
                        "unsafe plugin path");
        set_reason(reason, reason_len, "unsafe plugin path");
        return XENUS_ERR;
    }
    if (lstat(path, &st) != 0 || !S_ISREG(st.st_mode) || S_ISLNK(st.st_mode)) {
        xenus_audit_log(XENUS_AUDIT_PLUGIN_REJECTED, path, 80,
                        "plugin is not a regular file");
        set_reason(reason, reason_len, "plugin is not a regular file");
        return XENUS_ERR;
    }
    trust = xenus_trust_get(path);
    if (trust == XENUS_TRUST_BLOCKED) {
        xenus_audit_log(XENUS_AUDIT_PLUGIN_REJECTED, path, 100,
                        "plugin is blocked");
        set_reason(reason, reason_len, "plugin is blocked");
        return XENUS_ERR;
    }
    if (trust != XENUS_TRUST_TRUSTED) {
        int require = xenus_policy_get(XENUS_POL_REQUIRE_TRUSTED_PLUGINS);
        int allow = xenus_policy_get(XENUS_POL_ALLOW_UNTRUSTED_PLUGINS);

        if (require || !allow) {
            xenus_audit_log(XENUS_AUDIT_PLUGIN_REJECTED, path, 80,
                            "untrusted plugin rejected");
            xenus_audit_log(XENUS_AUDIT_TRUST_REQUIRED, path, 80,
                            "in-process load requires TRUSTED");
            set_reason(reason, reason_len,
                       "in-process plugin load requires TRUSTED");
            return XENUS_ERR;
        }
        xenus_audit_log(XENUS_AUDIT_PERMISSION_CHANGED, path, 60,
                        "untrusted plugin allowed by policy");
    } else {
        xenus_audit_log(XENUS_AUDIT_PLUGIN_TRUSTED, path, 0,
                        "trust check ok");
    }
    set_reason(reason, reason_len, "ok");
    return XENUS_OK;
}

/* ----------------------------------------------------------- exec gate -- */

static char last_exec_subject[XENUS_PATH_MAX];

const char *xenus__last_exec_subject(void)
{
    return last_exec_subject;
}

static int first_word(const char *cmd, char *out, size_t out_len)
{
    const char *p = cmd;
    size_t n = 0;

    if (!cmd || !out || out_len == 0)
        return 0;
    for (;;) {
        const char *start;
        int quoted = 0;
        int is_assign = 0;

        while (*p == ' ' || *p == '\t')
            p++;
        if (!*p)
            break;
        start = p;
        n = 0;
        while (*p && (quoted || (*p != ' ' && *p != '\t'))) {
            if (*p == '\'' || *p == '"') {
                char q = *p;

                if (!quoted) {
                    quoted = q;
                    p++;
                    continue;
                }
                if (quoted == q) {
                    quoted = 0;
                    p++;
                    continue;
                }
            }
            if (n + 1 < out_len)
                out[n++] = *p;
            p++;
        }
        out[n] = '\0';
        if (n == 0)
            break;
        {
            const char *q = start;

            while (q < p && *q != '/' && *q != '=')
                q++;
            is_assign = (*q == '=' && q > start);
        }
        if (!is_assign)
            return 1;
    }
    out[0] = '\0';
    return 0;
}

static int copy_resolved(char *out, size_t out_len, char *rp)
{
    size_t n;

    if (!rp)
        return 0;
    n = strlen(rp);
    if (n == 0 || n >= out_len) {
        free(rp);
        return 0;
    }
    memcpy(out, rp, n + 1);
    free(rp);
    return 1;
}

static int resolve_target(const char *word, char *out, size_t out_len)
{
    const char *path_env;
    char cand[XENUS_PATH_MAX];

    if (!word || !*word || !out || out_len == 0)
        return 0;
    if (strchr(word, '/')) {
        if (copy_resolved(out, out_len, realpath(word, NULL)))
            return 1;
        if (word[0] == '/' && strlen(word) < out_len) {
            snprintf(out, out_len, "%s", word);
            return 1;
        }
        return 0;
    }
    path_env = getenv("PATH");
    if (!path_env || !*path_env)
        path_env = "/usr/local/bin:/usr/bin:/bin";
    while (*path_env) {
        const char *sep = strchr(path_env, ':');
        size_t dlen = sep ? (size_t)(sep - path_env) : strlen(path_env);

        if (dlen > 0 && dlen + 1 + strlen(word) + 1 < sizeof(cand)) {
            int w = snprintf(cand, sizeof(cand), "%.*s/%s",
                             (int)dlen, path_env, word);

            if (w > 0 && (size_t)w < sizeof(cand) &&
                access(cand, X_OK) == 0) {
                if (copy_resolved(out, out_len, realpath(cand, NULL)))
                    return 1;
                snprintf(out, out_len, "%s", cand);
                return 1;
            }
        }
        if (!sep)
            break;
        path_env = sep + 1;
    }
    return 0;
}

static int command_requires_shell(const char *cmd)
{
    static const char meta[] = "|&;<>()$`\\\"'*?[]{}~!\n=";

    return cmd && strpbrk(cmd, meta) != NULL;
}

static int system_path(const char *path)
{
    static const char *const prefixes[] = {
        "/bin/", "/sbin/", "/usr/bin/", "/usr/sbin/", "/usr/lib/",
        "/usr/libexec/", "/lib/", "/lib64/", "/usr/local/bin/", NULL
    };
    int i;

    for (i = 0; prefixes[i]; i++) {
        if (strncmp(path, prefixes[i], strlen(prefixes[i])) == 0)
            return 1;
    }
    return 0;
}

static int system_trusted(const char *path)
{
    struct stat st;

    if (!system_path(path))
        return 0;
    if (stat(path, &st) != 0 || !S_ISREG(st.st_mode))
        return 0;
    if (st.st_uid != 0)
        return 0;
    if (st.st_mode & (S_IWGRP | S_IWOTH))
        return 0;
    return 1;
}

static int deny_exec(const char *subject, int risk, const char *detail)
{
    xenus_audit_log(XENUS_AUDIT_PROCESS_BLOCKED, subject, risk, detail);
    return XENUS_OK;
}

int xenus_security_gate_exec(const char *cmd, xenus_decision_t *out)
{
    char word[XENUS_PATH_MAX];
    char target[XENUS_PATH_MAX];
    xenus_security_features_t f;
    xenus_security_app_t app;
    int have_app;
    int trust;
    int have_target;
    int have_word;

    if (!out)
        return XENUS_ERR_ARG;
    *out = XENUS_DECIDE_DENY;
    if (!cmd || !*cmd)
        return XENUS_ERR_ARG;
    xenus__ensure();
    (void)xenus_security_features(&f);

    last_exec_subject[0] = '\0';
    have_word = first_word(cmd, word, sizeof(word));
    have_target = have_word && resolve_target(word, target, sizeof(target));

    if (!have_word || command_requires_shell(cmd)) {
        snprintf(last_exec_subject, sizeof(last_exec_subject), "%.*s",
                 (int)(sizeof(last_exec_subject) - 1),
                 have_word ? word : "-");
        return deny_exec(last_exec_subject, 95,
                         "shell command requires dedicated validation");
    }
    snprintf(last_exec_subject, sizeof(last_exec_subject), "%.*s",
             (int)(sizeof(last_exec_subject) - 1),
             have_target ? target : word);
    if (!have_target)
        return deny_exec(last_exec_subject, 70, "target not resolvable");

    have_app = xenus__app_by_path(target, &app) == XENUS_OK;
    trust = have_app ? app.trust : XENUS_TRUST_UNKNOWN;

    if (have_app && trust == XENUS_TRUST_BLOCKED)
        return deny_exec(target, 95, "application trust is blocked");
    if (have_app && !(app.caps & XENUS_CAP_FS_EXEC))
        return deny_exec(target, 90, "fs.exec permission not granted");

    if (trust == XENUS_TRUST_TRUSTED) {
        *out = XENUS_DECIDE_ALLOW;
        return XENUS_OK;
    }
    if (trust == XENUS_TRUST_UNKNOWN && system_trusted(target)) {
        *out = XENUS_DECIDE_ALLOW;
        return XENUS_OK;
    }
    if (trust == XENUS_TRUST_UNKNOWN &&
        xenus_policy_get(XENUS_POL_DENY_UNTRUSTED_EXEC)) {
        return deny_exec(target, 80, "untrusted executables are denied");
    }
    if (trust == XENUS_TRUST_UNTRUSTED && full_ready(&f)) {
        *out = XENUS_DECIDE_SANDBOX;
        return XENUS_OK;
    }
    if (restrict_ready(&f)) {
        *out = XENUS_DECIDE_RESTRICT;
        return XENUS_OK;
    }
    xenus_audit_log(XENUS_AUDIT_FEATURE_UNAVAILABLE, target, 80,
                    "no verified sandbox mechanism for untrusted target");
    return deny_exec(target, 90,
                     "untrusted target denied: no sandbox mechanism");
}
