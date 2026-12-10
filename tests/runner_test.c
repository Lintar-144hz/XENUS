/*
 * XENUS Universal Application Runner tests - no X server required.
 *
 * These exercise the stable C ABI: resolution, direct exec (with a real
 * argv vector), explicit-only shell mode, exit status propagation, detached
 * launches, and the process-manager / UCore launch registry.
 */
#include <xenus/runner.h>
#include <xenus/ucore.h>

#include <stdio.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

static int checks;
static int failures;

#define CHECK(cond, what) do { \
        checks++; \
        if (cond) { \
            printf("  PASS: %s\n", (what)); \
        } else { \
            failures++; \
            printf("  FAIL: %s\n", (what)); \
        } \
    } while (0)

int main(void)
{
    char out[512];
    const char *argv[] = { "sh", "-c", "exit 4", NULL };
    const char *absolute[] = { "/bin/sh", "-c", "exit 3", NULL };
    xenus_core_launch_t launches[4];
    int n;
    int rc;

    printf("== XENUS runner tests ==\n");

    rc = xenus_runner_resolve("sh", out, sizeof(out));
    CHECK(rc > 0, "PATH executable resolves");
    CHECK(out[0] == '/', "resolved executable is an absolute path");

    rc = xenus_runner_resolve("/bin/sh", out, sizeof(out));
    CHECK(rc > 0 && strcmp(out, "/bin/sh") == 0,
          "absolute executable resolves unchanged");

    rc = xenus_runner_resolve("xenus-no-such-program-42", out, sizeof(out));
    CHECK(rc == XENUS_RUN_ERR_NOT_FOUND, "missing executable is rejected");
    CHECK(xenus_runner_last_error()[0] != '\0',
          "missing executable sets an error message");

    rc = xenus_runner_run_line("", 0);
    CHECK(rc == XENUS_RUN_ERR_EMPTY, "empty command rejected");

    rc = xenus_runner_run(3, argv, 0);
    CHECK(rc == 4, "argv launch propagates exit status");

    rc = xenus_runner_run(3, absolute, 0);
    CHECK(rc == 3, "absolute path launch propagates exit status");

    rc = xenus_runner_run_line("sh -c 'exit 7'", 0);
    CHECK(rc == 7, "quoted arguments survive direct tokenization");

    rc = xenus_runner_run_line("/bin/false", 0);
    CHECK(rc == 1, "failed program status is returned");

    rc = xenus_runner_run_line("true && false", 0);
    CHECK(rc == 0, "shell operators are not interpreted without --shell");

    rc = xenus_runner_run_line("exit 9", XENUS_RUN_SHELL);
    CHECK(rc == 9, "explicit shell mode runs the command line");

    rc = xenus_runner_run_line("xenus-no-such-program-42", 0);
    CHECK(rc == XENUS_RUN_ERR_NOT_FOUND, "run_line reports missing program");

    CHECK(xenus_core_init(NULL) == XENUS_CORE_OK, "UCore initializes");
    rc = xenus_runner_run_line("sh -c 'exit 0'", 0);
    CHECK(rc == 0, "launch while UCore is running");
    n = xenus_core_process_launched(launches, 4);
    CHECK(n >= 1, "process manager records the launched child");
    if (n >= 1) {
        CHECK(launches[n - 1].pid > 0, "launch registry has a real PID");
        CHECK(strcmp(launches[n - 1].program, "sh") == 0,
              "launch registry stores the program name");
    }

    rc = xenus_runner_spawn_line("/bin/sh -c 'exit 0'", XENUS_RUN_DETACH);
    CHECK(rc > 0, "detached launch returns a child PID");
    if (rc > 0) {
        int status = 0;
        CHECK(waitpid(rc, &status, 0) == rc, "detached child is waitable");
        CHECK(WIFEXITED(status) && WEXITSTATUS(status) == 0,
              "detached child exits cleanly");
    }

    xenus_core_shutdown();

    printf("== runner: %d checks, %d failure(s) ==\n", checks, failures);
    return failures == 0 ? 0 : 1;
}
