/*
 * XENUS - spawn argv splitter tests.
 *
 * src/util.c decides per command line whether spawn() can exec directly or
 * must fall back to /bin/sh -c.  A wrong decision is user-visible: the xterm
 * theme line "xterm -bg #101010 ..." used to be routed to the shell, where
 * '#101010' started a comment and xterm got only "-bg".
 */
#include <stdio.h>
#include <string.h>

#include "../src/xenus.h"

/* util.c references this global; tests provide it (see security_test). */
Xenus sc;

int xenus__spawn_split_simple(char *buf, char **argv, int max);

static int failures;
static int checks;

static void check(int cond, const char *what)
{
    checks++;
    if (!cond) {
        failures++;
        printf("FAIL %s\n", what);
    }
}

static int split(const char *cmd, char *argv_out[], int max, char *scratch,
                 size_t scratch_size)
{
    snprintf(scratch, scratch_size, "%s", cmd);
    return xenus__spawn_split_simple(scratch, argv_out, max);
}

int main(void)
{
    char scratch[512];
    char *argv[64];
    int n;
    int i;

    /* theme line: '#' must stay a literal argv character */
    n = split("xterm -bg #101010 -fg #f2f2f2 -cr #30d158", argv, 64,
              scratch, sizeof(scratch));
    check(n == 7, "theme line splits into 7 words");
    if (n == 7) {
        check(strcmp(argv[0], "xterm") == 0, "theme argv[0]");
        check(strcmp(argv[1], "-bg") == 0, "theme argv[1]");
        check(strcmp(argv[2], "#101010") == 0, "theme colour survives");
        check(strcmp(argv[6], "#30d158") == 0, "theme cursor colour");
        check(argv[7] == NULL, "argv is NULL terminated");
    }

    n = split("/usr/bin/xterm", argv, 64, scratch, sizeof(scratch));
    check(n == 1 && strcmp(argv[0], "/usr/bin/xterm") == 0, "absolute path");

    n = split("  cmd   arg\targ2  ", argv, 64, scratch, sizeof(scratch));
    check(n == 3, "repeated and trailing spaces collapse");
    check(n == 3 && strcmp(argv[1], "arg") == 0 &&
          strcmp(argv[2], "arg2") == 0, "whitespace separated words");

    /* anything shell-specific must fall back to sh -c */
    check(split("a | b", argv, 64, scratch, sizeof(scratch)) == 0, "pipe");
    check(split("a ; b", argv, 64, scratch, sizeof(scratch)) == 0, "semicolon");
    check(split("a && b", argv, 64, scratch, sizeof(scratch)) == 0, "and");
    check(split("echo $(id)", argv, 64, scratch, sizeof(scratch)) == 0, "subst");
    check(split("x >/tmp/f", argv, 64, scratch, sizeof(scratch)) == 0, "redirect");
    check(split("sh -c 'a b'", argv, 64, scratch, sizeof(scratch)) == 0, "quotes");
    check(split("a=b cmd", argv, 64, scratch, sizeof(scratch)) == 0, "assignment");
    check(split("run *.txt", argv, 64, scratch, sizeof(scratch)) == 0, "glob");
    check(split("run ~/x", argv, 64, scratch, sizeof(scratch)) == 0, "tilde");
    check(split("line\\ break", argv, 64, scratch, sizeof(scratch)) == 0, "escape");

    check(split("", argv, 64, scratch, sizeof(scratch)) == 0, "empty command");
    check(split("   ", argv, 64, scratch, sizeof(scratch)) == 0, "blank command");

    /* too many words -> refuse, caller falls back to the shell */
    {
        char many[256];
        size_t o = 0;

        for (i = 0; i < 70 && o + 2 < sizeof(many); i++) {
            many[o++] = 'a';
            many[o++] = ' ';
        }
        many[o] = '\0';
        check(split(many, argv, 8, scratch, sizeof(scratch)) == 0,
              "word overflow falls back");
    }

    printf("spawn argv tests: %d checks, %d failures\n", checks, failures);
    return failures == 0 ? 0 : 1;
}
