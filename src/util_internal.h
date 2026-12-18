/*
 * XENUS - internal helpers shared with unit tests.
 * Not part of the public API (include/xenus/).
 */
#ifndef XENUS_UTIL_INTERNAL_H
#define XENUS_UTIL_INTERNAL_H

/*
 * Split a plain command line into argv.  Returns 0 when the line needs a
 * shell (quoting, redirects, globbing, expansion, assignment), so spawn()
 * can fall back to /bin/sh -c.  On success argv is NULL terminated and the
 * tokens point into buf, which must stay alive until exec.
 */
int xenus__spawn_split_simple(char *buf, char **argv, int max);

#endif /* XENUS_UTIL_INTERNAL_H */
