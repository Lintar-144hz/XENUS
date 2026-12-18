/*
 * Cache engine A/B benchmark: the unmodified C reference (src/cache.c, symbols
 * renamed) versus the Rust engine (rust/ucore/src/cache.rs), in one process,
 * same workload, same compiler flags for the caller.
 *
 * This engine is a registry of releasable caches, not a key/value cache, so
 * there is no hit/miss ratio to tune.  What matters is the cost of the calls
 * modules make on their hot paths (register/set/unregister/bytes) and the
 * cost of the periodic enforcement pass, which parses /proc/meminfo.
 *
 * Usage: ./tests/cache_bench [iterations] [enforce-iterations]
 */

#include "../src/cache.h"

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

int xenus_cache_ref_register(const char *name, void (*release)(void));
void xenus_cache_ref_set(const char *name, size_t bytes, int releasable);
void xenus_cache_ref_unregister(const char *name);
void xenus_cache_ref_tick(void);
int xenus_cache_ref_enforce(void);
int xenus_cache_ref_trim(void);
size_t xenus_cache_ref_bytes(void);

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

static volatile size_t sink;

/* CPU time instead of wall time: the benchmark must not measure scheduler
 * noise or other containers sharing the host. */
static uint64_t now_ns(void)
{
    struct timespec ts;

    clock_gettime(CLOCK_PROCESS_CPUTIME_ID, &ts);
    return (uint64_t)ts.tv_sec * 1000000000ull + (uint64_t)ts.tv_nsec;
}

static long rss_kb(void)
{
    FILE *f = fopen("/proc/self/statm", "r");
    long total = 0;
    long resident = 0;

    if (f == NULL)
        return -1;
    if (fscanf(f, "%ld %ld", &total, &resident) != 2)
        resident = -1;
    fclose(f);
    return resident < 0 ? -1 : resident * 4;
}

/* Each benchmark leaves the registry clean for the next run. */

static void bench_register_hit(const Impl *im, long iters)
{
    long i;

    for (i = 0; i < iters; i++) {
        sink += (size_t)im->reg("bench-hit", NULL);
        im->unreg("bench-hit");
    }
}

static void bench_register_miss(const Impl *im, long iters)
{
    long i;

    /* One slot is always free, so every iteration allocates a fresh slot. */
    im->reg("bench-keep", NULL);
    for (i = 0; i < iters; i++) {
        sink += (size_t)im->reg("bench-miss", NULL);
        im->unreg("bench-miss");
    }
    im->unreg("bench-keep");
}

static void bench_set(const Impl *im, long iters)
{
    long i;

    im->reg("bench-set", NULL);
    for (i = 0; i < iters; i++)
        im->set("bench-set", (size_t)i, (int)(i & 1));
    im->unreg("bench-set");
}

static void bench_bytes(const Impl *im, long iters)
{
    long i;
    int k;

    for (k = 0; k < 8; k++) {
        char name[16];

        snprintf(name, sizeof(name), "b%d", k);
        im->reg(name, NULL);
        im->set(name, 1024u, 1);
    }
    for (i = 0; i < iters; i++)
        sink += im->bytes();
    for (k = 0; k < 8; k++) {
        char name[16];

        snprintf(name, sizeof(name), "b%d", k);
        im->unreg(name);
    }
}

static void cb_noop(void)
{
}

static void bench_trim(const Impl *im, long iters)
{
    long i;
    int k;

    for (k = 0; k < 4; k++) {
        char name[16];

        snprintf(name, sizeof(name), "t%d", k);
        im->reg(name, cb_noop);
    }
    for (i = 0; i < iters; i++) {
        for (k = 0; k < 4; k++) {
            char name[16];

            snprintf(name, sizeof(name), "t%d", k);
            im->set(name, 4096u, 1);
        }
        sink += (size_t)im->trim();
    }
    for (k = 0; k < 4; k++) {
        char name[16];

        snprintf(name, sizeof(name), "t%d", k);
        im->unreg(name);
    }
}

static void bench_enforce(const Impl *im, long iters)
{
    long i;

    /* Well below the 2 MiB budget, so enforce only reads /proc/meminfo. */
    im->reg("bench-enforce", NULL);
    im->set("bench-enforce", 4096u, 1);
    for (i = 0; i < iters; i++)
        sink += (size_t)im->enforce();
    im->unreg("bench-enforce");
}

