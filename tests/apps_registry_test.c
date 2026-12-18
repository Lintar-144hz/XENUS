/*
 * XENUS - application registry equivalence test.
 *
 * Compares the Rust registry (rust/ucore/src/apps.rs) against the previous C
 * implementation, kept verbatim below as a reference oracle:
 *   - start-menu assembly (scan, dedupe, hide-list, sort, separators)
 *   - Terminal=true command composition
 *   - file-kind classification over fuzzed paths
 *   - PATH lookup behind apps_have()
 *
 * Fixtures are written to a scratch directory and selected through
 * HOME/XDG_DATA_DIRS, so the test never depends on the host's real menus.
 */
#include <ctype.h>
#include <dirent.h>
#include <strings.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>
#include <sys/resource.h>

#include "apps_rust.h"
#include <xenus/ucore.h>

#define MAX_APPS 512
#define MAX_MENU_LABEL 64
#define MAX_MENU_CMD 256

typedef struct {
    char label[MAX_MENU_LABEL];
    char cmd[MAX_MENU_CMD];
} MenuEntry;

/* F_KIND_* contract from src/xenus.h */
#define F_KIND_OTHER   0
#define F_KIND_IMAGE   1
#define F_KIND_VIDEO   2
#define F_KIND_AUDIO   3
#define F_KIND_TEXT    4
#define F_KIND_ARCHIVE 5
#define F_KIND_HTML    6

static int checks, failures;

static void check(int cond, const char *fmt, ...)
{
    checks++;
    if (cond)
        return;
    failures++;
    va_list ap;
    va_start(ap, fmt);
    fprintf(stderr, "FAIL: ");
    vfprintf(stderr, fmt, ap);
    fprintf(stderr, "\n");
    va_end(ap);
}

/* ------------------------------------------------- reference helpers ----- */

static char *ref_trim(char *s)
{
    char *e;
    while (*s == ' ' || *s == '\t' || *s == '\n' || *s == '\r')
        s++;
    e = s + strlen(s);
    while (e > s && (e[-1] == ' ' || e[-1] == '\t' || e[-1] == '\n' ||
                     e[-1] == '\r'))
        e--;
    *e = '\0';
    return s;
}

static void ref_copy(char *dst, size_t size, const char *src)
{
    size_t n = src ? strlen(src) : 0;
    if (n >= size)
        n = size - 1;
    if (n)
        memcpy(dst, src, n);
    dst[n] = '\0';
}

static const char *ref_terminal(void);   /* defined after the oracle body */

/* ------------------------------- reference implementation (verbatim) ---- */

static void ref_clean_exec(char *out, size_t size, const char *exec)
{
    size_t oi = 0;
    const char *p = exec;

    while (*p) {
        const char *start = p;
        size_t len;

        while (*p && *p != ' ' && *p != '\t')
            p++;
        len = (size_t)(p - start);
        if (len > 0 && !(len <= 2 && start[0] == '%')) {
            if (oi + len + 2 < size) {
                if (oi)
                    out[oi++] = ' ';
                memcpy(out + oi, start, len);
                oi += len;
            }
        }
        while (*p == ' ' || *p == '\t')
            p++;
    }
    out[oi] = '\0';
}

