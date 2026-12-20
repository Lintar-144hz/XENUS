#define _DEFAULT_SOURCE
/*
 * XENUS Security Center - persistent store: application trust, capability
 * subjects, policy switches and application registry.
 *
 * Fixed-size tables, fail-closed validation, atomic save with O_EXCL temp
 * file.  The store never stores file contents or secrets.
 */
#include <xenus/security.h>

#include "security_internal.h"

#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <unistd.h>

typedef struct {
    int used;
    char path[XENUS_PATH_MAX];
    char subject[48];
    char label[64];
    int trust;
} app_slot_t;

typedef struct {
    int used;
    char name[48];
    uint32_t caps;
} subject_slot_t;

static app_slot_t apps[XENUS_SECURITY_APPS];
static subject_slot_t subjects[XENUS_CAP_SUBJECTS];
static int policies[XENUS_POLICY_MAX];
static int policy_ready;
static char sec_dir[XENUS_PATH_MAX];
static int persist_enabled;
static int store_ready;

static const int policy_defaults[XENUS_POLICY_MAX] = {
    0,  /* allow untrusted plugins */
    1,  /* require trusted plugins */
    0   /* deny untrusted executables outright */
};

static const char *const policy_names[XENUS_POLICY_MAX] = {
    "Allow untrusted plugins",
    "Require trusted plugins",
    "Deny untrusted executables"
};

static void policy_ensure(void)
{
    int i;

    if (policy_ready)
        return;
    for (i = 0; i < XENUS_POLICY_MAX; i++)
        policies[i] = policy_defaults[i];
    policy_ready = 1;
}

int xenus_path_is_safe(const char *path)
{
    size_t len;
    size_t i;

    if (!path || !*path)
        return XENUS_ERR_ARG;
    len = strlen(path);
    if (len >= XENUS_PATH_MAX)
        return XENUS_ERR_ARG;
    if (path[0] != '/')
        return XENUS_ERR_ARG;
    for (i = 0; i < len; i++) {
        unsigned char c = (unsigned char)path[i];

        if (c < 0x20 || c == 0x7f)
            return XENUS_ERR_ARG;
    }
    for (i = 0; i + 1 < len; i++) {
        if (path[i] == '.' && path[i + 1] == '.' &&
            (i == 0 || path[i - 1] == '/') &&
            (i + 2 >= len || path[i + 2] == '/'))
            return XENUS_ERR;
    }
    return XENUS_OK;
}

static void copy_clean(char *dst, size_t dst_len, const char *src)
{
    size_t n = 0;

    if (!dst || dst_len == 0)
        return;
    if (!src)
        src = "";
    while (*src && n + 1 < dst_len) {
        unsigned char c = (unsigned char)*src++;

        if (c == '\t' || c == '\n' || c == '\r' || c < 0x20)
            c = ' ';
        dst[n++] = (char)c;
    }
    dst[n] = '\0';
}

static uint32_t path_hash(const char *s)
{
    uint32_t h = 2166136261u;

    while (s && *s) {
        h ^= (unsigned char)*s++;
        h *= 16777619u;
    }
    return h;
}

static app_slot_t *app_find_path(const char *path)
{
    int i;

    if (!path)
        return NULL;
    for (i = 0; i < XENUS_SECURITY_APPS; i++) {
        if (apps[i].used && strcmp(apps[i].path, path) == 0)
            return &apps[i];
    }
    return NULL;
}

static int subject_valid_name(const char *name)
{
    size_t n;

    if (!name || !*name)
        return 0;
    n = strlen(name);
    if (n >= 48)
        return 0;
    return 1;
}

static subject_slot_t *subject_find(const char *name)
{
    int i;

    if (!subject_valid_name(name))
        return NULL;
    for (i = 0; i < XENUS_CAP_SUBJECTS; i++) {
        if (subjects[i].used && strcmp(subjects[i].name, name) == 0)
            return &subjects[i];
    }
    return NULL;
}

