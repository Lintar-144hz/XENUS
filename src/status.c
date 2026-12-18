/*
 * Live hardware / network / power status for XENUS.
 *
 * A single synchronous refresh is shared by the panel and Settings.
 * UCore owns the hardware probe (and rate-limits it); the interface
 * scan is cached for two seconds.  There is no thread and no polling
 * loop - the WM event loop calls status_snapshot() when it paints.
 */
#define _DEFAULT_SOURCE
#define _POSIX_C_SOURCE 200809L

#include <xenus/status.h>

#include <arpa/inet.h>
#include <ctype.h>
#include <errno.h>
#include <fcntl.h>
#include <ifaddrs.h>
#include <net/if.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

#define STATUS_TTL_MS 5000

#define SYS_GOV_DIR   "/sys/devices/system/cpu/cpufreq"
#define SYS_POWER     "/sys/power/state"

static xenus_status_info_t status;
static int status_valid;
static long long status_at;
static char status_error[160];

static long long now_ms(void)
{
    struct timespec ts;

    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (long long)ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
}

static int read_file(const char *path, char *buf, size_t size)
{
    FILE *f = fopen(path, "r");
    size_t n;

    if (!f)
        return -1;
    n = fread(buf, 1, size - 1, f);
    fclose(f);
    buf[n] = '\0';
    while (n > 0 && (buf[n - 1] == '\n' || buf[n - 1] == '\r'))
        buf[--n] = '\0';
    return (int)n;
}

/* ------------------------------------------------------------- parsers -- */

int status_parse_route(const char *text, char *iface, size_t iface_size)
{
    const char *line;

    if (!text || !iface || iface_size == 0)
        return 0;
    iface[0] = '\0';
    line = text;
    while (*line) {
        char name[64], dest[16], gateway[16];
        unsigned int flags = 0;

        if (sscanf(line, "%63s %15s %15s %x", name, dest, gateway,
                   &flags) == 4 &&
            strcmp(dest, "00000000") == 0 && (flags & 0x0001u)) {
            snprintf(iface, iface_size, "%s", name);
            return 1;
        }
        line = strchr(line, '\n');
        if (!line)
            break;
        line++;
    }
    return 0;
}

int status_parse_resolv(const char *text,
                        char dns[XENUS_STATUS_DNS_MAX][XENUS_STATUS_ADDR_MAX])
{
    int count = 0;
    const char *p = text;

    if (!text || !dns)
        return 0;
    while (*p && count < XENUS_STATUS_DNS_MAX) {
        const char *end = strchr(p, '\n');
        char line[160];
        size_t len = end ? (size_t)(end - p) : strlen(p);
        char *s;
        char *comment;

        if (len >= sizeof(line))
            len = sizeof(line) - 1;
        memcpy(line, p, len);
        line[len] = '\0';
        comment = strchr(line, '#');
        if (comment)
            *comment = '\0';
        s = line;
        while (isspace((unsigned char)*s))
            s++;
        if (strncmp(s, "nameserver", 10) == 0 &&
            isspace((unsigned char)s[10])) {
            char addr[XENUS_STATUS_ADDR_MAX];
            size_t i = 0;

            s += 10;
            while (isspace((unsigned char)*s))
                s++;
            while (*s && !isspace((unsigned char)*s) && i + 1 < sizeof(addr))
                addr[i++] = *s++;
            addr[i] = '\0';
            if (i > 0) {
                snprintf(dns[count], XENUS_STATUS_ADDR_MAX, "%s", addr);
                count++;
            }
        }
        if (!end)
            break;
        p = end + 1;
    }
    return count;
}

int status_parse_power_state(const char *text)
{
    char word[32];
    const char *p = text;

    if (!text)
        return 0;
    while (sscanf(p, "%31s", word) == 1) {
        if (strcmp(word, "mem") == 0)
            return 1;
        p += strlen(word);
        while (isspace((unsigned char)*p))
            p++;
    }
    return 0;
}

int status_parse_governor_list(const char *text, char list[][24], int max)
{
    int count = 0;
    const char *p = text;

    if (!text || !list || max <= 0)
        return 0;
    while (*p && count < max) {
        char word[24];
        int i = 0;

        while (isspace((unsigned char)*p))
            p++;
        if (!*p)
            break;
        while (*p && !isspace((unsigned char)*p) && i + 1 < (int)sizeof(word))
            word[i++] = *p++;
        word[i] = '\0';
        if (i > 0) {
            snprintf(list[count], sizeof(list[count]), "%s", word);
            count++;
        }
    }
    return count;
}

/* -------------------------------------------------------------- refresh -- */

static int iface_find(xenus_status_info_t *st, const char *name)
{
    int i;

    for (i = 0; i < st->iface_count; i++) {
        if (strcmp(st->ifaces[i].name, name) == 0)
            return i;
    }
    return -1;
}