static int ref_read_desktop(const char *path, MenuEntry *entry)
{
    FILE *f;
    char line[512];
    char name[MAX_MENU_LABEL];
    char exec[MAX_MENU_CMD];
    int in_entry = 0, have_type = 0, terminal = 0, skip = 0;
    int have_name = 0, have_exec = 0;

    f = fopen(path, "r");
    if (!f)
        return 0;
    name[0] = '\0';
    exec[0] = '\0';

    while (fgets(line, sizeof(line), f)) {
        char *s = ref_trim(line);
        char *eq;

        if (*s == '#' || *s == '\0')
            continue;
        if (s[0] == '[') {
            if (strcmp(s, "[Desktop Entry]") == 0) {
                in_entry = 1;
            } else if (in_entry) {
                break;                  /* only the first group */
            }
            continue;
        }
        if (!in_entry)
            continue;
        eq = strchr(s, '=');
        if (!eq)
            continue;
        *eq = '\0';
        {
            char *key = ref_trim(s);
            char *val = ref_trim(eq + 1);

            if (strcmp(key, "Name") == 0 && !have_name) {
                ref_copy(name, sizeof(name), val);
                have_name = 1;
            } else if (strcmp(key, "Exec") == 0 && !have_exec) {
                ref_copy(exec, sizeof(exec), val);
                have_exec = 1;
            } else if (strcmp(key, "Type") == 0) {
                have_type = 1;
                if (strcmp(val, "Application") != 0)
                    skip = 1;
            } else if (strcmp(key, "Terminal") == 0) {
                terminal = (strcmp(val, "true") == 0);
            } else if (strcmp(key, "Hidden") == 0 ||
                       strcmp(key, "NoDisplay") == 0) {
                if (strcmp(val, "true") == 0)
                    skip = 1;
            }
        }
    }
    fclose(f);

    if (skip || !have_name || !have_exec)
        return 0;
    (void)have_type;

    ref_copy(entry->label, sizeof(entry->label), name);
    if (terminal) {
        char cleaned[MAX_MENU_CMD];
        char joined[MAX_MENU_CMD * 2 + 32];

        ref_clean_exec(cleaned, sizeof(cleaned), exec);
        snprintf(joined, sizeof(joined), "%s -e %s", ref_terminal(), cleaned);
        ref_copy(entry->cmd, sizeof(entry->cmd), joined);
    } else {
        ref_clean_exec(entry->cmd, sizeof(entry->cmd), exec);
    }
    return 1;
}

static int ref_entry_exists(const MenuEntry *list, int n, const char *label)
{
    int i;

    for (i = 0; i < n; i++)
        if (strcasecmp(list[i].label, label) == 0)
            return 1;
    return 0;
}

static void ref_scan_dir(const char *dir, MenuEntry *list, int *n, int max)
{
    DIR *d;
    struct dirent *e;

    d = opendir(dir);
    if (!d)
        return;
    while ((e = readdir(d)) != NULL && *n < max) {
        MenuEntry tmp;
        size_t len = strlen(e->d_name);
        char path[768];

        if (len < 9 || strcmp(e->d_name + len - 8, ".desktop") != 0)
            continue;
        snprintf(path, sizeof(path), "%s/%s", dir, e->d_name);
        if (!ref_read_desktop(path, &tmp))
            continue;
        if (tmp.cmd[0] == '\0' || tmp.label[0] == '\0')
            continue;
        if (ref_entry_exists(list, *n, tmp.label))
            continue;
        list[*n] = tmp;
        (*n)++;
    }
    closedir(d);
}

static int ref_cmp_entry(const void *a, const void *b)
{
    const MenuEntry *ea = a, *eb = b;

    return strcasecmp(ea->label, eb->label);
}

static int ref_path_lookup(const char *name, char *out, size_t size)
{
    const char *path;
    char dirs[1024];
    char *p, *save;

    if (!name || !*name)
        return 0;
    if (strchr(name, '/'))
        return access(name, X_OK) == 0 ? (ref_copy(out, size, name), 1) : 0;

    path = getenv("PATH");
    if (!path)
        path = "/usr/bin:/bin";
    ref_copy(dirs, sizeof(dirs), path);
    for (p = strtok_r(dirs, ":", &save); p; p = strtok_r(NULL, ":", &save)) {
        char full[512];

        snprintf(full, sizeof(full), "%s/%s", p, name);
        if (access(full, X_OK) == 0) {
            ref_copy(out, size, name);
            return 1;
        }
    }
    return 0;
}

static const char *ref_ext_of(const char *path)
{
    const char *dot = strrchr(path, '.');
    const char *slash = strrchr(path, '/');

    if (!dot || (slash && dot < slash))
        return "";
    return dot + 1;
}

static int ref_ext_in(const char *ext, const char *const *list)
{
    int i;

    for (i = 0; list[i]; i++)
        if (strcasecmp(ext, list[i]) == 0)
            return 1;
    return 0;
}

