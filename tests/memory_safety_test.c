/*
 * XENUS memory-safety regressions.
 *
 * These tests target the fixed-size boundaries that the Security-First Rust
 * migration touched: the App API event ring (now Rust), the bounded parsing
 * helpers used by auth/config (Rust), and the UCore process accessors.
 *
 * They are intentionally adversarial: full tables, missing NUL terminators,
 * oversized keys/values and NULL pointers.
 */
#include <xenus/common.h>
#include <xenus/config_manager.h>
#include <xenus/event.h>
#include <xenus/safe.h>
#include <xenus/ucore.h>

#include <stdio.h>
#include <string.h>
#include <unistd.h>

static int checks;
static int failures;

#define CHECK(cond, msg)                                                     \
    do {                                                                     \
        checks++;                                                            \
        if (!(cond)) {                                                       \
            failures++;                                                      \
            printf("FAIL %s:%d: %s\n", __FILE__, __LINE__, (msg));           \
        }                                                                    \
    } while (0)

#define CHECK_INT(got, want, msg)                                            \
    do {                                                                     \
        long g_ = (long)(got);                                               \
        long w_ = (long)(want);                                              \
        checks++;                                                            \
        if (g_ != w_) {                                                      \
            failures++;                                                      \
            printf("FAIL %s:%d: %s (got %ld, want %ld)\n", __FILE__,         \
                   __LINE__, (msg), g_, w_);                                 \
        }                                                                    \
    } while (0)

/* --------------------------------------------------------- safe helpers -- */

static void test_safe_helpers(void)
{
    char dst[8];
    char big[700];
    int value = 1234;

    memset(dst, 0x7f, sizeof(dst));
    CHECK_INT(xenus_safe_copy(dst, sizeof(dst), "abcdefghij"), 7,
              "copy is truncated");
    CHECK_INT(dst[7], 0, "copy is NUL terminated");
    CHECK(strcmp(dst, "abcdefg") == 0, "copy contents");

    CHECK_INT(xenus_safe_copy(NULL, 0, "x"), 0, "null destination");
    dst[0] = 'q';
    CHECK_INT(xenus_safe_copy(dst, sizeof(dst), NULL), 0, "null source");
    CHECK_INT(dst[0], 0, "null source empties destination");

    CHECK_INT(xenus_safe_parse_int(" -2147483648 ", &value), 1,
              "int minimum accepted");
    CHECK_INT(value, -2147483648LL, "int minimum value");
    CHECK_INT(xenus_safe_parse_int("2147483647", &value), 1,
              "int maximum accepted");
    CHECK_INT(value, 2147483647, "int maximum value");
    CHECK_INT(xenus_safe_parse_int("2147483648", &value), 0,
              "int overflow rejected");
    CHECK_INT(xenus_safe_parse_int("12x", &value), 0,
              "trailing garbage rejected");
    CHECK_INT(xenus_safe_parse_int(NULL, &value), 0, "null parse rejected");

    CHECK_INT(xenus_safe_ct_equal("same", "same", 16), 1, "equal strings");
    CHECK_INT(xenus_safe_ct_equal("same", "samf", 16), 0, "different strings");
    CHECK_INT(xenus_safe_ct_equal("same", "sam", 16), 0, "length mismatch");
    CHECK_INT(xenus_safe_ct_equal(NULL, "x", 16), 0, "null compare");

    CHECK_INT(xenus_safe_hash_valid("$y$j9T$abc$def", 256), 1,
              "yescrypt verifier accepted");
    CHECK_INT(xenus_safe_hash_valid("$6$abc$def", 256), 0,
              "non-yescrypt verifier rejected");
    memset(big, 'a', sizeof(big));
    big[sizeof(big) - 1] = '\0';
    CHECK_INT(xenus_safe_hash_valid(big, sizeof(big)), 0,
              "unterminated-style oversized verifier rejected");
    CHECK_INT(xenus_safe_recovery_key_valid(big, sizeof(big)), 0,
              "oversized recovery key rejected");
    CHECK_INT(xenus_safe_recovery_key_valid(
                  "0123456789abcdef0123456789abcdef"
                  "0123456789abcdef0123456789abcdef", 65),
              1, "valid recovery key");
}

