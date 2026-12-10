/*
 * XENUS Universal Application Runner
 *
 * Direct process execution for GUI and CLI applications.  The runner is
 * implemented in Rust (rust/ucore/src/runner.rs) and exported over this C ABI.
 *
 * Design rules:
 *   - no system(), no implicit /bin/sh -c;
 *   - PATH, absolute and relative executables are resolved explicitly;
 *   - arguments are passed as an argv vector, never re-split by a shell;
 *   - a shell is used only when XENUS_RUN_SHELL is requested;
 *   - detached launches are session leaders with stdio on /dev/null;
 *   - foreground launches wait and propagate the child exit status.
 */
#ifndef XENUS_RUNNER_H
#define XENUS_RUNNER_H

#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

enum {
    XENUS_RUN_DETACH    = 1 << 0,  /* setsid + stdio -> /dev/null          */
    XENUS_RUN_SHELL     = 1 << 1   /* explicit /bin/sh -c (never implicit) */
};

/*
 * Launch an argv vector.
 *   `spawn` returns the child PID (> 0) or a negative error code.
 *   `run` waits for completion and returns the exit status (0..255) or a
 *   negative error code.  A signal death is reported as 128 + signal.
 */
int xenus_runner_spawn(int argc, const char *const argv[], int flags);
int xenus_runner_run(int argc, const char *const argv[], int flags);

/*
 * Same as above for a single command line.  The line is tokenized with
 * POSIX-like quoting and backslash escaping; variable expansion, globbing,
 * pipes and redirection are NOT interpreted unless XENUS_RUN_SHELL is set.
 */
int xenus_runner_spawn_line(const char *line, int flags);
int xenus_runner_run_line(const char *line, int flags);

/*
 * Resolve the executable the same way the runner does.  Writes the resolved
 * path to `out` and returns its length, or a negative error code.
 */
int xenus_runner_resolve(const char *program, char *out, size_t out_size);

/* Human-readable reason for the most recent negative return value. */
const char *xenus_runner_last_error(void);

/* Error codes (all negative) shared with the Rust implementation. */
#define XENUS_RUN_ERR_ARG        (-1)
#define XENUS_RUN_ERR_EMPTY      (-2)
#define XENUS_RUN_ERR_NOT_FOUND  (-3)
#define XENUS_RUN_ERR_EXEC       (-4)
#define XENUS_RUN_ERR_FORK       (-5)
#define XENUS_RUN_ERR_WAIT       (-6)
#define XENUS_RUN_ERR_INTERNAL   (-7)

#ifdef __cplusplus
}
#endif

#endif /* XENUS_RUNNER_H */