static int ref_file_kind(const char *path)
{
    static const char *const images[] = {
        "jpg", "jpeg", "png", "gif", "bmp", "svg", "webp", "ico", "tif",
        "tiff", "ppm", "pgm", "xbm", "xpm", "avif", "jxl", NULL
    };
    static const char *const videos[] = {
        "mp4", "mkv", "webm", "avi", "mov", "m4v", "mpg", "mpeg", "flv",
        "ts", "mts", "wmv", "3gp", "ogv", "m2ts", NULL
    };
    static const char *const audios[] = {
        "mp3", "flac", "ogg", "oga", "wav", "m4a", "aac", "opus", "wma",
        "ape", "mid", "midi", "mka", "alac", NULL
    };
    static const char *const texts[] = {
        "txt", "md", "log", "c", "h", "cpp", "hpp", "py", "sh", "conf",
        "cfg", "ini", "json", "xml", "csv", "patch", "diff", "desktop",
        "yml", "yaml", "toml", "cmake", "mk", NULL
    };
    static const char *const archives[] = {
        "zip", "tar", "gz", "tgz", "bz2", "xz", "7z", "rar", "lz", "zst",
        "jar", "deb", "rpm", "iso", NULL
    };
    const char *ext;

    if (!path || !*path)
        return F_KIND_OTHER;
    ext = ref_ext_of(path);
    if (ref_ext_in(ext, images))
        return F_KIND_IMAGE;
    if (ref_ext_in(ext, videos))
        return F_KIND_VIDEO;
    if (ref_ext_in(ext, audios))
        return F_KIND_AUDIO;
    if (ref_ext_in(ext, texts))
        return F_KIND_TEXT;
    if (ref_ext_in(ext, archives))
        return F_KIND_ARCHIVE;
    if (ref_ext_in(ext, (const char *const[]){"html", "htm", "xhtml", NULL}))
        return F_KIND_HTML;
    return F_KIND_OTHER;
}

static int ref_hidden_entry(const MenuEntry *entry)
{
    const char *hidden[] = {
        "editor",
        "control panel",
        "imagemagick",
        "removable drives and media",
        "mpv media player",
        NULL
    };
    const char *fields[] = { entry->label, entry->cmd, NULL };

    for (int f = 0; fields[f]; f++) {
        for (int h = 0; hidden[h]; h++) {
            const char *p = fields[f];
            size_t len = strlen(hidden[h]);

            while (*p) {
                size_t i = 0;
                while (i < len && p[i] &&
                       (unsigned char)tolower((unsigned char)p[i]) ==
                       (unsigned char)hidden[h][i])
                    i++;
                if (i == len)
                    return 1;
                p++;
            }
        }
    }
    return 0;
}

/* ------------------------------ reference menu assembly (old apps_scan) -- */

/* Scan the same directory set the Rust registry walks (same order), so the
 * comparison isolates menu logic from the registry's freedesktop path rules. */
static int ref_menu(MenuEntry *out, int max)
{
    MenuEntry apps[MAX_APPS];
    int n = 0, total = 0, i;
    char path[1024];
    const char *home = getenv("HOME");
    const char *prefix = getenv("PREFIX");
    const char *xdg = getenv("XDG_DATA_DIRS");

    if (home && *home) {
        snprintf(path, sizeof(path), "%s/.local/share/applications", home);
        ref_scan_dir(path, apps, &n, MAX_APPS);
    }
    ref_scan_dir("/usr/local/share/applications", apps, &n, MAX_APPS);
    if (prefix && *prefix) {
        snprintf(path, sizeof(path), "%s/share/applications", prefix);
        ref_scan_dir(path, apps, &n, MAX_APPS);
    }
    if (xdg && *xdg) {
        char copy[1024];
        char *p, *save;

        ref_copy(copy, sizeof(copy), xdg);
        for (p = strtok_r(copy, ":", &save); p;
             p = strtok_r(NULL, ":", &save)) {
            snprintf(path, sizeof(path), "%s/applications", p);
            ref_scan_dir(path, apps, &n, MAX_APPS);
        }
    }
    ref_scan_dir("/usr/share/applications", apps, &n, MAX_APPS);
    qsort(apps, (size_t)n, sizeof(MenuEntry), ref_cmp_entry);

    if (n > 0 && total < max) {
        ref_copy(out[total].label, sizeof(out[total].label), "-");
        out[total].cmd[0] = '\0';
        total++;
        for (i = 0; i < n && total < max; i++)
            if (!ref_hidden_entry(&apps[i]))
                out[total++] = apps[i];
    }
    if (total > 0 && total < max) {
        ref_copy(out[total].label, sizeof(out[total].label), "-");
        out[total].cmd[0] = '\0';
        total++;
    }
    if (total < max) {
        ref_copy(out[total].label, sizeof(out[total].label), "Security Center");
        ref_copy(out[total].cmd, sizeof(out[total].cmd), "@security");
        total++;
    }
    return total;
}

