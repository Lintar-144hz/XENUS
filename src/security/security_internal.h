/*
 * XENUS Security Center - internal helpers (not installed).
 */
#ifndef XENUS_SECURITY_INTERNAL_H
#define XENUS_SECURITY_INTERNAL_H

#include <xenus/security.h>

/* provided by src/api/event.c (monotonic ms) */
uint32_t xenus_event_now_ms(void);

/* store.c */
int xenus__store_start(const char *dir, int persist);
void xenus__store_stop(void);
int xenus__store_save(void);
const char *xenus__store_dir(void);
int xenus__app_by_path(const char *path, xenus_security_app_t *out);
int xenus__subject_caps(const char *subject, uint32_t *out);
int xenus__subject_store_set(const char *subject, uint32_t caps);
int xenus__subject_store_add(const char *subject, uint32_t add, int has_mode,
                             uint32_t mask);

/* core.c */
void xenus__ensure(void);

#endif /* XENUS_SECURITY_INTERNAL_H */
