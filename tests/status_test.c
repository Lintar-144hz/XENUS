/*
 * XENUS live status tests - parsers and honest capability reporting.
 */
#include <xenus/status.h>

#include <stdio.h>
#include <string.h>

static int failures;

#define CHECK(cond, msg) do { \
    if (!(cond)) { \
        printf("FAIL: %s\n", msg); \
        failures++; \
    } else { \
        printf("ok: %s\n", msg); \
    } \
} while (0)

int main(void)
{
    char iface[32];
    char dns[XENUS_STATUS_DNS_MAX][XENUS_STATUS_ADDR_MAX];
    char govs[XENUS_STATUS_GOV_MAX][24];
    const xenus_status_info_t *st;
    int n;

    CHECK(status_parse_route(NULL, iface, sizeof(iface)) == 0,
          "route: NULL input is rejected");
    CHECK(status_parse_route(
              "Iface\tDestination\tGateway\tFlags\n"
              "wlan0\t00000000\t0100A8C0\t0003\n"
              "eth0\t0000A8C0\t00000000\t0001\n",
              iface, sizeof(iface)) == 1 &&
              strcmp(iface, "wlan0") == 0,
          "route: IPv4 default route resolves to wlan0");
    CHECK(status_parse_route(
              "Iface\tDestination\tGateway\tFlags\n"
              "eth0\t00000000\t0100A8C0\t0000\n",
              iface, sizeof(iface)) == 0,
          "route: down default route is ignored");
    CHECK(status_parse_route(
              "eth0\t0000A8C0\t00000000\t0001\n",
              iface, sizeof(iface)) == 0,
          "route: non-default destination is ignored");

    n = status_parse_resolv(
        "# comment\n"
        "nameserver 192.168.1.1\n"
        "nameserver 1.1.1.1 # backup\n"
        "search lan\n"
        "nameserver 2606:4700:4700::1111\n"
        "nameserver 8.8.8.8\n",
        dns);
    CHECK(n == 3 && strcmp(dns[1], "1.1.1.1") == 0 &&
              strcmp(dns[2], "2606:4700:4700::1111") == 0,
          "resolv: nameservers parsed, comments and limit honored");

    CHECK(status_parse_power_state("freeze mem disk") == 1,
          "power: mem state is detected");
    CHECK(status_parse_power_state("freeze disk") == 0,
          "power: unsupported sleep states are rejected");

    n = status_parse_governor_list("performance powersave schedutil\n",
                                   govs, XENUS_STATUS_GOV_MAX);
    CHECK(n == 3 && strcmp(govs[0], "performance") == 0 &&
              strcmp(govs[2], "schedutil") == 0,
          "governor list parses whitespace-delimited tokens");

    status_init();
    st = status_snapshot();
    CHECK(st != NULL, "snapshot is never NULL");
    CHECK(st->hw_valid == 0 || st->hw_valid == 1,
          "hardware validity is a boolean");
    CHECK(st->iface_count >= 0 && st->iface_count <= XENUS_STATUS_IFACE_MAX,
          "interface count stays within bounds");
    CHECK(st->up_count >= 0 && st->up_count <= st->iface_count,
          "up interface count is consistent");
    CHECK(st->governor_count >= 0 &&
              st->governor_count <= XENUS_STATUS_GOV_MAX,
          "governor count stays within bounds");

    CHECK(status_set_governor(NULL) == -1 && status_last_error()[0],
          "governor: NULL selection fails with a message");
    CHECK(status_set_governor("xenus-no-such-governor") == -1 &&
              strstr(status_last_error(), "not an available") != NULL,
          "governor: unknown selection is refused honestly");

    status_shutdown();
    st = status_snapshot();   /* lazily refreshes after shutdown */
    CHECK(st != NULL, "snapshot refreshes lazily after shutdown");

    if (failures) {
        printf("%d status test(s) failed\n", failures);
        return 1;
    }
    printf("all status tests passed\n");
    return 0;
}