static int cmp_u64(const void *a, const void *b)
{
    uint64_t x = *(const uint64_t *)a;
    uint64_t y = *(const uint64_t *)b;

    return x < y ? -1 : (x > y ? 1 : 0);
}

/* /proc reads under PRoot have long-tail stalls; report the median single-call
 * cost instead of a total so one scheduler hiccup cannot move the result. */
static uint64_t bench_enforce_median(const Impl *im, long iters,
                                     uint64_t *p10, uint64_t *p90)
{
    uint64_t *samples;
    uint64_t median;
    long i;

    *p10 = 0;
    *p90 = 0;
    samples = malloc((size_t)iters * sizeof(*samples));
    if (samples == NULL)
        return 0;

    im->reg("bench-enforce", NULL);
    im->set("bench-enforce", 4096u, 1);
    for (i = 0; i < iters; i++) {
        uint64_t t0 = now_ns();
        int rc = im->enforce();
        uint64_t t1 = now_ns();

        sink += (size_t)rc;
        samples[i] = t1 - t0;
    }
    im->unreg("bench-enforce");

    qsort(samples, (size_t)iters, sizeof(*samples), cmp_u64);
    median = samples[iters / 2];
    *p10 = samples[iters / 10];
    *p90 = samples[iters * 9 / 10];
    free(samples);
    return median;
}

typedef void (*BenchFn)(const Impl *, long);

typedef struct {
    const char *name;
    BenchFn fn;
    long iters;
} Bench;

static uint64_t run(const Bench *b, const Impl *im)
{
    uint64_t t0;
    uint64_t t1;

    b->fn(im, b->iters / 20 + 1); /* warm-up */
    t0 = now_ns();
    b->fn(im, b->iters);
    t1 = now_ns();
    return t1 - t0;
}

int main(int argc, char **argv)
{
    long iters = argc > 1 ? strtol(argv[1], NULL, 10) : 2000000;
    long enforce_iters = argc > 2 ? strtol(argv[2], NULL, 10) : 20000;
    long rss_before;
    long rss_after;
    size_t i;

    const Bench benches[] = {
        { "register hit", bench_register_hit, iters },
        { "register miss", bench_register_miss, iters },
        { "set", bench_set, iters },
        { "bytes", bench_bytes, iters },
        { "trim (4 cbs)", bench_trim, iters / 4 + 1 },
        { "enforce (/proc)", bench_enforce, enforce_iters },
    };

    rss_before = rss_kb();
    printf("%-16s %-6s %10s %10s\n", "operation", "impl", "ns/op", "iters");
    printf("%-16s %-6s %10s %10s\n", "----------------",
           "------", "----------", "----------");

    for (i = 0; i < sizeof(benches) / sizeof(benches[0]); i++) {
        uint64_t best[2] = { UINT64_MAX, UINT64_MAX };
        int round;
        int k;

        /* Alternate the order and keep the best of three rounds so neither
         * implementation benefits from a warm cache. */
        for (round = 0; round < 3; round++) {
            for (k = 0; k < 2; k++) {
                int idx = round == 0 ? k : 1 - k;
                uint64_t ns = run(&benches[i], &IMPLS[idx]);

                if (ns < best[idx])
                    best[idx] = ns;
            }
        }

        for (k = 0; k < 2; k++) {
            double per_op = (double)best[k] / (double)benches[i].iters;

            if (benches[i].fn == bench_enforce) {
                uint64_t p10;
                uint64_t p90;
                uint64_t median = bench_enforce_median(&IMPLS[k],
                                                       benches[i].iters,
                                                       &p10, &p90);

                printf("%-16s %-6s %10.2f %10ld  (p10 %.2f p90 %.2f)\n",
                       benches[i].name, IMPLS[k].label, (double)median,
                       benches[i].iters, (double)p10, (double)p90);
                best[k] = p10;
                continue;
            }
            printf("%-16s %-6s %10.2f %10ld\n", benches[i].name,
                   IMPLS[k].label, per_op, benches[i].iters);
        }
        if (best[0] != 0 && best[1] != 0)
            printf("%-16s %-6s %10.2fx%s\n", "", "ratio",
                   (double)best[0] / (double)best[1],
                   benches[i].fn == bench_enforce ? " (p10 ratio)" : "");
    }

    rss_after = rss_kb();
    printf("\nrss before=%ld kB after=%ld kB (delta %ld kB), sink=%zu\n",
           rss_before, rss_after, rss_after - rss_before, sink);
    return 0;
}
