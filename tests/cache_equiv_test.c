/*
 * Cache engine equivalence test: Rust engine (rust/ucore/src/cache.rs) versus
 * the unmodified C reference (src/cache.c, symbols renamed at compile time).
 *
 * Both implementations run the same call sequence.  Every observable value
 * (return codes, byte accounting, release-callback count) is recorded per
 * implementation and the two traces must match exactly.  Once this test and
 * tests/cache_test pass, the Rust engine is the shipped one and the C module
 * is reference-only.
 */

#include "../src/cache.h"

#include <stdio.h>
#include <string.h>

/* ---- renamed C reference exports ---------------------------------------- */

int xenus_cache_ref_register(const char *name, void (*release)(void));
void xenus_cache_ref_set(const char *name, size_t bytes, int releasable);
void xenus_cache_ref_unregister(const char *name);
void xenus_cache_ref_tick(void);
int xenus_cache_ref_enforce(void);
int xenus_cache_ref_trim(void);
size_t xenus_cache_ref_bytes(void);

/* ---- implementation table ----------------------------------------------- */

typedef struct {
    const char *label;
    int (*reg)(const char *name, void (*release)(void));
    void (*set)(const char *name, size_t bytes, int releasable);
    void (*unreg)(const char *name);
    void (*tick)(void);
    int (*enforce)(void);
    int (*trim)(void);
    size_t (*bytes)(void);
} Impl;

static const Impl IMPLS[2] = {
    { "c", xenus_cache_ref_register, xenus_cache_ref_set,
      xenus_cache_ref_unregister, xenus_cache_ref_tick,
      xenus_cache_ref_enforce, xenus_cache_ref_trim,
      xenus_cache_ref_bytes },
    { "rust", xenus_cache_register, xenus_cache_set,
      xenus_cache_unregister, xenus_cache_tick, xenus_cache_enforce,
      xenus_cache_trim, xenus_cache_bytes },
};

static const Impl *g_cur;

/* ---- trace -------------------------------------------------------------- */

#define TRACE_MAX 512

static long long trace[2][TRACE_MAX];
static int trace_len[2];
static int releases[2];
static int g_idx;

static void rec(long long value)
{
    if (trace_len[g_idx] < TRACE_MAX)
        trace[g_idx][trace_len[g_idx]++] = value;
}

/* ---- callbacks (context routed through g_cur) --------------------------- */

static void cb_unit(void)
{
    releases[g_idx]++;
    g_cur->set("unit", 0u, 1);
}

static void cb_new(void)
{
    releases[g_idx]++;
}

static void cb_replace(void)
{
    releases[g_idx]++;
    g_cur->unreg("victim");
    g_cur->reg("replacement", cb_replace);
    g_cur->set("replacement", 512u, 1);
}

static void cb_self(void)
{
    releases[g_idx]++;
    g_cur->unreg("self");
}

/* ---- scenarios ---------------------------------------------------------- */