/* ----------------------------------------------------------- event ring -- */

static int cb_calls;

static void count_cb(const xenus_event_t *ev, void *user)
{
    (void)ev;
    (void)user;
    cb_calls++;
}

static int self_unsub;
static void self_cb(const xenus_event_t *ev, void *user)
{
    (void)ev;
    (void)user;
    cb_calls++;
    if (!self_unsub) {
        self_unsub = 1;
        CHECK_INT(xenus_event_unsubscribe(self_cb, NULL), XENUS_OK,
                  "callback can unsubscribe itself");
    }
}

static void test_event_ring(void)
{
    xenus_event_t ev;
    int i;

    xenus_event_clear();
    CHECK_INT(xenus_event_pending(), 0, "clear empties ring");

    /* The value object is copied; a full text array without a NUL byte in its
       last slot must still be safe and must get a timestamp. */
    memset(&ev, 0, sizeof(ev));
    ev.type = XENUS_EVENT_CUSTOM;
    memset(ev.text, 'T', sizeof(ev.text));
    CHECK_INT(xenus_event_post(&ev), XENUS_OK, "full-width payload posted");
    CHECK_INT(xenus_event_pending(), 1, "payload queued");
    cb_calls = 0;
    CHECK_INT(xenus_event_subscribe(XENUS_EVENT_ANY, count_cb, NULL), XENUS_OK,
              "subscribe wildcard");
    CHECK_INT(xenus_event_dispatch(), 1, "payload delivered");
    CHECK(cb_calls == 1, "callback ran once");
    CHECK_INT(xenus_event_unsubscribe(count_cb, NULL), XENUS_OK,
              "unsubscribe wildcard");

    /* Queue overflow keeps exactly the newest 64 entries. */
    xenus_event_clear();
    memset(&ev, 0, sizeof(ev));
    ev.type = XENUS_EVENT_CUSTOM;
    for (i = 0; i < 70; i++) {
        ev.code = (uint32_t)i;
        CHECK_INT(xenus_event_post(&ev), XENUS_OK, "post under overflow");
    }
    CHECK_INT(xenus_event_pending(), 64, "ring capped at 64");
    xenus_event_clear();

    /* Subscriber table is exactly 32 entries; the 33rd is rejected. */
    for (i = 0; i < 32; i++) {
        CHECK_INT(xenus_event_subscribe(XENUS_EVENT_ANY, count_cb,
                                        (void *)(long)i),
                  XENUS_OK, "subscriber slot");
    }
    CHECK_INT(xenus_event_subscribe(XENUS_EVENT_ANY, count_cb, NULL),
              XENUS_ERR_FULL, "subscriber table full");
    CHECK_INT(xenus_event_unsubscribe(count_cb, (void *)(long)31), XENUS_OK,
              "free one subscriber slot");
    CHECK_INT(xenus_event_subscribe(XENUS_EVENT_ANY, count_cb, NULL), XENUS_OK,
              "slot reusable");
    CHECK_INT(xenus_event_unsubscribe(count_cb, (void *)0xdeadbeef),
              XENUS_ERR_NOT_FOUND, "unknown subscriber rejected");
    for (i = 0; i < 32; i++)
        xenus_event_unsubscribe(count_cb, (void *)(long)i);
    xenus_event_unsubscribe(count_cb, NULL);

    /* Mutating the subscriber table from inside dispatch must not corrupt the
       ring or the remaining deliveries. */
    xenus_event_clear();
    self_unsub = 0;
    cb_calls = 0;
    CHECK_INT(xenus_event_subscribe(XENUS_EVENT_ANY, self_cb, NULL), XENUS_OK,
              "subscribe self-unsubscriber");
    ev.type = XENUS_EVENT_CUSTOM;
    xenus_event_post(&ev);
    xenus_event_post(&ev);
    CHECK_INT(xenus_event_dispatch(), 1, "self-unsubscribe stops later delivery");
    CHECK(cb_calls == 1, "self callback ran once");
    CHECK_INT(xenus_event_pending(), 0, "ring drained");

    CHECK_INT(xenus_event_post(NULL), XENUS_ERR_ARG, "null event rejected");
    ev.type = XENUS_EVENT_ANY;
    CHECK_INT(xenus_event_post(&ev), XENUS_ERR_ARG, "ANY cannot be posted");
    CHECK_INT(xenus_event_subscribe(-1, count_cb, NULL), XENUS_ERR_ARG,
              "negative type rejected");
    CHECK_INT(xenus_event_subscribe(XENUS_EVENT_ANY, NULL, NULL), XENUS_ERR_ARG,
              "null callback rejected");
}