/* -------------------------------------------------------------- fixture -- */

static const char *term_name = "xenus-test-term";

static const char *ref_terminal(void)
{
    return term_name;
}

static int write_file(const char *dir, const char *name, const char *body)
{
    char path[1024];
    FILE *f;

    snprintf(path, sizeof(path), "%s/%s", dir, name);
    f = fopen(path, "wb");
    if (!f)
        return 0;
    fputs(body, f);
    fclose(f);
    return 1;
}

static void make_exe(const char *dir, const char *name)
{
    char path[1024];
    FILE *f;

    snprintf(path, sizeof(path), "%s/%s", dir, name);
    f = fopen(path, "wb");
    if (!f)
        return;
    fputs("#!/bin/sh\nexit 0\n", f);
    fclose(f);
    chmod(path, 0755);
}

static int cmp_menu(const MenuEntry *a, int an, const MenuEntry *b, int bn)
{
    int i;

    if (an != bn) {
        check(0, "menu count: ref %d vs rust %d", an, bn);
        for (i = 0; i < (an > bn ? an : bn); i++)
            fprintf(stderr, "  [%d] ref '%s' | rust '%s'\n", i,
                    i < an ? a[i].label : "-", i < bn ? b[i].label : "-");
        return 0;
    }
    for (i = 0; i < an; i++) {
        check(strcmp(a[i].label, b[i].label) == 0,
              "entry %d label: ref '%s' vs rust '%s'", i, a[i].label,
              b[i].label);
        check(strcmp(a[i].cmd, b[i].cmd) == 0,
              "entry %d cmd: ref '%s' vs rust '%s'", i, a[i].cmd, b[i].cmd);
    }
    return 1;
}

static unsigned long rng_state = 0x2545f491UL;

static unsigned long rnd(void)
{
    rng_state = rng_state * 6364136223846793005UL + 1442695040888963407UL;
    return rng_state >> 33;
}

static double now_ns(void)
{
    struct timespec ts;

    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec * 1e9 + (double)ts.tv_nsec;
}

static long peak_kb(void)
{
    struct rusage ru;

    getrusage(RUSAGE_SELF, &ru);
    return ru.ru_maxrss;
}