static void scan_interfaces(xenus_status_info_t *st)
{
    struct ifaddrs *list = NULL, *ifa;

    st->iface_count = 0;
    st->up_count = 0;
    if (getifaddrs(&list) != 0)
        return;

    for (ifa = list; ifa; ifa = ifa->ifa_next) {
        int idx;

        if (!ifa->ifa_name || !(ifa->ifa_flags & IFF_UP) ||
            (ifa->ifa_flags & IFF_LOOPBACK))
            continue;
        idx = iface_find(st, ifa->ifa_name);
        if (idx < 0) {
            char path[128];

            if (st->iface_count >= XENUS_STATUS_IFACE_MAX)
                continue;
            idx = st->iface_count++;
            memset(&st->ifaces[idx], 0, sizeof(st->ifaces[idx]));
            snprintf(st->ifaces[idx].name, XENUS_STATUS_NAME_MAX, "%s",
                     ifa->ifa_name);
            snprintf(path, sizeof(path), "/sys/class/net/%s/wireless",
                     ifa->ifa_name);
            st->ifaces[idx].wireless = access(path, F_OK) == 0;
            snprintf(path, sizeof(path), "/sys/class/net/%s/address",
                     ifa->ifa_name);
            read_file(path, st->ifaces[idx].mac,
                      sizeof(st->ifaces[idx].mac));
            snprintf(path, sizeof(path), "/sys/class/net/%s/operstate",
                     ifa->ifa_name);
            if (read_file(path, st->ifaces[idx].state,
                          sizeof(st->ifaces[idx].state)) < 0)
                snprintf(st->ifaces[idx].state,
                         sizeof(st->ifaces[idx].state), "unknown");
            st->ifaces[idx].up =
                (ifa->ifa_flags & IFF_RUNNING) != 0 &&
                strcmp(st->ifaces[idx].state, "down") != 0;
            if (st->ifaces[idx].up)
                st->up_count++;
        }

        if (ifa->ifa_addr && st->ifaces[idx].address[0] == '\0') {
            char text[XENUS_STATUS_ADDR_MAX];

            text[0] = '\0';
            if (ifa->ifa_addr->sa_family == AF_INET) {
                struct sockaddr_in *sin =
                    (struct sockaddr_in *)ifa->ifa_addr;

                inet_ntop(AF_INET, &sin->sin_addr, text,
                          sizeof(text));
            } else if (ifa->ifa_addr->sa_family == AF_INET6) {
                struct sockaddr_in6 *sin6 =
                    (struct sockaddr_in6 *)ifa->ifa_addr;
                int current_linklocal =
                    strncmp(st->ifaces[idx].address, "fe80", 4) == 0;

                /* Prefer a global address over link-local. */
                if (IN6_IS_ADDR_LINKLOCAL(&sin6->sin6_addr) &&
                    st->ifaces[idx].address[0] && !current_linklocal)
                    continue;
                inet_ntop(AF_INET6, &sin6->sin6_addr, text,
                          sizeof(text));
            }
            if (text[0])
                snprintf(st->ifaces[idx].address,
                         XENUS_STATUS_ADDR_MAX, "%s", text);
        }
    }
    freeifaddrs(list);
}

static void scan_power(xenus_status_info_t *st)
{
    char text[256];
    char path[160];

    text[0] = '\0';
    if (read_file(SYS_POWER, text, sizeof(text)) > 0)
        st->suspend_available = status_parse_power_state(text);

    st->governor[0] = '\0';
    st->governor_count = 0;
    st->governor_writable = 0;
    /* policy0 is the conventional cluster; tolerate hosts without it. */
    if (read_file(SYS_GOV_DIR "/policy0/scaling_governor", text,
                  sizeof(text)) <= 0)
        return;
    snprintf(st->governor, sizeof(st->governor), "%s", text);
    if (read_file(SYS_GOV_DIR "/policy0/scaling_available_governors", text,
                  sizeof(text)) > 0)
        st->governor_count = status_parse_governor_list(
            text, st->governors, XENUS_STATUS_GOV_MAX);
    snprintf(path, sizeof(path),
             SYS_GOV_DIR "/policy0/scaling_governor");
    {
        int fd = open(path, O_WRONLY);

        if (fd >= 0) {
            close(fd);
            st->governor_writable = 1;
        }
    }
}

static void refresh(void)
{
    char text[4096];

    memset(&status, 0, sizeof(status));
    status.hw_valid =
        xenus_core_hardware(&status.hw, 0) == XENUS_CORE_OK;

    scan_interfaces(&status);

    if (read_file("/proc/net/route", text, sizeof(text)) > 0)
        status.default_route = status_parse_route(
            text, status.default_iface, sizeof(status.default_iface));

    if (read_file("/etc/resolv.conf", text, sizeof(text)) > 0)
        status.dns_count = status_parse_resolv(text, status.dns);

    scan_power(&status);

    status_at = now_ms();
    status_valid = 1;
}

void status_init(void)
{
    status_valid = 0;
    status_at = 0;
    status_error[0] = '\0';
    refresh();
}

void status_shutdown(void)
{
    status_valid = 0;
    status_at = 0;
}

void status_invalidate(void)
{
    status_valid = 0;
}

const xenus_status_info_t *status_snapshot(void)
{
    if (!status_valid || now_ms() - status_at >= STATUS_TTL_MS)
        refresh();
    return &status;
}

const char *status_last_error(void)
{
    return status_error;
}

int status_set_governor(const char *name)
{
    char path[160];
    int i, found = 0, fd;
    ssize_t n;

    if (!name || !*name) {
        snprintf(status_error, sizeof(status_error),
                 "no CPU governor selected");
        return -1;
    }
    refresh();
    for (i = 0; i < status.governor_count; i++) {
        if (strcmp(status.governors[i], name) == 0) {
            found = 1;
            break;
        }
    }
    if (!found) {
        snprintf(status_error, sizeof(status_error),
                 "%s is not an available CPU governor", name);
        return -1;
    }
    snprintf(path, sizeof(path), SYS_GOV_DIR "/policy0/scaling_governor");
    fd = open(path, O_WRONLY);
    if (fd < 0) {
        snprintf(status_error, sizeof(status_error),
                 "CPU governor is read-only: %s", strerror(errno));
        return -1;
    }
    n = write(fd, name, strlen(name));
    close(fd);
    if (n != (ssize_t)strlen(name)) {
        snprintf(status_error, sizeof(status_error),
                 "could not set CPU governor: %s", strerror(errno));
        return -1;
    }
    status_error[0] = '\0';
    status_invalidate();
    return 0;
}
