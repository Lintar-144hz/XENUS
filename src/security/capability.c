/*
 * XENUS Security Center - capability access control.
 *
 * Capabilities are per-subject bit masks.  Unknown subjects hold nothing,
 * and every check is fail-closed.  In-process checks are policy-level
 * mediation; kernel enforcement only comes from the sandbox tier.
 */
#include <xenus/security.h>

#include "security_internal.h"

#include <stdio.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/resource.h>

static const struct {
    const char *name;
    uint32_t cap;
} cap_names[] = {
    { "fs.read", XENUS_CAP_FS_READ },
    { "fs.write", XENUS_CAP_FS_WRITE },
    { "fs.exec", XENUS_CAP_FS_EXEC },
    { "fs.watch", XENUS_CAP_FS_WATCH },
    { "net", XENUS_CAP_NET },
    { "device", XENUS_CAP_DEVICE },
    { "spawn", XENUS_CAP_SPAWN },
    { "config", XENUS_CAP_CONFIG },
    { "audit", XENUS_CAP_AUDIT },
    { "plugin.load", XENUS_CAP_PLUGIN_LOAD }
};

int xenus_security_grant(const char *subject, uint32_t caps)
{
    int rc;

    if (!subject || !*subject || caps == 0)
        return XENUS_ERR_ARG;
    rc = xenus__subject_store_add(subject, caps, 0, 0);
    if (rc == XENUS_OK)
        xenus_audit_log(XENUS_AUDIT_CAPABILITY_GRANTED, subject, 0,
                        "capabilities granted");
    return rc;
}

int xenus_security_revoke(const char *subject, uint32_t caps)
{
    int rc;

    if (!subject || !*subject || caps == 0)
        return XENUS_ERR_ARG;
    rc = xenus__subject_store_add(subject, 0, 1, caps);
    if (rc == XENUS_OK)
        xenus_audit_log(XENUS_AUDIT_PERMISSION_CHANGED, subject, 0,
                        "capabilities revoked");
    return rc;
}

int xenus_security_set_capabilities(const char *subject, uint32_t caps)
{
    int rc;

    if (!subject || !*subject || (caps & ~(uint32_t)0x3ffu) != 0)
        return XENUS_ERR_ARG;
    rc = xenus__subject_store_set(subject, caps);
    if (rc == XENUS_OK)
        xenus_audit_log(XENUS_AUDIT_PERMISSION_CHANGED, subject, 0,
                        "capability set updated");
    return rc;
}

int xenus_security_has(const char *subject, uint32_t caps)
{
    uint32_t have = 0;

    if (!subject || !*subject || caps == 0)
        return 0;
    if (xenus__subject_caps(subject, &have) != XENUS_OK)
        return 0;
    return (have & caps) == caps;
}

int xenus_security_check(const char *subject, uint32_t caps)
{
    if (!subject || !*subject || caps == 0) {
        xenus_audit_log(XENUS_AUDIT_CAPABILITY_DENIED,
                        subject ? subject : "-", 0,
                        "invalid capability request");
        return XENUS_ERR;
    }
    if (!xenus_security_has(subject, caps)) {
        xenus_audit_log(XENUS_AUDIT_CAPABILITY_DENIED, subject, 50,
                        "capability not granted");
        return XENUS_ERR;
    }
    return XENUS_OK;
}

uint32_t xenus_capability_from_name(const char *name)
{
    size_t i;

    if (!name)
        return XENUS_CAP_NONE;
    for (i = 0; i < sizeof(cap_names) / sizeof(cap_names[0]); i++) {
        if (strcmp(cap_names[i].name, name) == 0)
            return cap_names[i].cap;
    }
    return XENUS_CAP_NONE;
}

const char *xenus_capability_name(uint32_t cap)
{
    size_t i;

    if (cap == XENUS_CAP_NONE)
        return "none";
    for (i = 0; i < sizeof(cap_names) / sizeof(cap_names[0]); i++) {
        if (cap_names[i].cap == cap)
            return cap_names[i].name;
    }
    return "mixed";
}

const char *xenus_capability_enforcement(uint32_t cap)
{
    xenus_security_features_t f;
    uint32_t v = cap;
    int bits = 0;

    if (cap == XENUS_CAP_NONE)
        return "none";
    while (v) {
        bits += (int)(v & 1u);
        v >>= 1;
    }
    if (bits != 1)
        return "mixed";
    xenus_security_features(&f);
    switch (cap) {
    case XENUS_CAP_NET:
    case XENUS_CAP_SPAWN:
        if (f.seccomp == XENUS_FEATURE_AVAILABLE)
            return "KERNEL-ENFORCED";
        return "POLICY-LEVEL ONLY";
    case XENUS_CAP_FS_READ:
    case XENUS_CAP_FS_WRITE:
    case XENUS_CAP_FS_EXEC:
        if (f.fs == XENUS_FEATURE_AVAILABLE &&
            f.seccomp == XENUS_FEATURE_AVAILABLE)
            return "KERNEL-ENFORCED";
        if (f.seccomp == XENUS_FEATURE_AVAILABLE ||
            f.no_new_privs == XENUS_FEATURE_AVAILABLE)
            return "LIMITED";
        return "POLICY-LEVEL ONLY";
    default:
        return "BYPASSABLE";
    }
}

int xenus_security_restrict_self(void)
{
    struct rlimit rl;
    int ok = 1;

    if (prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0)
        ok = 0;
    rl.rlim_cur = 0;
    rl.rlim_max = 0;
    if (setrlimit(RLIMIT_CORE, &rl) != 0)
        ok = 0;
    return ok ? XENUS_OK : XENUS_ERR;
}
