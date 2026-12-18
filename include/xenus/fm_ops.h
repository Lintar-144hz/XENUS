/*
 * Safe file operations shared by the file manager and tests.
 *
 * Rules:
 *   - destinations are never overwritten;
 *   - symlinks are copied as links and never followed;
 *   - cross-device moves copy first, then remove the source;
 *   - partial destinations are removed on copy failure;
 *   - errors are reported, never swallowed.
 */
#ifndef XENUS_FM_OPS_H
#define XENUS_FM_OPS_H

#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

int xenus_fm_copy(const char *src, const char *dst, char *err,
                  size_t err_size);
int xenus_fm_move(const char *src, const char *dst, char *err,
                  size_t err_size);
int xenus_fm_delete(const char *path);

#ifdef __cplusplus
}
#endif

#endif /* XENUS_FM_OPS_H */
