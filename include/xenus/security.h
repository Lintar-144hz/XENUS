/*
 * XENUS Security Center - public backend API.
 *
 * The Security Center is the single security authority of XENUS:
 *   - application trust registry (path based, persistent)
 *   - capability based access control (default deny, persistent)
 *   - exec / plugin gates wired to every launch path
 *   - Linux mechanism detection (no_new_privs, rlimits, seccomp, mount
 *     namespace, filesystem permissions, UID/GID, AppArmor)
 *   - PRoot / Android capability detection
 *   - audit ring with short metadata only
 *
 * Honest-by-design: a control is reported active only when the mechanism
 * behind it is really present and wired.  In-process capability checks are
 * policy-level mediation and are labelled as such; kernel containment only
 * comes from the verified sandbox tiers.  No scanner, no decoys.
 */
#ifndef XENUS_APP_SECURITY_H
#define XENUS_APP_SECURITY_H

#include <xenus/common.h>

#ifdef __cplusplus
extern "C" {
#endif

#define XENUS_PATH_MAX 1024
#define XENUS_AUDIT_RING 128
#define XENUS_TRUST_MAX 32
#define XENUS_SECURITY_APPS 64
#define XENUS_CAP_SUBJECTS 32
#define XENUS_POLICY_MAX 8

/* ------------------------------------------------------------ lifecycle -- */

/* dir == NULL selects $XENUS_SECURITY_DIR, then $XDG_CONFIG_HOME/xenus/
 * security, then $HOME/.config/xenus/security.  Explicit init enables
 * persistence; lazy access before init works in memory only. */
int xenus_security_init(const char *dir);
void xenus_security_shutdown(void);
const char *xenus_security_dir(void);
int xenus_security_save(void);

/* --------------------------------------------------------------- trust -- */

typedef enum {
    XENUS_TRUST_UNKNOWN = 0,
    XENUS_TRUST_TRUSTED = 1,
    XENUS_TRUST_UNTRUSTED = 2,
    XENUS_TRUST_BLOCKED = 3
} xenus_trust_t;

int xenus_trust_get(const char *path);
int xenus_trust_set(const char *path, int trust);
int xenus_trust_forget(const char *path);

/* ------------------------------------------------------ capabilities --- */

typedef enum {
    XENUS_CAP_NONE        = 0,
    XENUS_CAP_FS_READ     = 1u << 0,
    XENUS_CAP_FS_WRITE    = 1u << 1,
    XENUS_CAP_FS_EXEC     = 1u << 2,
    XENUS_CAP_FS_WATCH    = 1u << 3,
    XENUS_CAP_NET         = 1u << 4,
    XENUS_CAP_DEVICE      = 1u << 5,
    XENUS_CAP_SPAWN       = 1u << 6,
    XENUS_CAP_CONFIG      = 1u << 7,
    XENUS_CAP_AUDIT       = 1u << 8,
    XENUS_CAP_PLUGIN_LOAD = 1u << 9
} xenus_capability_t;

#define XENUS_CAP_PLUGIN_DEFAULT \
    (XENUS_CAP_FS_READ | XENUS_CAP_CONFIG | XENUS_CAP_AUDIT)
#define XENUS_CAP_APP_DEFAULT \
    (XENUS_CAP_FS_READ | XENUS_CAP_FS_EXEC)

int xenus_security_grant(const char *subject, uint32_t caps);
int xenus_security_revoke(const char *subject, uint32_t caps);
int xenus_security_set_capabilities(const char *subject, uint32_t caps);
int xenus_security_has(const char *subject, uint32_t caps);
int xenus_security_check(const char *subject, uint32_t caps);
uint32_t xenus_capability_from_name(const char *name);
const char *xenus_capability_name(uint32_t cap);
const char *xenus_capability_enforcement(uint32_t cap);

/* --------------------------------------------------------- app registry -- */

typedef struct xenus_security_app {
    char path[XENUS_PATH_MAX];
    char subject[48];
    char label[64];
    uint32_t caps;
    int trust;                       /* xenus_trust_t */
} xenus_security_app_t;

/* Resolve and track an application executable.  New applications get the
 * minimal default capability set (FS_READ | FS_EXEC). */
int xenus_security_register_app(const char *path, const char *label,
                                char *subject_out, size_t subject_len);
int xenus_security_app_count(void);
int xenus_security_app_get(int index, xenus_security_app_t *out);
int xenus_security_app_set_trust(const char *path, int trust);

/* ------------------------------------------------------------- policy -- */

typedef enum {
    XENUS_POL_ALLOW_UNTRUSTED_PLUGINS = 0, /* default 0 */
    XENUS_POL_REQUIRE_TRUSTED_PLUGINS,     /* default 1 */
    XENUS_POL_DENY_UNTRUSTED_EXEC,         /* default 0: sandbox if possible */
    XENUS_POL_COUNT
} xenus_policy_key_t;

int xenus_policy_set(int key, int value);
int xenus_policy_get(int key);
int xenus_policy_default(int key);
int xenus_policy_reset(void);
const char *xenus_policy_name(int key);

/* --------------------------------------------------------------- path -- */

int xenus_path_is_safe(const char *path);

/* -------------------------------------------------------------- audit -- */

typedef enum {
    XENUS_AUDIT_POLICY_CHANGED = 1,
    XENUS_AUDIT_TRUST_CHANGED,
    XENUS_AUDIT_PERMISSION_CHANGED,
    XENUS_AUDIT_CAPABILITY_DENIED,
    XENUS_AUDIT_CAPABILITY_GRANTED,
    XENUS_AUDIT_POLICY_DENIED,
    XENUS_AUDIT_PROCESS_BLOCKED,
    XENUS_AUDIT_PROCESS_RESTRICTED,
    XENUS_AUDIT_SANDBOX_CREATED,
    XENUS_AUDIT_SANDBOX_FAILED,
    XENUS_AUDIT_PLUGIN_REJECTED,
    XENUS_AUDIT_PLUGIN_TRUSTED,
    XENUS_AUDIT_TRUST_REQUIRED,
    XENUS_AUDIT_FEATURE_UNAVAILABLE,
    XENUS_AUDIT_EVENT_COUNT
} xenus_audit_event_t;

typedef struct xenus_audit_entry {
    uint32_t time_ms;
    int16_t event;
    int16_t risk;
    char subject[96];
    char detail[96];
} xenus_audit_entry_t;

int xenus_audit_log(int event, const char *subject, int risk,
                    const char *detail);
int xenus_audit_count(void);
int xenus_audit_get(int index, xenus_audit_entry_t *out);
uint32_t xenus_audit_total(int event);
int xenus_audit_clear(void);
const char *xenus_audit_event_name(int event);

/* ------------------------------------------------------ feature probes -- */

typedef enum {
    XENUS_FEATURE_UNAVAILABLE = 0,
    XENUS_FEATURE_LIMITED = 1,
    XENUS_FEATURE_AVAILABLE = 2
} xenus_feature_state_t;

typedef struct xenus_security_features {
    xenus_feature_state_t kernel_enforcement; /* nnp + rlimit + seccomp */
    xenus_feature_state_t no_new_privs;
    xenus_feature_state_t rlimit;
    xenus_feature_state_t seccomp;
    xenus_feature_state_t fs;                 /* mount namespace isolation */
    xenus_feature_state_t sandbox;            /* best practical tier */
    xenus_feature_state_t apparmor;           /* kernel support detected */
    xenus_feature_state_t fs_permissions;     /* kernel-enforced mode/owner */
    xenus_feature_state_t uid_gid;            /* real credential separation */
    int apparmor_enforced;                    /* current process confined */
    int android;                              /* Android / Termux host */
    int proot;                                /* PRoot environment */
    int policy_active;                        /* access control gate present */
} xenus_security_features_t;

const char *xenus_feature_state_name(xenus_feature_state_t state);
int xenus_security_features(xenus_security_features_t *out);

/* ------------------------------------------------------------- status --- */

typedef struct xenus_security_status {
    int score;                       /* 0..100, honest active controls only */
    int tracked_apps;
    int trusted_apps;
    int blocked_apps;
    int policy_active;
    int sandbox_ready;
    int audit_events;
    char headline[64];
    char detail[192];
} xenus_security_status_t;

int xenus_security_status(xenus_security_status_t *out);
int xenus_security_is_protected(void);

/* ------------------------------------------------- enforcement gates --- */

typedef enum {
    XENUS_DECIDE_ALLOW = 0,
    XENUS_DECIDE_RESTRICT,
    XENUS_DECIDE_SANDBOX,
    XENUS_DECIDE_DENY
} xenus_decision_t;

/* Gate for spawning a command through XENUS (fail-closed). */
int xenus_security_gate_exec(const char *cmd, xenus_decision_t *out);

/* Gate for loading a native plugin in-process. */
int xenus_security_check_plugin(const char *path, char *reason,
                                size_t reason_len);

typedef enum {
    XENUS_SANDBOX_NONE = 0,
    XENUS_SANDBOX_RESTRICT = 1,
    XENUS_SANDBOX_FULL = 2
} xenus_sandbox_tier_t;

int xenus_sandbox_apply(xenus_sandbox_tier_t tier);
const char *xenus_sandbox_tier_name(xenus_sandbox_tier_t tier);
int xenus_security_restrict_self(void);

/* Used by src/util.c spawn() for fail-closed audit metadata. */
const char *xenus__last_exec_subject(void);

#ifdef __cplusplus
}
#endif

#endif /* XENUS_APP_SECURITY_H */