static subject_slot_t *subject_create(const char *name, int *is_new)
{
    subject_slot_t *s = subject_find(name);
    int i;

    if (is_new)
        *is_new = 0;
    if (s)
        return s;
    for (i = 0; i < XENUS_CAP_SUBJECTS; i++) {
        if (!subjects[i].used) {
            subjects[i].used = 1;
            copy_clean(subjects[i].name, sizeof(subjects[i].name), name);
            subjects[i].caps = 0;
            if (is_new)
                *is_new = 1;
            return &subjects[i];
        }
    }
    return NULL;
}

int xenus__subject_caps(const char *subject, uint32_t *out)
{
    subject_slot_t *s = subject_find(subject);

    if (!s)
        return XENUS_ERR_NOT_FOUND;
    if (out)
        *out = s->caps;
    return XENUS_OK;
}

static int subject_assign(const char *subject, uint32_t caps)
{
    subject_slot_t *s;
    int is_new = 0;

    if (!subject_valid_name(subject))
        return XENUS_ERR_ARG;
    s = subject_create(subject, &is_new);
    if (!s)
        return XENUS_ERR_FULL;
    s->caps = caps;
    return XENUS_OK;
}

int xenus__app_by_path(const char *path, xenus_security_app_t *out)
{
    app_slot_t *a = app_find_path(path);
    subject_slot_t *s;

    if (!a)
        return XENUS_ERR_NOT_FOUND;
    if (!out)
        return XENUS_OK;
    memset(out, 0, sizeof(*out));
    snprintf(out->path, sizeof(out->path), "%s", a->path);
    snprintf(out->subject, sizeof(out->subject), "%s", a->subject);
    snprintf(out->label, sizeof(out->label), "%s", a->label);
    out->trust = a->trust;
    s = subject_find(a->subject);
    out->caps = s ? s->caps : 0;
    return XENUS_OK;
}

static void make_subject(const char *path, char *out, size_t out_len)
{
    const char *base = strrchr(path, '/');
    char raw[40];
    app_slot_t *other;
    uint32_t h;

    base = base && base[1] ? base + 1 : path;
    snprintf(raw, sizeof(raw), "app:%.*s", (int)(sizeof(raw) - 5), base);
    copy_clean(out, out_len, raw);
    /* keep the subject unique if two paths share a basename */
    other = NULL;
    for (int i = 0; i < XENUS_SECURITY_APPS; i++) {
        if (!apps[i].used)
            continue;
        if (strcmp(apps[i].subject, out) == 0 &&
            strcmp(apps[i].path, path) != 0) {
            other = &apps[i];
            break;
        }
    }
    if (other) {
        h = path_hash(path);
        snprintf(raw, sizeof(raw), "app:%.*s~%02x",
                 (int)(sizeof(raw) - 9), base, (unsigned)(h & 0xffu));
        copy_clean(out, out_len, raw);
    }
}

static app_slot_t *app_create_direct(const char *path, const char *label,
                                     int *created)
{
    app_slot_t *a = app_find_path(path);
    subject_slot_t *s;
    int is_new = 0;
    int i;
    const char *base;

    if (created)
        *created = 0;
    if (a) {
        if (label && *label)
            copy_clean(a->label, sizeof(a->label), label);
        return a;
    }
    for (i = 0; i < XENUS_SECURITY_APPS; i++) {
        if (!apps[i].used) {
            a = &apps[i];
            break;
        }
    }
    if (!a)
        return NULL;
    memset(a, 0, sizeof(*a));
    a->used = 1;
    snprintf(a->path, sizeof(a->path), "%s", path);
    base = strrchr(path, '/');
    base = base && base[1] ? base + 1 : path;
    copy_clean(a->label, sizeof(a->label),
               (label && *label) ? label : base);
    a->trust = XENUS_TRUST_UNKNOWN;
    make_subject(path, a->subject, sizeof(a->subject));
    s = subject_create(a->subject, &is_new);
    if (!s) {
        a->used = 0;
        return NULL;
    }
    if (is_new)
        s->caps = XENUS_CAP_APP_DEFAULT;
    if (created)
        *created = 1;
    return a;
}

/* ----------------------------------------------------------- directories */

