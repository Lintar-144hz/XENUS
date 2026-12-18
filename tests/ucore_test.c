/*
 * UCore runtime tests - no X server required.
 *
 * These checks are deliberately about invariants the shell relies on:
 * the runtime comes up, procfs/sysfs facts are populated, every snapshot
 * honours its capacity, and unsupported hardware is reported honestly
 * instead of being fabricated.
 */
#include <xenus/ucore.h>

#include <stdio.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

static int checks;
static int failures;

static int module_init_calls;
static int module_shutdown_calls;

static int test_module_init(void)
{
    module_init_calls++;
    return 0;
}

static void test_module_shutdown(void)
{
    module_shutdown_calls++;
}

static int event_a_calls;
static int event_b_calls;
static int event_c_calls;
static int event_a_mutated;
static int event_unsub_result;
static int event_sub_result;

static void event_callback_b(const xenus_core_event_t *ev, void *user)
{
    (void)ev;
    (void)user;
    event_b_calls++;
}

static void event_callback_c(const xenus_core_event_t *ev, void *user)
{
    (void)ev;
    (void)user;
    event_c_calls++;
}

static void event_callback_a(const xenus_core_event_t *ev, void *user)
{
    (void)ev;
    (void)user;
    event_a_calls++;

    if (!event_a_mutated) {
        event_a_mutated = 1;
        event_unsub_result =
            xenus_core_event_unsubscribe(event_callback_b, NULL);
        event_sub_result =
            xenus_core_event_subscribe(XENUS_CORE_EV_HARDWARE,
                                      event_callback_c, NULL);
    }
}

#define CHECK(cond, msg)                                                     \
    do {                                                                     \
        checks++;                                                            \
        if (!(cond)) {                                                       \
            failures++;                                                      \
            printf("FAIL %s:%d: %s\n", __FILE__, __LINE__, (msg));           \
        }                                                                    \
    } while (0)