/* ------------------------------------------------------- config parsing -- */

static void test_config_boundaries(void)
{
    xenus_config_manager_t m;
    char key[80];
    char value[XENUS_CFG_VALUE_LEN + 16];

    xenus_cfg_init(&m);
    memset(key, 'k', sizeof(key));
    key[sizeof(key) - 1] = '\0';
    CHECK_INT(xenus_cfg_define(&m, &(xenus_cfg_spec_t){
                  key, XENUS_CFG_STRING, "v", 0, 0, 0, NULL}),
              XENUS_ERR_ARG, "oversized key rejected");
    CHECK_INT(xenus_cfg_key_is_secret(key), 0, "long key secret scan is safe");

    CHECK_INT(xenus_cfg_define(&m, &(xenus_cfg_spec_t){
                  "ui.name", XENUS_CFG_STRING, "x", 0, 0, 0, NULL}),
              XENUS_OK, "define bounded string");

    memset(value, 'v', sizeof(value));
    value[sizeof(value) - 1] = '\0';
    CHECK_INT(xenus_cfg_set_string(&m, "ui.name", value), XENUS_ERR_ARG,
              "oversized value rejected");
    value[XENUS_CFG_VALUE_LEN - 1] = '\0';
    CHECK_INT(xenus_cfg_set_string(&m, "ui.name", value), XENUS_OK,
              "maximum-length value accepted");
    CHECK(strlen(xenus_cfg_get(&m, "ui.name")) == XENUS_CFG_VALUE_LEN - 1,
          "maximum value preserved");
    CHECK_INT(xenus_cfg_set_int(&m, "ui.name", 1), XENUS_ERR_ARG,
              "type mismatch rejected");
}

/* -------------------------------------------------------- process paths -- */

static void test_process_accessors(void)
{
    xenus_core_proc_t p;
    xenus_core_proc_t list[4];

    memset(&p, 0xaa, sizeof(p));
    CHECK_INT(xenus_core_process_get(-1, &p), XENUS_CORE_ERR_ARG,
              "negative pid rejected");
    CHECK_INT(xenus_core_process_get(0, &p), XENUS_CORE_ERR_ARG,
              "zero pid rejected");
    CHECK_INT(xenus_core_process_get((int)getpid(), &p), XENUS_CORE_OK,
              "self process readable");
    CHECK_INT(p.pid, (int)getpid(), "self pid recorded");
    CHECK_INT(xenus_core_process_get(0x7ffffffe, &p), XENUS_CORE_ERR_UNAVAILABLE,
              "missing process handled");
    CHECK_INT(xenus_core_process_get((int)getpid(), NULL), XENUS_CORE_ERR_ARG,
              "null process output rejected");
    CHECK_INT(xenus_core_processes(list, 4), 4, "snapshot honours capacity");
    CHECK_INT(xenus_core_processes(NULL, 4), 0, "null snapshot rejected");
}

int main(void)
{
    printf("XENUS memory safety tests\n");
    test_safe_helpers();
    test_event_ring();
    test_config_boundaries();
    test_process_accessors();

    printf("%d checks, %d failures\n", checks, failures);
    return failures == 0 ? 0 : 1;
}