static int ensure_secure_dir(const char *dir)
{
    char buf[XENUS_PATH_MAX];
    char *p;
    struct stat st;

    if (xenus_path_is_safe(dir) != XENUS_OK)
        return XENUS_ERR_ARG;
    snprintf(buf, sizeof(buf), "%s", dir);
    p = buf + 1;
    while (*p) {
        if (*p == '/') {
            *p = '\0';
            if (mkdir(buf, 0700) != 0 && errno != EEXIST)
                return XENUS_ERR_IO;
            if (lstat(buf, &st) != 0 || !S_ISDIR(st.st_mode) ||
                S_ISLNK(st.st_mode))
                return XENUS_ERR_IO;
            *p = '/';
        }
        p++;
    }
    if (mkdir(buf, 0700) != 0 && errno != EEXIST)
        return XENUS_ERR_IO;
    if (lstat(buf, &st) != 0 || !S_ISDIR(st.st_mode) || S_ISLNK(st.st_mode) ||
        st.st_uid != geteuid())
        return XENUS_ERR_IO;
    if ((st.st_mode & 0777) != 0700 && chmod(buf, 0700) != 0)
        return XENUS_ERR_IO;
    return XENUS_OK;
}

static void resolve_dir(char *out, size_t out_len)
{
    const char *env = getenv("XENUS_SECURITY_DIR");
    const char *xdg = getenv("XDG_CONFIG_HOME");
    const char *home = getenv("HOME");

    if (env && *env) {
        snprintf(out, out_len, "%s", env);
        return;
    }
    if (xdg && *xdg) {
        snprintf(out, out_len, "%s/xenus/security", xdg);
        return;
    }
    if (home && *home) {
        snprintf(out, out_len, "%s/.config/xenus/security", home);
        return;
    }
    snprintf(out, out_len, "/tmp/xenus-security-%u", (unsigned)getuid());
}

/* ----------------------------------------------------------- persistence */

static int split_tabs(char *line, char **fields, int max)
{
    int n = 0;
    char *p = line;
    char *nl = strchr(line, '\n');

    if (nl)
        *nl = '\0';
    nl = strchr(line, '\r');
    if (nl)
        *nl = '\0';
    while (n < max) {
        char *t = strchr(p, '\t');

        fields[n++] = p;
        if (!t)
            break;
        *t = '\0';
        p = t + 1;
    }
    return n;
}

static int parse_hex(const char *s, uint32_t *out)
{
    char *end = NULL;
    unsigned long v;

    if (!s || !*s)
        return 0;
    errno = 0;
    v = strtoul(s, &end, 16);
    if (errno != 0 || !end || *end != '\0' || v > 0xfffffffful)
        return 0;
    *out = (uint32_t)v;
    return 1;
}

static int parse_int(const char *s, int *out)
{
    char *end = NULL;
    long v;

    if (!s || !*s)
        return 0;
    errno = 0;
    v = strtol(s, &end, 10);
    if (errno != 0 || !end || *end != '\0' || v < INT_MIN || v > INT_MAX)
        return 0;
    *out = (int)v;
    return 1;
}

static void load_file(const char *path)
{
    FILE *f;
    struct stat st;
    char line[1400];

    /* fail closed on a symlinked, foreign-owned or loose store file */
    {
        int fd = open(path, O_RDONLY | O_NOFOLLOW);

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
    }
    while (fgets(line, sizeof(line), f)) {
        char *fld[6];
        int n;
        int val;
        int pval;
        uint32_t caps;

        if (line[0] == '#' || line[0] == '\n' || line[0] == '\0')
            continue;
        n = split_tabs(line, fld, 6);
        if (n >= 3 && strcmp(fld[0], "policy") == 0 &&
            parse_int(fld[1], &val) &&
            parse_int(fld[2], &pval) && val >= 0 &&
            val < XENUS_POLICY_MAX && (pval == 0 || pval == 1)) {
            policies[val] = pval;
        } else if (n >= 3 && strcmp(fld[0], "subject") == 0 &&
                   parse_hex(fld[1], &caps) &&
                   subject_valid_name(fld[2])) {
            (void)subject_assign(fld[2], caps);
        } else if (n >= 6 && strcmp(fld[0], "app") == 0 &&
                   parse_int(fld[1], &val) &&
                   val >= XENUS_TRUST_UNKNOWN && val <= XENUS_TRUST_BLOCKED &&
                   parse_hex(fld[2], &caps) &&
                   subject_valid_name(fld[3]) &&
                   xenus_path_is_safe(fld[5]) == XENUS_OK) {
            app_slot_t *a = app_create_direct(fld[5], fld[4], NULL);

            if (!a)
                continue;
            a->trust = val;
            snprintf(a->subject, sizeof(a->subject), "%s", fld[3]);
            (void)subject_assign(a->subject, caps);
        }
    }
    fclose(f);
}