int main(void)
{
    xenus_core_sysinfo_t info;
    xenus_core_load_t load;
    xenus_core_hardware_t hw;
    xenus_core_proc_t procs[8];
    xenus_core_app_t apps[4];
    xenus_core_service_t svcs[8];
    xenus_core_module_t mods[XENUS_CORE_MAX_MODULES];
    xenus_core_log_entry_t logs[4];
    xenus_core_event_t ev;
    int n;

    /* Invalid FFI input is rejected before initialization too. */
    CHECK(xenus_core_load(NULL) == -1, "null load rejected");
    CHECK(xenus_core_processes(NULL, 8) == 0, "null process output rejected");
    CHECK(xenus_core_process_get(1, NULL) == XENUS_CORE_ERR_ARG,
          "null process_get output rejected");
    CHECK(xenus_core_hardware(NULL, 0) == XENUS_CORE_ERR_ARG,
          "null hardware output rejected");
    CHECK(xenus_core_log_entries(NULL, 4) == 0, "null log output rejected");
    CHECK(xenus_core_modules(NULL, 4) == 0, "null module output rejected");
    CHECK(xenus_core_event_subscribe(XENUS_CORE_EV_HARDWARE, NULL, NULL) ==
              XENUS_CORE_ERR_ARG, "null event callback rejected");
    CHECK(xenus_core_event_subscribe(-1, event_callback_a, NULL) ==
              XENUS_CORE_ERR_ARG, "negative event type rejected");
    CHECK(xenus_core_event_unsubscribe(NULL, NULL) == XENUS_CORE_ERR_ARG,
          "null unsubscribe rejected");
    CHECK(xenus_core_event_emit(0, "test", "bad") == XENUS_CORE_ERR_ARG,
          "zero event type rejected");
    CHECK(xenus_core_event_poll(NULL) == 0, "null event poll rejected");
    CHECK(strcmp(xenus_core_process_action_name(
                     (xenus_core_proc_action_t)99), "?") == 0,
          "unknown action name");
    CHECK(xenus_core_process_action(0, XENUS_PROC_TERM) ==
              XENUS_CORE_ERR_ARG, "pid zero action rejected");
    CHECK(xenus_core_process_action((int)getpid(), XENUS_PROC_TERM) ==
              XENUS_CORE_ERR_DENIED, "self is a critical process");
    CHECK(xenus_core_process_is_critical(1) != 0, "pid 1 is critical");

    CHECK(xenus_core_state() == XENUS_CORE_DOWN, "starts down");
    CHECK(xenus_core_init(NULL) == XENUS_CORE_OK, "init succeeds");
    CHECK(xenus_core_state() == XENUS_CORE_RUNNING, "running after init");
    CHECK(xenus_core_init(NULL) == XENUS_CORE_ERR_STATE,
          "double init rejected");
    CHECK(strcmp(xenus_core_version(), "1.0") == 0, "version exposed");
    CHECK(xenus_core_started_ms() > 0, "start timestamp recorded");
    CHECK(xenus_core_tick() == 1, "first tick samples immediately");
    CHECK(xenus_core_tick() == 0, "immediate tick is rate limited");

    info = *xenus_core_sysinfo();
    CHECK(info.os[0] != '\0', "os name populated");
    CHECK(info.kernel[0] != '\0', "kernel populated");
    CHECK(info.arch[0] != '\0', "arch populated");
    CHECK(info.cpus >= 1, "cpu count sane");
    CHECK(info.mem_total_mb > 0, "memory total detected");

    CHECK(xenus_core_load(&load) == XENUS_CORE_OK, "load sampled");
    CHECK(load.mem.total_kb > 0, "meminfo parsed");
    CHECK(load.mem_percent >= 0.0 && load.mem_percent <= 100.0,
          "memory percent bounded");
    CHECK(load.uptime_sec > 0, "uptime sampled");

    n = xenus_core_processes(procs, 8);
    CHECK(n > 0, "process snapshot non-empty");
    CHECK(n <= 8, "process snapshot honours capacity");
    CHECK(procs[0].pid > 0, "pid populated");
    CHECK(procs[0].name[0] != '\0', "process name populated");

    n = xenus_core_apps(apps, 4);
    CHECK(n >= 0 && n <= 4, "application snapshot honours capacity");
    n = xenus_core_services(svcs, 8);
    CHECK(n > 0, "services discovered");
    CHECK(n <= 8, "service snapshot honours capacity");
    n = xenus_core_modules(mods, XENUS_CORE_MAX_MODULES);
    CHECK(n >= 5, "core modules registered");
    CHECK(n <= XENUS_CORE_MAX_MODULES, "module snapshot honours capacity");

    CHECK(xenus_core_module_register("testmod", "1.0", "lifecycle test",
                                     test_module_init,
                                     test_module_shutdown) == XENUS_CORE_OK,
          "test module registered");
    CHECK(module_init_calls == 1, "module init callback ran once");
    CHECK(xenus_core_module_register("testmod", "1.0", "duplicate",
                                     NULL, NULL) == XENUS_CORE_ERR_STATE,
          "duplicate module rejected");
    CHECK(xenus_core_module_register(NULL, "1.0", "bad", NULL, NULL) ==
              XENUS_CORE_ERR_ARG, "null module name rejected");
    CHECK(xenus_core_module_stop("testmod") == XENUS_CORE_OK,
          "test module stopped");
    CHECK(module_shutdown_calls == 1, "module shutdown callback ran");
    CHECK(xenus_core_module_stop("testmod") == XENUS_CORE_OK,
          "stopping inactive module is idempotent");
    CHECK(module_shutdown_calls == 1, "inactive stop does not re-run shutdown");
    CHECK(xenus_core_module_start("testmod") == XENUS_CORE_OK,
          "test module restarted");
    CHECK(module_init_calls == 2, "restart re-ran init callback");
    CHECK(xenus_core_module_start("missing-module") ==
              XENUS_CORE_ERR_UNAVAILABLE, "unknown module rejected");

    CHECK(xenus_core_hardware(&hw, 1) == XENUS_CORE_OK, "hardware probed");
    CHECK(hw.wifi >= XENUS_HW_UNKNOWN && hw.wifi <= XENUS_HW_DENIED,
          "wifi state is a real enum");
    CHECK(hw.battery >= XENUS_HW_UNKNOWN && hw.battery <= XENUS_HW_DENIED,
          "battery state is a real enum");
    if (hw.battery == XENUS_HW_UNAVAILABLE)
        CHECK(hw.battery_percent == 0, "unavailable battery has no fake level");
    if (hw.volume == XENUS_HW_UNAVAILABLE)
        CHECK(hw.volume_percent == 0, "unavailable volume has no fake level");

    /*
     * The 4 s snapshot TTL must never fall back to the slow command
     * bridges: the panel and Settings read hardware() from the UI event
     * loop, so a refresh after the TTL has to stay sysfs-only.  The old
     * behavior spent ~1 s in termux-* probes here and froze the shell.
     */
    {
        struct timespec t0, t1, pause = { 4, 200000000 };
        long ms;

        nanosleep(&pause, NULL);
        clock_gettime(CLOCK_MONOTONIC, &t0);
        CHECK(xenus_core_hardware(&hw, 0) == XENUS_CORE_OK,
              "hardware refresh after TTL succeeds");
        clock_gettime(CLOCK_MONOTONIC, &t1);
        ms = (t1.tv_sec - t0.tv_sec) * 1000L +
             (t1.tv_nsec - t0.tv_nsec) / 1000000L;
        printf("ucore_test: TTL hardware refresh took %ld ms\n", ms);
        CHECK(ms < 500, "TTL hardware refresh stays off the command bridges");
    }

    xenus_core_dnd_set(1);
    CHECK(xenus_core_dnd_get() == 1, "dnd can be enabled");
    xenus_core_dnd_set(0);
    CHECK(xenus_core_dnd_get() == 0, "dnd can be disabled");

    xenus_core_log(1, "probe %d", 42);
    CHECK(xenus_core_log_entries(logs, 1) == 1, "log ring readable");
    CHECK(strcmp(logs[0].text, "probe 42") == 0,
          "variadic log shim reaches Rust ring");
    CHECK(strcmp(logs[0].source, "ucore") == 0, "log source populated");
    CHECK(logs[0].level == 1, "log level preserved");

    CHECK(xenus_core_event_subscribe(XENUS_CORE_EV_HARDWARE,
                                    event_callback_a, NULL) == XENUS_CORE_OK,
          "subscribe callback A");
    CHECK(xenus_core_event_subscribe(XENUS_CORE_EV_HARDWARE,
                                    event_callback_b, NULL) == XENUS_CORE_OK,
          "subscribe callback B");

    CHECK(xenus_core_event_emit(XENUS_CORE_EV_HARDWARE, "test", "snapshot-1")
              == XENUS_CORE_OK,
          "first snapshot event emitted");
    CHECK(event_a_calls == 1 && event_b_calls == 1 && event_c_calls == 0,
          "subscription changes do not alter current dispatch");
    CHECK(event_unsub_result == XENUS_CORE_OK,
          "callback A successfully unsubscribes B");
    CHECK(event_sub_result == XENUS_CORE_OK,
          "callback A successfully subscribes C");

    CHECK(xenus_core_event_emit(XENUS_CORE_EV_HARDWARE, "test", "snapshot-2")
              == XENUS_CORE_OK,
          "second snapshot event emitted");
    CHECK(event_a_calls == 2 && event_b_calls == 1 && event_c_calls == 1,
          "next dispatch uses updated subscriptions");

    xenus_core_event_unsubscribe(event_callback_a, NULL);
    xenus_core_event_unsubscribe(event_callback_c, NULL);

    CHECK(xenus_core_event_emit(XENUS_CORE_EV_HARDWARE, "test", "probe") == 0,
          "event emitted");
    xenus_core_event_pump();
    CHECK(xenus_core_event_poll(&ev) == 0 || ev.type != 0, "event ring usable");

    CHECK(xenus_core_log_entries(logs, 4) >= 0, "log ring readable");
    CHECK(strcmp(xenus_core_status_str(XENUS_CORE_OK), "ok") == 0,
          "status string");

    xenus_core_shutdown();
    CHECK(xenus_core_state() == XENUS_CORE_DOWN, "shutdown returns down");
    CHECK(strlen(xenus_core_config_path()) == 0,
          "shutdown clears config path");
    CHECK(xenus_core_modules(mods, 4) == 0, "shutdown clears modules");
    CHECK(xenus_core_log_entries(logs, 4) == 0, "shutdown clears log ring");
    CHECK(xenus_core_event_poll(&ev) == 0, "shutdown clears event ring");
    CHECK(xenus_core_module_register("late", "1.0", "", NULL, NULL) ==
              XENUS_CORE_ERR_STATE, "module registration requires running state");
    xenus_core_shutdown();
    CHECK(xenus_core_state() == XENUS_CORE_DOWN,
          "repeated shutdown is harmless");

    CHECK(xenus_core_init("/tmp/xenus-ucore-test.conf") == XENUS_CORE_OK,
          "repeated initialization succeeds");
    CHECK(strcmp(xenus_core_config_path(), "/tmp/xenus-ucore-test.conf") == 0,
          "config path preserved across ABI");
    {
        struct timespec t0, t1;
        long ms;

        clock_gettime(CLOCK_MONOTONIC, &t0);
        CHECK(xenus_core_hardware(&hw, 0) == XENUS_CORE_OK,
              "first snapshot after reinit succeeds");
        clock_gettime(CLOCK_MONOTONIC, &t1);
        ms = (t1.tv_sec - t0.tv_sec) * 1000L +
             (t1.tv_nsec - t0.tv_nsec) / 1000000L;
        printf("ucore_test: first snapshot after reinit took %ld ms\n", ms);
        CHECK(ms < 500, "first snapshot paints from sysfs, not command bridges");
    }
    CHECK(xenus_core_init(NULL) == XENUS_CORE_ERR_STATE,
          "double init rejected after reinit");
    xenus_core_shutdown();
    CHECK(xenus_core_state() == XENUS_CORE_DOWN, "second cycle shuts down");

    printf("ucore_test: %d checks, %d failures\n", checks, failures);
    return failures ? 1 : 0;
}
