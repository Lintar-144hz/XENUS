/*
 * Safe filesystem operations for the XENUS file manager.
 */
#include <xenus/fm_ops.h>

#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

#define OPS_PATH_MAX 1024

static void join_path(char *out, size_t size, const char *dir,
                      const char *name)
{
    size_t len = strlen(dir);

    if (len > 0 && dir[len - 1] == '/')
        snprintf(out, size, "%s%s", dir, name);
    else
        snprintf(out, size, "%s/%s", dir, name);
}

int xenus_fm_copy(const char *src, const char *dst, char *err,
                  size_t err_size)
{
    struct stat st;
    char buf[65536];
    ssize_t n;
    int in, out;

    if (!src || !dst || !*src || !*dst) {
        if (err && err_size)
            snprintf(err, err_size, "invalid source or destination");
        return -1;
    }
    if (lstat(src, &st) != 0) {
        if (err && err_size)
            snprintf(err, err_size, "%s: %s", src, strerror(errno));
        return -1;
    }
    if (S_ISLNK(st.st_mode)) {
        char target[OPS_PATH_MAX];
        ssize_t len = readlink(src, target, sizeof(target) - 1);

        if (len < 0) {
            if (err && err_size)
                snprintf(err, err_size, "%s: %s", src, strerror(errno));
            return -1;
        }
        target[len] = '\0';
        if (symlink(target, dst) != 0) {
            if (err && err_size)
                snprintf(err, err_size, "%s: %s", dst, strerror(errno));
            return -1;
        }
        return 0;
    }
    if (S_ISDIR(st.st_mode)) {
        DIR *d;
        struct dirent *de;
        int failed = 0;

        if (mkdir(dst, st.st_mode & 07777) != 0) {
            if (err && err_size)
                snprintf(err, err_size, "%s: %s", dst, strerror(errno));
            return -1;
        }
        d = opendir(src);
        if (!d) {
            if (err && err_size)
                snprintf(err, err_size, "%s: %s", src, strerror(errno));
            return -1;
        }
        while ((de = readdir(d)) != NULL) {
            char s2[OPS_PATH_MAX], d2[OPS_PATH_MAX];

            if (strcmp(de->d_name, ".") == 0 ||
                strcmp(de->d_name, "..") == 0)
                continue;
            if (failed)
                continue;
            join_path(s2, sizeof(s2), src, de->d_name);
            join_path(d2, sizeof(d2), dst, de->d_name);
            if (xenus_fm_copy(s2, d2, err, err_size) != 0)
                failed = 1;
        }
        closedir(d);
        if (failed)
            return -1;
        (void)chmod(dst, st.st_mode & 07777);
        return 0;
    }
    if (!S_ISREG(st.st_mode)) {
        if (err && err_size)
            snprintf(err, err_size, "%s: unsupported file type", src);
        return -1;
    }
    in = open(src, O_RDONLY);
    if (in < 0) {
        if (err && err_size)
            snprintf(err, err_size, "%s: %s", src, strerror(errno));
        return -1;
    }
    out = open(dst, O_WRONLY | O_CREAT | O_EXCL, st.st_mode & 07777);
    if (out < 0) {
        if (err && err_size)
            snprintf(err, err_size, "%s: %s", dst, strerror(errno));
        close(in);
        return -1;
    }
    while ((n = read(in, buf, sizeof(buf))) > 0) {
        ssize_t off = 0;

        while (off < n) {
            ssize_t w = write(out, buf + off, (size_t)(n - off));

            if (w < 0) {
                if (err && err_size)
                    snprintf(err, err_size, "%s: %s", dst, strerror(errno));
                close(in);
                close(out);
                unlink(dst);
                return -1;
            }
            off += w;
        }
    }
    if (n < 0) {
        if (err && err_size)
            snprintf(err, err_size, "%s: %s", src, strerror(errno));
        close(in);
        close(out);
        unlink(dst);
        return -1;
    }
    close(in);
    if (close(out) != 0) {
        if (err && err_size)
            snprintf(err, err_size, "%s: %s", dst, strerror(errno));
        unlink(dst);
        return -1;
    }
    (void)chmod(dst, st.st_mode & 07777);
    return 0;
}

int xenus_fm_move(const char *src, const char *dst, char *err,
                  size_t err_size)
{
    if (!src || !dst || !*src || !*dst) {
        if (err && err_size)
            snprintf(err, err_size, "invalid source or destination");
        return -1;
    }
    /* rename(2) silently replaces an existing destination; refuse instead. */
    if (access(dst, F_OK) == 0) {
        if (err && err_size)
            snprintf(err, err_size, "%s: destination already exists", dst);
        return -1;
    }
    if (rename(src, dst) == 0)
        return 0;
    if (errno != EXDEV) {
        if (err && err_size)
            snprintf(err, err_size, "%s: %s", dst, strerror(errno));
        return -1;
    }
    if (xenus_fm_copy(src, dst, err, err_size) != 0)
        return -1;
    if (xenus_fm_delete(src) != 0) {
        if (err && err_size)
            snprintf(err, err_size,
                     "%.900s: copied but source could not be removed", src);
        return -1;
    }
    return 0;
}

int xenus_fm_delete(const char *path)
{
    struct stat st;
    DIR *d;

    if (!path || !*path)
        return -1;
    if (lstat(path, &st) != 0)
        return -1;
    if (!S_ISDIR(st.st_mode))
        return unlink(path);
    d = opendir(path);
    if (!d)
        return -1;
    for (;;) {
        struct dirent *de = readdir(d);
        char full[OPS_PATH_MAX];

        if (!de)
            break;
        if (strcmp(de->d_name, ".") == 0 || strcmp(de->d_name, "..") == 0)
            continue;
        join_path(full, sizeof(full), path, de->d_name);
        if (xenus_fm_delete(full) != 0) {
            closedir(d);
            return -1;
        }
    }
    closedir(d);
    return rmdir(path);
}