int xenus__store_save(void)
{
    char path[XENUS_PATH_MAX + 32];
    char tmp[XENUS_PATH_MAX + 64];
    int fd;
    FILE *f;
    int i;
    int failed = 0;

    if (!persist_enabled || !sec_dir[0])
        return XENUS_OK;
    if (ensure_secure_dir(sec_dir) != XENUS_OK)
        return XENUS_ERR_IO;
    snprintf(path, sizeof(path), "%s/security.conf", sec_dir);
    snprintf(tmp, sizeof(tmp), "%s/.security.conf.XXXXXX", sec_dir);
    fd = mkstemp(tmp);
    if (fd < 0)
        return XENUS_ERR_IO;
    if (fchmod(fd, 0600) != 0) {
        close(fd);
        unlink(tmp);
        return XENUS_ERR_IO;
    }
    f = fdopen(fd, "w");
    if (!f) {
        close(fd);
        unlink(tmp);
        return XENUS_ERR_IO;
    }
    fprintf(f, "# XENUS Security Center store v1\n");
    for (i = 0; i < XENUS_POLICY_MAX; i++)
        fprintf(f, "policy\t%d\t%d\n", i, policies[i] ? 1 : 0);
    for (i = 0; i < XENUS_CAP_SUBJECTS; i++) {
        if (!subjects[i].used)
            continue;
        fprintf(f, "subject\t%x\t%s\n", (unsigned)subjects[i].caps,
                subjects[i].name);
    }
    for (i = 0; i < XENUS_SECURITY_APPS; i++) {
        char label[64];
        char name[48];

        if (!apps[i].used)
            continue;
        copy_clean(label, sizeof(label), apps[i].label);
        copy_clean(name, sizeof(name), apps[i].subject);
        fprintf(f, "app\t%d\t%x\t%s\t%s\t%s\n", apps[i].trust,
                (unsigned)(subject_find(name) ? subject_find(name)->caps : 0),
                name, label, apps[i].path);
    }
    if (fflush(f) != 0 || fsync(fileno(f)) != 0)
        failed = 1;
    if (fclose(f) != 0)
        failed = 1;
    if (failed || rename(tmp, path) != 0) {
        unlink(tmp);
        return XENUS_ERR_IO;
    }
    return XENUS_OK;
}

int xenus_security_save(void)
{
    return xenus__store_save();
}

int xenus__store_start(const char *dir, int persist)
{
    char resolved[XENUS_PATH_MAX];
    char file[XENUS_PATH_MAX + 32];

    xenus__store_stop();
    if (dir && *dir)
        snprintf(resolved, sizeof(resolved), "%s", dir);
    else
        resolve_dir(resolved, sizeof(resolved));
    if (xenus_path_is_safe(resolved) != XENUS_OK) {
        /* Never fall back to a relative/hostile path. */
        snprintf(resolved, sizeof(resolved), "/tmp/xenus-security-%u",
                 (unsigned)getuid());
    }
    snprintf(sec_dir, sizeof(sec_dir), "%s", resolved);
    persist_enabled = persist ? 1 : 0;
    policy_ensure();
    store_ready = 1;
    if (persist_enabled) {
        snprintf(file, sizeof(file), "%s/security.conf", sec_dir);
        load_file(file);
    }
    return XENUS_OK;
}

void xenus__store_stop(void)
{
    memset(apps, 0, sizeof(apps));
    memset(subjects, 0, sizeof(subjects));
    memset(policies, 0, sizeof(policies));
    policy_ready = 0;
    sec_dir[0] = '\0';
    persist_enabled = 0;
    store_ready = 0;
}

