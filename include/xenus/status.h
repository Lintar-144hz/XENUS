#ifndef XENUS_STATUS_H
#define XENUS_STATUS_H

/*
 * Live hardware / network / power status.
 *
 * Everything here is read from the host: UCore's capability probe
 * (sysfs, Android/termux tools), getifaddrs, /proc/net/route,
 * /etc/resolv.conf and /sys.  Nothing is synthesised.  When the host
 * does not expose a capability the corresponding field stays zero and
 * callers must render it as unavailable.
 */
#include <stddef.h>

#include <xenus/ucore.h>

#define XENUS_STATUS_IFACE_MAX  8
#define XENUS_STATUS_NAME_MAX   32
#define XENUS_STATUS_ADDR_MAX   64
#define XENUS_STATUS_DNS_MAX    3
#define XENUS_STATUS_GOV_MAX    8

typedef struct {
    char name[XENUS_STATUS_NAME_MAX];
    char address[XENUS_STATUS_ADDR_MAX];  /* first IPv4, else first IPv6 */
    char mac[24];
    char state[16];                       /* operstate, e.g. "up" */
    int up;                               /* IFF_UP and IFF_RUNNING */
    int wireless;                         /* /sys/class/net/<n>/wireless */
} xenus_status_iface_t;

typedef struct {
    xenus_core_hardware_t hw;
    int hw_valid;

    int iface_count;
    xenus_status_iface_t ifaces[XENUS_STATUS_IFACE_MAX];
    int up_count;

    int default_route;
    char default_iface[XENUS_STATUS_NAME_MAX];

    int dns_count;
    char dns[XENUS_STATUS_DNS_MAX][XENUS_STATUS_ADDR_MAX];

    int governor_count;
    char governors[XENUS_STATUS_GOV_MAX][24];
    char governor[24];
    int governor_writable;

    int suspend_available;  /* /sys/power/state advertises "mem" */
} xenus_status_info_t;

void status_init(void);
void status_shutdown(void);

/*
 * Cached snapshot.  The hardware probe is delegated to UCore (which
 * already rate-limits it) and the network scan is refreshed at most
 * once every two seconds, so this is cheap enough for the event loop.
 */
const xenus_status_info_t *status_snapshot(void);
void status_invalidate(void);

int status_set_governor(const char *name);
const char *status_last_error(void);

/* Pure parsers, exposed for tests.  Return counts or 0/-1. */
int status_parse_route(const char *text, char *iface, size_t iface_size);
int status_parse_resolv(const char *text,
                        char dns[XENUS_STATUS_DNS_MAX][XENUS_STATUS_ADDR_MAX]);
int status_parse_power_state(const char *text);
int status_parse_governor_list(const char *text, char list[][24], int max);

#endif
