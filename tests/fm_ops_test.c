/*
 * File operation safety tests: no overwrite, symlink handling, recursive
 * copy, move and delete.
 */
#include <xenus/fm_ops.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

static int fails;

#define CHECK(cond, msg) do { \
    if (!(cond)) { printf("FAIL: %s\n", msg); fails++; } \
    else printf("ok: %s\n", msg); \
} while (0)

static int write_file(const char *path, const char *text)
{
    FILE *f = fopen(path, "w");

    if (!f)
        return -1;
    fputs(text, f);
    fclose(f);
    return 0;
}

static int read_is(const char *path, const char *text)
{
    char buf[128] = "";
    FILE *f = fopen(path, "r");

    if (!f)
        return 0;
    if (!fgets(buf, sizeof(buf), f)) {
        fclose(f);
        return 0;
    }
    fclose(f);
    return strcmp(buf, text) == 0;
}

int main(void)
{
    char dir[] = "/tmp/xenus-fmops-XXXXXX";
    char a[300], b[300], c[300], d1[300], d2[300], nested[400];
    char l1[300], l2[300], moved[300], target[512];
    char err[512];
    ssize_t ln;

    if (!mkdtemp(dir))
        return 1;
#define P(x, n) snprintf((x), sizeof(x), "%s/%s", dir, (n))
    P(a, "a.txt");
    P(b, "b.txt");
    P(c, "c.txt");
    P(d1, "dir1");
    P(d2, "dir2");
    P(l1, "link1");
    P(l2, "link2");
    P(moved, "moved.txt");
    write_file(a, "hello\n");
    mkdir(d1, 0755);
    snprintf(nested, sizeof(nested), "%s/inner.txt", d1);
    write_file(nested, "inner\n");
    if (symlink("a.txt", l1) != 0)
        return 1;

    CHECK(xenus_fm_copy(a, b, err, sizeof(err)) == 0 &&
              read_is(b, "hello\n"), "copy regular file");
    CHECK(xenus_fm_copy(a, b, err, sizeof(err)) != 0 &&
              read_is(b, "hello\n"),
          "second copy refuses to overwrite and leaves data intact");
    CHECK(xenus_fm_copy(d1, d2, err, sizeof(err)) == 0, "recursive copy");
    snprintf(nested, sizeof(nested), "%s/inner.txt", d2);
    CHECK(read_is(nested, "inner\n"), "recursive copy kept contents");

    CHECK(xenus_fm_copy(l1, l2, err, sizeof(err)) == 0, "copy symlink");
    ln = readlink(l2, target, sizeof(target) - 1);
    if (ln >= 0)
        target[ln] = '\0';
    CHECK(ln >= 0 && strcmp(target, "a.txt") == 0,
          "symlink copied as a link, not followed");

    CHECK(xenus_fm_move(a, moved, err, sizeof(err)) == 0 &&
              access(a, F_OK) != 0 && read_is(moved, "hello\n"),
          "move removes the source");
    write_file(a, "new\n");
    CHECK(xenus_fm_move(a, moved, err, sizeof(err)) != 0 &&
              access(a, F_OK) == 0 && read_is(moved, "hello\n"),
          "move never overwrites an existing destination");

    CHECK(xenus_fm_delete(d2) == 0 && access(d2, F_OK) != 0,
          "delete directory tree");
    CHECK(xenus_fm_copy(a, c, err, sizeof(err)) == 0 &&
              xenus_fm_delete(c) == 0, "delete file");

    /* cleanup */
    unlink(moved);
    unlink(b);
    unlink(l1);
    unlink(l2);
    unlink(a);
    snprintf(nested, sizeof(nested), "%s/inner.txt", d1);
    unlink(nested);
    rmdir(d1);
    rmdir(dir);

    printf("%s: %d failure(s)\n", fails ? "FAILED" : "PASSED", fails);
    return fails ? 1 : 0;
}