const char *xenus__store_dir(void)
{
    return sec_dir;
}

/* --------------------------------------------------------------- trust -- */

int xenus_trust_get(const char *path)
{
    app_slot_t *a;

    if (xenus_path_is_safe(path) != XENUS_OK)
        return XENUS_TRUST_UNKNOWN;
    a = app_find_path(path);
    return a ? a->trust : XENUS_TRUST_UNKNOWN;
}

static const char *trust_name(int trust)
{
    switch (trust) {
    case XENUS_TRUST_TRUSTED: return "trusted";
    case XENUS_TRUST_UNTRUSTED: return "untrusted";
    case XENUS_TRUST_BLOCKED: return "blocked";
    default: return "unknown";
    }
}

int xenus_trust_set(const char *path, int trust)
{
    app_slot_t *a;

    if (xenus_path_is_safe(path) != XENUS_OK)
        return XENUS_ERR_ARG;
    if (trust != XENUS_TRUST_TRUSTED && trust != XENUS_TRUST_UNTRUSTED &&
        trust != XENUS_TRUST_BLOCKED && trust != XENUS_TRUST_UNKNOWN)
        return XENUS_ERR_ARG;
    a = app_create_direct(path, NULL, NULL);
    if (!a)
        return XENUS_ERR_FULL;
    a->trust = trust;
    (void)xenus__store_save();
    xenus_audit_log(XENUS_AUDIT_TRUST_CHANGED, path,
                    trust == XENUS_TRUST_BLOCKED ? 70 : 0,
                    trust_name(trust));
    return XENUS_OK;
}

int xenus_trust_forget(const char *path)
{
    app_slot_t *a;

    if (xenus_path_is_safe(path) != XENUS_OK)
        return XENUS_ERR_ARG;
    a = app_find_path(path);
    if (!a)
        return XENUS_ERR_NOT_FOUND;
    a->trust = XENUS_TRUST_UNKNOWN;
    (void)xenus__store_save();
    xenus_audit_log(XENUS_AUDIT_TRUST_CHANGED, path, 0, "forgotten");
    return XENUS_OK;
}

/* --------------------------------------------------- application registry */

static int resolve_app_path(const char *in, char *out, size_t out_len)
{
    char word[512];
    char cand[XENUS_PATH_MAX];
    char *rp;
    const char *space;
    size_t n;

    if (!in || !*in)
        return 0;
    space = strchr(in, ' ');
    n = space ? (size_t)(space - in) : strlen(in);
    if (n == 0 || n >= sizeof(word))
        return 0;
    memcpy(word, in, n);
    word[n] = '\0';
    if (strchr(word, '/')) {
        rp = realpath(word, NULL);
        if (!rp)
            return 0;
        snprintf(cand, sizeof(cand), "%s", rp);
        free(rp);
    } else {
        const char *path_env = getenv("PATH");
        const char *p = path_env && *path_env ? path_env
                          : "/usr/local/bin:/usr/bin:/bin";
        int found = 0;

        while (*p) {
            const char *sep = strchr(p, ':');
            size_t dlen = sep ? (size_t)(sep - p) : strlen(p);

            if (dlen > 0 && dlen + 1 + strlen(word) < sizeof(cand)) {
                snprintf(cand, sizeof(cand), "%.*s/%s", (int)dlen, p, word);
                if (access(cand, X_OK) == 0) {
                    found = 1;
                    break;
                }
            }
            if (!sep)
                break;
            p = sep + 1;
        }
        if (!found)
            return 0;
        rp = realpath(cand, NULL);
        if (!rp) {
            if (strlen(cand) >= out_len)
                return 0;
            snprintf(out, out_len, "%s", cand);
            return 1;
        }
        snprintf(cand, sizeof(cand), "%s", rp);
        free(rp);
    }
    if (strlen(cand) >= out_len || xenus_path_is_safe(cand) != XENUS_OK)
        return 0;
    snprintf(out, out_len, "%s", cand);
    return 1;
}