static void scenario_contract(void)
{
    const size_t over_budget = 3u * 1024u * 1024u;
    size_t i;
    char names[9][16];

    rec(g_cur->reg(NULL, cb_unit));
    rec(g_cur->reg("", cb_unit));
    rec(g_cur->reg("unit", cb_unit));
    rec(g_cur->reg("unit", cb_unit));

    g_cur->set("unit", 4096u, 1);
    rec((long long)g_cur->bytes());
    rec(g_cur->trim());
    rec(releases[g_idx]);
    rec((long long)g_cur->bytes());
    rec(g_cur->trim());

    releases[g_idx] = 0;
    g_cur->set("unit", over_budget, 0);
    rec(g_cur->enforce());
    rec((long long)g_cur->bytes());

    g_cur->set("unit", over_budget, 1);
    rec(g_cur->enforce());
    rec(releases[g_idx]);
    rec((long long)g_cur->bytes());

    g_cur->set("unit", 1024u, 1);
    g_cur->unreg("unit");
    rec((long long)g_cur->bytes());
    g_cur->set("unit", 2048u, 1);
    rec((long long)g_cur->bytes());

    /* Callback mutation: a cache registered during a trim pass waits. */
    g_cur->unreg("unit");
    g_cur->reg("trigger", cb_replace);
    g_cur->reg("victim", cb_new);
    g_cur->set("trigger", 1024u, 1);
    g_cur->set("victim", 1024u, 1);
    releases[g_idx] = 0;
    rec(g_cur->trim());
    rec(releases[g_idx]);
    rec((long long)g_cur->bytes());

    g_cur->unreg("trigger");
    g_cur->unreg("replacement");
    g_cur->unreg("victim");

    /* Saturation instead of wrap-around. */
    g_cur->reg("overflow-a", NULL);
    g_cur->reg("overflow-b", NULL);
    g_cur->set("overflow-a", (size_t)-1, 0);
    g_cur->set("overflow-b", 1u, 0);
    rec((long long)g_cur->bytes());
    g_cur->unreg("overflow-a");
    g_cur->unreg("overflow-b");

    /* Bounded slot table: 8 live entries, the 9th register fails. */
    for (i = 0; i < 9; i++) {
        snprintf(names[i], sizeof(names[i]), "slot-%u", (unsigned)i);
        rec(g_cur->reg(names[i], NULL));
    }
    g_cur->unreg("slot-0");
    rec(g_cur->reg("slot-0", NULL));
    for (i = 0; i < 9; i++)
        g_cur->unreg(names[i]);

    /* Name length boundary: 23 bytes fits, 24 bytes is rejected. */
    rec(g_cur->reg("aaaaaaaaaaaaaaaaaaaaaaa", NULL));
    rec(g_cur->reg("bbbbbbbbbbbbbbbbbbbbbbbb", NULL));
    g_cur->unreg("aaaaaaaaaaaaaaaaaaaaaaa");

    /* A callback that unregisters itself is called exactly once. */
    g_cur->reg("self", cb_self);
    g_cur->set("self", 777u, 1);
    releases[g_idx] = 0;
    rec(g_cur->trim());
    rec(releases[g_idx]);
    rec((long long)g_cur->bytes());

    /* Non-releasable data is never trimmed. */
    g_cur->reg("keep", NULL);
    g_cur->set("keep", 512u * 1024u, 0);
    rec(g_cur->trim());
    rec((long long)g_cur->bytes());
    g_cur->unreg("keep");

    /* Enforce below budget must not touch anything. */
    g_cur->reg("small", NULL);
    g_cur->set("small", 64u * 1024u, 1);
    rec(g_cur->enforce());
    rec((long long)g_cur->bytes());
    g_cur->unreg("small");
}

static void scenario_trim_clear_before_callback(void)
{
    /* Both slots are cleared before the first callback runs, so a callback
     * observing the registry sees zero releasable bytes for its peer. */
    rec(g_cur->reg("alpha", cb_unit));
    rec(g_cur->reg("beta", cb_new));
    g_cur->set("alpha", 100u, 1);
    g_cur->set("beta", 200u, 1);
    releases[g_idx] = 0;
    rec(g_cur->trim());
    rec((long long)g_cur->bytes());
    rec(releases[g_idx]);
    g_cur->unreg("alpha");
    g_cur->unreg("beta");
}

int main(void)
{
    int idx;
    int failures = 0;

    for (idx = 0; idx < 2; idx++) {
        g_cur = &IMPLS[idx];
        g_idx = idx;
        trace_len[idx] = 0;
        releases[idx] = 0;
        scenario_contract();
        scenario_trim_clear_before_callback();
    }

    if (trace_len[0] != trace_len[1]) {
        printf("FAIL trace length: c=%d rust=%d\n", trace_len[0],
               trace_len[1]);
        failures++;
    } else {
        int i;

        for (i = 0; i < trace_len[0]; i++) {
            if (trace[0][i] != trace[1][i]) {
                printf("FAIL trace[%d]: c=%lld rust=%lld\n", i,
                       trace[0][i], trace[1][i]);
                failures++;
            }
        }
    }

    printf("cache_equiv_test: %d steps compared, %d failures\n",
           trace_len[0], failures);
    return failures == 0 ? 0 : 1;
}
