/*
 * XENUS internal safety helpers (Rust implementation, C ABI).
 *
 * These functions are used by the remaining C modules for the parsing and
 * string operations that are easiest to get wrong in C.  They are deliberately
 * small, dependency-free and allocation-free.  The implementation lives in
 * `rust/ucore/src/safe.rs`; the declarations are kept in a header so the C
 * compiler can check every call.
 *
 * This is an internal ABI, not part of the published App API.  Applications
 * should continue to use <xenus/common.h>, <xenus/event.h>, etc.
 */
#ifndef XENUS_SAFE_H
#define XENUS_SAFE_H

#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

/*
 * Copy at most dst_len-1 bytes from src and always NUL-terminate.  NULL src
 * yields an empty string; NULL/zero-sized dst is left untouched.  Returns the
 * number of bytes copied (excluding the terminator).
 */
size_t xenus_safe_copy(char *dst, size_t dst_len, const char *src);

/*
 * Strict base-10 int parser (optional sign, leading/trailing spaces allowed).
 * Returns 1 and writes *out on success, 0 otherwise.
 */
int xenus_safe_parse_int(const char *src, int *out);

/*
 * Bounded comparison and format checks.  `max` bounds how many bytes may be
 * inspected, so a missing NUL terminator cannot read past the caller buffer.
 */
int xenus_safe_ct_equal(const char *a, const char *b, size_t max);
int xenus_safe_hash_valid(const char *hash, size_t max);
int xenus_safe_recovery_key_valid(const char *key, size_t max);

#ifdef __cplusplus
}
#endif

#endif /* XENUS_SAFE_H */