int xenus_security_register_app(const char *path, const char *label,
                                char *subject_out, size_t subject_len)
{
    char resolved[XENUS_PATH_MAX];
    app_slot_t *a;
    int created = 0;

    if (!resolve_app_path(path, resolved, sizeof(resolved)))
        return XENUS_ERR_NOT_FOUND;
    a = app_create_direct(resolved, label, &created);
    if (!a)
        return XENUS_ERR_FULL;
    if (subject_out && subject_len) {
        snprintf(subject_out, subject_len, "%s", a->subject);
    }
    if (created)
        (void)xenus__store_save();
    return XENUS_OK;
}

int xenus_security_app_count(void)
{
    int i;
    int n = 0;

    for (i = 0; i < XENUS_SECURITY_APPS; i++)
        if (apps[i].used)
            n++;
    return n;
}

int xenus_security_app_get(int index, xenus_security_app_t *out)
{
    int i;
    int seen = 0;

    if (!out || index < 0)
        return XENUS_ERR_ARG;
    for (i = 0; i < XENUS_SECURITY_APPS; i++) {
        if (!apps[i].used)
            continue;
        if (seen++ != index)
            continue;
        memset(out, 0, sizeof(*out));
        snprintf(out->path, sizeof(out->path), "%s", apps[i].path);
        snprintf(out->subject, sizeof(out->subject), "%s", apps[i].subject);
        snprintf(out->label, sizeof(out->label), "%s", apps[i].label);
        out->trust = apps[i].trust;
        out->caps = subject_find(apps[i].subject)
                        ? subject_find(apps[i].subject)->caps
                        : 0;
        return XENUS_OK;
    }
    return XENUS_ERR_NOT_FOUND;
}

int xenus_security_app_set_trust(const char *path, int trust)
{
    return xenus_trust_set(path, trust);
}

/* -------------------------------------------------------- policy access */

int xenus_policy_set(int key, int value)
{
    policy_ensure();
    if (key < 0 || key >= XENUS_POLICY_MAX)
        return XENUS_ERR_ARG;
    if (value != 0 && value != 1)
        return XENUS_ERR_ARG;
    if (policies[key] != value) {
        policies[key] = value;
        (void)xenus__store_save();
        xenus_audit_log(XENUS_AUDIT_POLICY_CHANGED, policy_names[key],
                        value ? 0 : 0, value ? "enabled" : "disabled");
    }
    return XENUS_OK;
}

int xenus_policy_get(int key)
{
    policy_ensure();
    if (key < 0 || key >= XENUS_POLICY_MAX)
        return -1;
    return policies[key];
}

int xenus_policy_default(int key)
{
    if (key < 0 || key >= XENUS_POLICY_MAX)
        return -1;
    return policy_defaults[key];
}

int xenus_policy_reset(void)
{
    int i;

    policy_ensure();
    for (i = 0; i < XENUS_POLICY_MAX; i++)
        policies[i] = policy_defaults[i];
    (void)xenus__store_save();
    xenus_audit_log(XENUS_AUDIT_POLICY_CHANGED, "all", 0, "reset defaults");
    return XENUS_OK;
}

const char *xenus_policy_name(int key)
{
    if (key < 0 || key >= XENUS_POLICY_MAX)
        return "unknown";
    return policy_names[key];
}

/* ------------------------------------------------------- cap table hook */

int xenus__subject_store_set(const char *subject, uint32_t caps)
{
    int rc = subject_assign(subject, caps);

    if (rc != XENUS_OK)
        return rc;
    (void)xenus__store_save();
    return XENUS_OK;
}

int xenus__subject_store_add(const char *subject, uint32_t add, int has_mode,
                             uint32_t mask)
{
    subject_slot_t *s;
    uint32_t before;

    if (!subject_valid_name(subject))
        return XENUS_ERR_ARG;
    s = subject_find(subject);
    if (!s) {
        if (has_mode)
            return XENUS_ERR_NOT_FOUND;
        s = subject_create(subject, NULL);
        if (!s)
            return XENUS_ERR_FULL;
    }
    before = s->caps;
    if (has_mode)
        s->caps &= ~mask;
    else
        s->caps |= add;
    if (s->caps != before)
        (void)xenus__store_save();
    return XENUS_OK;
}