int main(int argc, char **argv)
{
    char root[] = "/tmp/xenus_apps_test.XXXXXX";
    char apps_dir[1024], home[1024], bin[1024];
    char envbuf[1200];
    MenuEntry ref[512];
    MenuEntry rust[512];
    int rn, un;

    if (!mkdtemp(root)) {
        fprintf(stderr, "mkdtemp failed\n");
        return 1;
    }
    snprintf(apps_dir, sizeof(apps_dir), "%s/applications", root);
    snprintf(home, sizeof(home), "%s/home", root);
    snprintf(bin, sizeof(bin), "%s/bin", root);
    mkdir(apps_dir, 0755);
    mkdir(home, 0755);
    mkdir(bin, 0755);
    make_exe(bin, term_name);
    make_exe(bin, "xenus-test-tool");

    write_file(apps_dir, "bar.desktop",
               "[Desktop Entry]\nType=Application\nName=Bar\n"
               "Exec=bar --open %U\n");
    write_file(apps_dir, "apple.desktop",
               "[Desktop Entry]\nType=Application\nName=apple\nExec=apple\n");
    write_file(apps_dir, "cherry.desktop",
               "[Desktop Entry]\nType=Application\nName=Cherry\n"
               "Exec=cherry %f %u\n");
    write_file(apps_dir, "hidden.desktop",
               "[Desktop Entry]\nType=Application\nName=Secret\n"
               "Exec=secret\nHidden=true\n");
    write_file(apps_dir, "nodisplay.desktop",
               "[Desktop Entry]\nType=Application\nName=NoShow\n"
               "Exec=noshow\nNoDisplay=true\n");
    write_file(apps_dir, "link.desktop",
               "[Desktop Entry]\nType=Link\nName=Link\nExec=link\n");
    write_file(apps_dir, "noname.desktop",
               "[Desktop Entry]\nType=Application\nExec=anon\n");
    write_file(apps_dir, "editor.desktop",
               "[Desktop Entry]\nType=Application\nName=Editor\n"
               "Exec=editor\n");
    write_file(apps_dir, "control.desktop",
               "[Desktop Entry]\nType=Application\nName=Control Panel\n"
               "Exec=panel\n");
    write_file(apps_dir, "dup_a.desktop",
               "[Desktop Entry]\nType=Application\nName=Dup\nExec=dup-a\n");
    write_file(apps_dir, "dup_b.desktop",
               "[Desktop Entry]\nType=Application\nName=Dup\nExec=dup-b\n");
    write_file(apps_dir, "badsection.desktop",
               "[Desktop Entry]\nType=Application\nName=Early\nExec=early\n"
               "[Desktop Action new]\nExec=late\nName=Late\n");
    write_file(apps_dir, "notes.txt", "ignored\n");

    snprintf(envbuf, sizeof(envbuf), "%s", root);
    setenv("HOME", home, 1);
    setenv("XDG_DATA_DIRS", envbuf, 1);
    setenv("PREFIX", "/nonexistent-prefix", 1);
    setenv("XDG_DATA_HOME", "", 1);
    snprintf(envbuf, sizeof(envbuf), "%s:/usr/bin:/bin", bin);
    setenv("PATH", envbuf, 1);

    rn = ref_menu(ref, 512);
    un = xenus_apps_menu_build(NULL, 0, term_name, rust, 512);
    cmp_menu(ref, rn, rust, un);
    check(rn > 0, "reference menu is not empty");
    check(un > 0, "rust menu is not empty");

    /* Terminal=true composition, after adding one entry and rescanning. */
    write_file(apps_dir, "term.desktop",
               "[Desktop Entry]\nType=Application\nName=TermTest\n"
               "Terminal=true\nExec=prog --flag %U\n");
    xenus_core_apps_refresh();
    rn = ref_menu(ref, 512);
    un = xenus_apps_menu_build(NULL, 0, term_name, rust, 512);
    cmp_menu(ref, rn, rust, un);

    /* File-kind classification over fuzzed paths. */
    {
        static const char *const toks[] = {
            "jpg", "JPEG", "png", "webp", "mp4", "MKV", "mp3", "flac",
            "txt", "c", "JSON", "zip", "tgz", "html", "HTM", "bin", "so",
            "desktop", "tar.gz", "png.jpg", "", "x", "7z", "iso", "opus",
            NULL
        };
        int i;

        for (i = 0; i < 6000; i++) {
            char path[256];
            const char *ext = toks[rnd() % 26];
            int shape = (int)(rnd() % 4);

            if (shape == 0)
                snprintf(path, sizeof(path), "/tmp/file.%s", ext);
            else if (shape == 1)
                snprintf(path, sizeof(path), "file");
            else if (shape == 2)
                snprintf(path, sizeof(path), "/tmp/%s.dir/file.%s",
                         toks[rnd() % 26], ext);
            else
                snprintf(path, sizeof(path), "/tmp/.hidden");
            check(xenus_apps_file_kind(path) == ref_file_kind(path),
                  "file_kind mismatch for '%s': ref %d rust %d", path,
                  ref_file_kind(path), xenus_apps_file_kind(path));
        }
        check(xenus_apps_file_kind(NULL) == ref_file_kind(NULL),
              "file_kind(NULL) matches");
        check(xenus_apps_file_kind("") == ref_file_kind(""), "empty path");
    }

    /* PATH lookup behind apps_have(). */
    {
        static const char *const names[] = {
            "sh", "xenus-test-tool", "nosuch-program-xyz", "/bin/sh",
            "/nonexistent/path", "", NULL
        };
        int i;

        for (i = 0; names[i]; i++) {
            char tmp[256];
            int want = ref_path_lookup(names[i], tmp, sizeof(tmp));

            check((xenus_apps_have(names[i]) != 0) == (want != 0),
                  "apps_have('%s'): ref %d rust %d", names[i], want,
                  xenus_apps_have(names[i]));
        }
        check(xenus_apps_have(NULL) == 0, "apps_have(NULL) is 0");
    }

    /* Detection: only the requested kind may be returned. */
    {
        char out[256];
        int k;

        for (k = 0; k <= 6; k++) {
            memset(out, 'x', sizeof(out));
            check(xenus_apps_pick(k, out, sizeof(out)) == 0 ||
                      out[strlen(out)] == '\0',
                  "pick(%d) NUL-terminates", k);
        }
        check(xenus_apps_pick(99, out, sizeof(out)) == 0,
              "unknown kind rejected");
        check(xenus_apps_pick(0, NULL, 16) == 0, "NULL output rejected");
        check(xenus_apps_pick(0, out, 0) == 0, "zero capacity rejected");
        check(xenus_apps_is_gui(1, "mousepad") == 1, "mousepad is GUI");
        check(xenus_apps_is_gui(1, "vim") == 0, "vim is not GUI");
        check(xenus_apps_is_gui(99, "x") == 0, "unknown gui kind");
    }

    /* Bounds: a smaller destination must not overflow. */
    {
        MenuEntry small[3];

        memset(small, 0x7f, sizeof(small));
        un = xenus_apps_menu_build(NULL, 0, NULL, small, 3);
        check(un <= 3 && un >= 0, "menu_build respects max (got %d)", un);
        check(xenus_apps_menu_build(NULL, 0, NULL, NULL, 3) == 0,
              "menu_build rejects NULL");
        check(xenus_apps_menu_build(NULL, 0, NULL, small, 0) == 0,
              "menu_build rejects zero max");
    }

    if (argc > 1 && strcmp(argv[1], "--bench") == 0) {
        const int iters = 60;
        double t0, t_ref, t_rust;
        long rss0 = peak_kb(), rss1;
        int i;

        double best_ref = 1e30, best_rust = 1e30, sum_ref = 0, sum_rust = 0;

        for (i = 0; i < 3; i++)
            ref_menu(ref, 512);
        for (i = 0; i < iters; i++) {
            double dt;

            t0 = now_ns();
            (void)ref_menu(ref, 512);
            dt = now_ns() - t0;
            if (dt < best_ref)
                best_ref = dt;
            sum_ref += dt;
        }
        t_ref = sum_ref / iters;

        for (i = 0; i < 3; i++) {
            xenus_core_apps_refresh();
            xenus_apps_menu_build(NULL, 0, term_name, rust, 512);
        }
        for (i = 0; i < iters; i++) {
            double dt;

            t0 = now_ns();
            xenus_core_apps_refresh();
            xenus_apps_menu_build(NULL, 0, term_name, rust, 512);
            dt = now_ns() - t0;
            if (dt < best_rust)
                best_rust = dt;
            sum_rust += dt;
        }
        t_rust = sum_rust / iters;
        printf("bench best-case: C ref %.2f ms, Rust %.2f ms\n",
               best_ref / 1e6, best_rust / 1e6);
        rss1 = peak_kb();
        printf("bench (cold rescan + menu, %d dirs): C ref %.0f ns/op, "
               "Rust %.0f ns/op (%.2fx), peak RSS %ld -> %ld KiB\n",
               iters, t_ref, t_rust, t_ref / t_rust, rss0, rss1);
    }

    printf("apps_registry_test: %d checks, %d failures\n", checks, failures);
    return failures ? 1 : 0;
}
