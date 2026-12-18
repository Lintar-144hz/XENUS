# XENUS CONTEXT BUNDLE
Target: `src/api/net.c`
Files collected: 7
Symbols discovered: 33

All collected files below contain their complete readable contents.
No intentional line truncation is applied.

## Discovered symbols
add_nameserver, addr_from_text, discover_nameservers, dns_next_id, dns_query_type, dns_send_tcp, dns_send_udp, make_socket, parse_nameservers_env, parse_nameservers_file, read_u16, recv_exact_fd, remaining_ms, send_all_fd, set_nonblock_cloexec, sockaddr_from_addr, wait_fd, write_u16, xenus_net_close, xenus_net_config_default, xenus_net_get_info, xenus_net_init, xenus_net_is_ready, xenus_net_recv, xenus_net_recvfrom, xenus_net_resolve, xenus_net_send, xenus_net_send_all, xenus_net_shutdown, xenus_net_tcp_connect, xenus_net_tcp_connect_addr, xenus_net_udp_open, xenus_net_udp_open_addr

---
## FILE: `src/api/net.c`

```c
#include <xenus/net.h>

#include "net_dns.h"

#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/types.h>
#include <time.h>
#include <unistd.h>

#define DNS_PORT 53
#define DNS_A 1
#define DNS_AAAA 28
#define DNS_CLASS_IN 1
#define DNS_RCODE_NXDOMAIN 3

static xenus_net_config_t g_cfg;
static int g_ready;
static unsigned int g_id_counter;

static long long now_ms(void)
{
    struct timespec ts;

    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0)
        return 0;
    return (long long)ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
}

static int remaining_ms(long long deadline)
{
    long long left = deadline - now_ms();

    if (left <= 0)
        return 0;
    if (left > 60000)
        left = 60000;
    return (int)left;
}

static int wait_fd(int fd, short events, int timeout_ms)
{
    struct pollfd pfd;
    int rc;

    pfd.fd = fd;
    pfd.events = events;
    pfd.revents = 0;
    do {
        rc = poll(&pfd, 1, timeout_ms);
    } while (rc < 0 && errno == EINTR);
    if (rc <= 0)
        return rc;
    if (pfd.revents & (POLLERR | POLLHUP | POLLNVAL))
        return 1;
    return 1;
}

static int set_nonblock_cloexec(int fd)
{
    int flags;

    flags = fcntl(fd, F_GETFL, 0);
    if (flags < 0 || fcntl(fd, F_SETFL, flags | O_NONBLOCK) < 0)
        return -1;
    flags = fcntl(fd, F_GETFD, 0);
    if (flags < 0 || fcntl(fd, F_SETFD, flags | FD_CLOEXEC) < 0)
        return -1;
    return 0;
}

static int make_socket(int family, int type)
{
    int fd;
    int one = 1;

    fd = socket(family, type, 0);
    if (fd < 0)
        return XENUS_NET_ERR_IO;
    if (set_nonblock_cloexec(fd) != 0) {
        close(fd);
        return XENUS_NET_ERR_IO;
    }
    (void)setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &one, sizeof(one));
    return fd;
}

static int sockaddr_from_addr(const xenus_net_addr_t *addr, uint16_t port,
                              struct sockaddr_storage *ss, socklen_t *len)
{
    memset(ss, 0, sizeof(*ss));
    if (addr->family == XENUS_NET_IPV4) {
        struct sockaddr_in *in = (struct sockaddr_in *)ss;

        in->sin_family = AF_INET;
        in->sin_port = htons(port);
        memcpy(&in->sin_addr, addr->bytes, 4);
        *len = sizeof(*in);
        return 0;
    }
    if (addr->family == XENUS_NET_IPV6) {
        struct sockaddr_in6 *in6 = (struct sockaddr_in6 *)ss;

        in6->sin6_family = AF_INET6;
        in6->sin6_port = htons(port);
        memcpy(&in6->sin6_addr, addr->bytes, 16);
        *len = sizeof(*in6);
        return 0;
    }
    return XENUS_NET_ERR_ARG;
}

static int addr_from_text(const char *text, xenus_net_addr_t *out)
{
    struct in_addr v4;
    struct in6_addr v6;

    if (text == NULL || out == NULL)
        return XENUS_NET_ERR_ARG;
    memset(out, 0, sizeof(*out));
    if (inet_pton(AF_INET, text, &v4) == 1) {
        out->family = XENUS_NET_IPV4;
        memcpy(out->bytes, &v4, 4);
        if (inet_ntop(AF_INET, &v4, out->text, sizeof(out->text)) == NULL)
            return XENUS_NET_ERR;
        return 0;
    }
    if (inet_pton(AF_INET6, text, &v6) == 1) {
        out->family = XENUS_NET_IPV6;
        memcpy(out->bytes, &v6, 16);
        if (inet_ntop(AF_INET6, &v6, out->text, sizeof(out->text)) == NULL)
            return XENUS_NET_ERR;
        return 0;
    }
    return XENUS_NET_ERR_RESOLVE;
}

static int add_nameserver(xenus_net_config_t *cfg, const char *text)
{
    xenus_net_addr_t addr;
    int i;

    if (cfg->nameserver_count >= XENUS_NET_NS_MAX)
        return 0;
    if (addr_from_text(text, &addr) != 0)
        return 0;
    for (i = 0; i < cfg->nameserver_count; i++) {
        if (strcmp(cfg->nameservers[i], addr.text) == 0)
            return 0;
    }
    snprintf(cfg->nameservers[cfg->nameserver_count],
             sizeof(cfg->nameservers[0]), "%s", addr.text);
    cfg->nameserver_count++;
    return 1;
}

static void parse_nameservers_file(xenus_net_config_t *cfg, const char *path)
{
    FILE *f;
    char line[256];

    f = fopen(path, "r");
    if (f == NULL)
        return;
    while (fgets(line, sizeof(line), f) != NULL) {
        char *p = line;
        char *end;
        char token[XENUS_NET_TEXT_MAX];

        while (*p == ' ' || *p == '\t')
            p++;
        if (strncmp(p, "nameserver", 10) != 0)
            continue;
        p += 10;
        if (*p != ' ' && *p != '\t')
            continue;
        while (*p == ' ' || *p == '\t')
            p++;
        end = p;
        while (*end != '\0' && *end != ' ' && *end != '\t' &&
               *end != '\n' && *end != '\r' && *end != '#')
            end++;
        if (end == p)
            continue;
        if ((size_t)(end - p) >= sizeof(token))
            continue;
        memcpy(token, p, (size_t)(end - p));
        token[end - p] = '\0';
        add_nameserver(cfg, token);
        if (cfg->nameserver_count >= XENUS_NET_NS_MAX)
            break;
    }
    fclose(f);
}

static void parse_nameservers_env(xenus_net_config_t *cfg)
{
    const char *env = getenv("XENUS_NET_DNS");
    char buf[XENUS_NET_NS_MAX * XENUS_NET_TEXT_MAX];
    char *save = NULL;
    char *tok;

    if (env == NULL || *env == '\0')
        return;
    snprintf(buf, sizeof(buf), "%s", env);
    tok = strtok_r(buf, ",; \t", &save);
    while (tok != NULL && cfg->nameserver_count < XENUS_NET_NS_MAX) {
        add_nameserver(cfg, tok);
        tok = strtok_r(NULL, ",; \t", &save);
    }
}

static void discover_nameservers(xenus_net_config_t *cfg)
{
    static const char *const paths[] = {
        "/etc/resolv.conf",
        "/run/systemd/resolve/resolv.conf",
        "/run/systemd/resolve/stub-resolv.conf",
        "/data/data/com.termux/files/usr/etc/resolv.conf"
    };
    size_t i;

    parse_nameservers_env(cfg);
    if (cfg->nameserver_count > 0)
        return;
    for (i = 0; i < sizeof(paths) / sizeof(paths[0]); i++) {
        parse_nameservers_file(cfg, paths[i]);
        if (cfg->nameserver_count > 0)
            return;
    }
}

void xenus_net_config_default(xenus_net_config_t *out)
{
    if (out == NULL)
        return;
    memset(out, 0, sizeof(*out));
    out->timeout_ms = XENUS_NET_TIMEOUT_DEFAULT_MS;
    out->retries = 1;
    discover_nameservers(out);
}

int xenus_net_init(const xenus_net_config_t *cfg)
{
    xenus_net_config_t next;
    int i;

    xenus_net_config_default(&next);
    if (cfg != NULL) {
        next.timeout_ms = cfg->timeout_ms > 0 ? cfg->timeout_ms
                                               : XENUS_NET_TIMEOUT_DEFAULT_MS;
        next.retries = cfg->retries > 0 ? cfg->retries : 1;
        if (next.retries > 5)
            next.retries = 5;
        if (cfg->nameserver_count > 0) {
            next.nameserver_count = 0;
            memset(next.nameservers, 0, sizeof(next.nameservers));
            for (i = 0; i < cfg->nameserver_count &&
                        i < XENUS_NET_NS_MAX; i++)
                add_nameserver(&next, cfg->nameservers[i]);
        }
    }
    g_cfg = next;
    g_ready = 1;
    return XENUS_NET_OK;
}

void xenus_net_shutdown(void)
{
    memset(&g_cfg, 0, sizeof(g_cfg));
    g_ready = 0;
}

int xenus_net_is_ready(void)
{
    return g_ready;
}

const xenus_net_config_t *xenus_net_config(void)
{
    return g_ready ? &g_cfg : NULL;
}

int xenus_net_get_info(xenus_net_info_t *out)
{
    int fd;

    if (out == NULL)
        return XENUS_NET_ERR_ARG;
    if (!g_ready)
        xenus_net_init(NULL);
    memset(out, 0, sizeof(*out));
    out->nameserver_count = g_cfg.nameserver_count;
    memcpy(out->nameservers, g_cfg.nameservers, sizeof(out->nameservers));
    fd = socket(AF_INET, SOCK_DGRAM, 0);
    if (fd >= 0) {
        out->socket_ok = 1;
        close(fd);
    }
    out->available = out->socket_ok && out->nameserver_count > 0;
    return XENUS_NET_OK;
}

static uint16_t read_u16(const unsigned char *p)
{
    return (uint16_t)(((uint16_t)p[0] << 8) | p[1]);
}

static void write_u16(unsigned char *p, uint16_t v)
{
    p[0] = (unsigned char)(v >> 8);
    p[1] = (unsigned char)(v & 0xff);
}

static uint16_t dns_next_id(void)
{
    unsigned char buf[2];
    int fd;
    ssize_t n;
    struct timespec ts;

    fd = open("/dev/urandom", O_RDONLY);
    if (fd >= 0) {
        n = read(fd, buf, sizeof(buf));
        close(fd);
        if (n == (ssize_t)sizeof(buf))
            return read_u16(buf);
    }
    clock_gettime(CLOCK_MONOTONIC, &ts);
    g_id_counter++;
    return (uint16_t)((unsigned int)ts.tv_nsec ^
                      ((unsigned int)ts.tv_sec << 7) ^
                      ((unsigned int)getpid() << 3) ^ g_id_counter);
}

static int dns_send_udp(const xenus_net_addr_t *ns, const unsigned char *query,
                        size_t query_len, unsigned char *response,
                        size_t response_cap, int timeout_ms)
{
    struct sockaddr_storage ss;
    socklen_t ss_len;
    long long deadline = now_ms() + timeout_ms;
    int fd;
    int rc;
    int saved = XENUS_NET_ERR_RESOLVE;
    ssize_t n;

    if (sockaddr_from_addr(ns, DNS_PORT, &ss, &ss_len) != 0)
        return XENUS_NET_ERR_ARG;
    fd = make_socket(ns->family == XENUS_NET_IPV6 ? AF_INET6 : AF_INET,
                     SOCK_DGRAM);
    if (fd < 0)
        return fd;
    rc = connect(fd, (struct sockaddr *)&ss, ss_len);
    if (rc != 0 && errno != EINPROGRESS) {
        close(fd);
        return XENUS_NET_ERR_IO;
    }
    rc = wait_fd(fd, POLLOUT, remaining_ms(deadline));
    if (rc == 0) {
        close(fd);
        return XENUS_NET_ERR_TIMEOUT;
    }
    do {
        n = send(fd, query, query_len, 0);
    } while (n < 0 && errno == EINTR);
    if (n < 0) {
        saved = errno == EAGAIN ? XENUS_NET_ERR_TIMEOUT : XENUS_NET_ERR_IO;
        close(fd);
        return saved;
    }
    for (;;) {
        rc = wait_fd(fd, POLLIN, remaining_ms(deadline));
        if (rc == 0) {
            close(fd);
            return XENUS_NET_ERR_TIMEOUT;
        }
        do {
            n = recv(fd, response, response_cap, 0);
        } while (n < 0 && errno == EINTR);
        if (n >= 0) {
            close(fd);
            return (int)n;
        }
        if (errno != EAGAIN && errno != EWOULDBLOCK) {
            close(fd);
            return XENUS_NET_ERR_IO;
        }
        if (remaining_ms(deadline) == 0) {
            close(fd);
            return XENUS_NET_ERR_TIMEOUT;
        }
    }
}

static int send_all_fd(int fd, const void *data, size_t len, int timeout_ms)
{
    const unsigned char *p = data;
    size_t done = 0;
    long long deadline = now_ms() + timeout_ms;

    while (done < len) {
        ssize_t n;
        int rc;

        rc = wait_fd(fd, POLLOUT, remaining_ms(deadline));
        if (rc == 0)
            return XENUS_NET_ERR_TIMEOUT;
#ifdef MSG_NOSIGNAL
        n = send(fd, p + done, len - done, MSG_NOSIGNAL);
#else
        n = send(fd, p + done, len - done, 0);
#endif
        if (n > 0) {
            done += (size_t)n;
            continue;
        }
        if (n < 0 && errno == EINTR)
            continue;
        if (n < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) {
            if (remaining_ms(deadline) == 0)
                return XENUS_NET_ERR_TIMEOUT;
            continue;
        }
        return XENUS_NET_ERR_IO;
    }
    return (int)done;
}

static int recv_exact_fd(int fd, void *data, size_t len, int timeout_ms)
{
    unsigned char *p = data;
    size_t done = 0;
    long long deadline = now_ms() + timeout_ms;

    while (done < len) {
        ssize_t n;
        int rc;

        rc = wait_fd(fd, POLLIN, remaining_ms(deadline));
        if (rc == 0)
            return XENUS_NET_ERR_TIMEOUT;
        n = recv(fd, p + done, len - done, 0);
        if (n > 0) {
            done += (size_t)n;
            continue;
        }
        if (n == 0)
            return XENUS_NET_ERR_IO;
        if (errno == EINTR)
            continue;
        if (errno == EAGAIN || errno == EWOULDBLOCK) {
            if (remaining_ms(deadline) == 0)
                return XENUS_NET_ERR_TIMEOUT;
            continue;
        }
        return XENUS_NET_ERR_IO;
    }
    return (int)done;
}

static int dns_send_tcp(const xenus_net_addr_t *ns, const unsigned char *query,
                        size_t query_len, unsigned char *response,
                        size_t response_cap, int timeout_ms)
{
    unsigned char prefix[2];
    unsigned char *wire;
    size_t wire_len = query_len + 2;
    int fd;
    int rc;
    int result;

    if (wire_len > 65535)
        return XENUS_NET_ERR_ARG;
    wire = malloc(wire_len);
    if (wire == NULL)
        return XENUS_NET_ERR_NOMEM;
    write_u16(prefix, (uint16_t)query_len);
    memcpy(wire, prefix, 2);
    memcpy(wire + 2, query, query_len);
    fd = xenus_net_tcp_connect_addr(ns, DNS_PORT, timeout_ms);
    if (fd < 0) {
        free(wire);
        return fd;
    }
    rc = send_all_fd(fd, wire, wire_len, timeout_ms);
    free(wire);
    if (rc < 0) {
        xenus_net_close(fd);
        return rc;
    }
    rc = recv_exact_fd(fd, prefix, 2, timeout_ms);
    if (rc < 0) {
        xenus_net_close(fd);
        return rc;
    }
    {
        size_t n = read_u16(prefix);

        if (n == 0 || n > response_cap) {
            xenus_net_close(fd);
            return XENUS_NET_ERR_IO;
        }
        result = recv_exact_fd(fd, response, n, timeout_ms);
    }
    xenus_net_close(fd);
    return result < 0 ? result : (int)read_u16(prefix);
}

static int dns_query_type(const char *host, uint16_t type, int timeout_ms,
                          xenus_net_addr_t *out, size_t out_capacity)
{
    unsigned char query[512];
    unsigned char response[2048];
    size_t query_len = 0;
    uint16_t query_id = 0;
    int rc;
    int attempt;
    int i;

    query_id = dns_next_id();
    rc = xenus_dns_build_query(host, type, query_id, query, sizeof(query),
                               &query_len);
    if (rc != 0)
        return rc;
    for (i = 0; i < g_cfg.nameserver_count; i++) {
        xenus_net_addr_t ns;
        int truncated = 0;

        if (addr_from_text(g_cfg.nameservers[i], &ns) != 0)
            continue;
        for (attempt = 0; attempt < g_cfg.retries; attempt++) {
            int n = dns_send_udp(&ns, query, query_len, response,
                                 sizeof(response), timeout_ms);

            if (n > 0) {
                int count = xenus_dns_parse_response(response, (size_t)n, query_id,
                                               out, out_capacity, &truncated);

                if (truncated) {
                    n = dns_send_tcp(&ns, query, query_len, response,
                                     sizeof(response), timeout_ms);
                    if (n > 0)
                        count = xenus_dns_parse_response(response, (size_t)n,
                                                   query_id, out,
                                                   out_capacity, NULL);
                }
                if (count > 0)
                    return count;
                if (count < 0)
                    continue;
                if (!truncated)
                    break;
            } else if (n == XENUS_NET_ERR_TIMEOUT) {
                continue;
            } else {
                break;
            }
        }
    }
    return 0;
}

int xenus_net_resolve(const char *host, xenus_net_addr_t *out,
                     size_t out_capacity, int timeout_ms)
{
    xenus_net_addr_t numeric;
    int count;

    if (host == NULL || out == NULL || out_capacity == 0)
        return XENUS_NET_ERR_ARG;
    if (addr_from_text(host, &numeric) == 0) {
        out[0] = numeric;
        return 1;
    }
    if (!g_ready)
        xenus_net_init(NULL);
    if (g_cfg.nameserver_count == 0)
        return XENUS_NET_ERR_RESOLVE;
    if (timeout_ms <= 0)
        timeout_ms = g_cfg.timeout_ms;
    if (timeout_ms <= 0)
        timeout_ms = XENUS_NET_TIMEOUT_DEFAULT_MS;
    memset(out, 0, out_capacity * sizeof(out[0]));
    count = dns_query_type(host, DNS_A, timeout_ms, out, out_capacity);
    if (count > 0)
        return count;
    count = dns_query_type(host, DNS_AAAA, timeout_ms, out, out_capacity);
    if (count > 0)
        return count;
    return XENUS_NET_ERR_RESOLVE;
}

int xenus_net_tcp_connect_addr(const xenus_net_addr_t *addr, uint16_t port,
                              int timeout_ms)
{
    struct sockaddr_storage ss;
    socklen_t ss_len;
    long long deadline;
    int fd;
    int rc;
    int err = 0;
    socklen_t err_len = sizeof(err);

    if (addr == NULL)
        return XENUS_NET_ERR_ARG;
    if (timeout_ms <= 0)
        timeout_ms = XENUS_NET_TIMEOUT_DEFAULT_MS;
    deadline = now_ms() + timeout_ms;
    if (sockaddr_from_addr(addr, port, &ss, &ss_len) != 0)
        return XENUS_NET_ERR_ARG;
    fd = make_socket(addr->family == XENUS_NET_IPV6 ? AF_INET6 : AF_INET,
                     SOCK_STREAM);
    if (fd < 0)
        return fd;
    rc = connect(fd, (struct sockaddr *)&ss, ss_len);
    if (rc != 0 && errno != EINPROGRESS && errno != EINTR) {
        close(fd);
        return XENUS_NET_ERR_CONNECT;
    }
    if (rc != 0) {
        rc = wait_fd(fd, POLLOUT, remaining_ms(deadline));
        if (rc == 0) {
            close(fd);
            return XENUS_NET_ERR_TIMEOUT;
        }
        if (getsockopt(fd, SOL_SOCKET, SO_ERROR, &err, &err_len) != 0 ||
            err != 0) {
            close(fd);
            return XENUS_NET_ERR_CONNECT;
        }
    }
    return fd;
}

int xenus_net_tcp_connect(const char *host, uint16_t port, int timeout_ms)
{
    xenus_net_addr_t addrs[XENUS_NET_ADDR_MAX];
    long long deadline;
    int count;
    int i;
    int last = XENUS_NET_ERR_CONNECT;

    if (host == NULL)
        return XENUS_NET_ERR_ARG;
    if (timeout_ms <= 0)
        timeout_ms = XENUS_NET_TIMEOUT_DEFAULT_MS;
    count = xenus_net_resolve(host, addrs, XENUS_NET_ADDR_MAX, timeout_ms);
    if (count < 0)
        return count;
    deadline = now_ms() + timeout_ms;
    for (i = 0; i < count; i++) {
        int left = remaining_ms(deadline);
        int fd;

        if (left == 0)
            return XENUS_NET_ERR_TIMEOUT;
        fd = xenus_net_tcp_connect_addr(&addrs[i], port, left);
        if (fd >= 0)
            return fd;
        last = fd;
    }
    return last;
}

int xenus_net_udp_open_addr(const xenus_net_addr_t *addr, uint16_t port,
                           int timeout_ms)
{
    struct sockaddr_storage ss;
    socklen_t ss_len;
    int fd;

    (void)timeout_ms;
    if (addr == NULL || sockaddr_from_addr(addr, port, &ss, &ss_len) != 0)
        return XENUS_NET_ERR_ARG;
    fd = make_socket(addr->family == XENUS_NET_IPV6 ? AF_INET6 : AF_INET,
                     SOCK_DGRAM);
    if (fd < 0)
        return fd;
    if (connect(fd, (struct sockaddr *)&ss, ss_len) != 0) {
        close(fd);
        return XENUS_NET_ERR_CONNECT;
    }
    return fd;
}

int xenus_net_udp_open(const char *host, uint16_t port, int timeout_ms)
{
    xenus_net_addr_t addrs[XENUS_NET_ADDR_MAX];
    int count;
    int i;

    if (host == NULL)
        return XENUS_NET_ERR_ARG;
    if (timeout_ms <= 0)
        timeout_ms = XENUS_NET_TIMEOUT_DEFAULT_MS;
    count = xenus_net_resolve(host, addrs, XENUS_NET_ADDR_MAX, timeout_ms);
    if (count < 0)
        return count;
    for (i = 0; i < count; i++) {
        int fd = xenus_net_udp_open_addr(&addrs[i], port, timeout_ms);

        if (fd >= 0)
            return fd;
    }
    return XENUS_NET_ERR_CONNECT;
}

int xenus_net_send(int fd, const void *data, size_t len, int timeout_ms)
{
    const unsigned char *p = data;
    size_t done = 0;
    long long deadline;

    if (fd < 0 || (data == NULL && len > 0))
        return XENUS_NET_ERR_ARG;
    if (timeout_ms <= 0)
        timeout_ms = XENUS_NET_TIMEOUT_DEFAULT_MS;
    deadline = now_ms() + timeout_ms;
    while (done < len) {
        ssize_t n;
        int rc;

        rc = wait_fd(fd, POLLOUT, remaining_ms(deadline));
        if (rc == 0)
            return XENUS_NET_ERR_TIMEOUT;
#ifdef MSG_NOSIGNAL
        n = send(fd, p + done, len - done, MSG_NOSIGNAL);
#else
        n = send(fd, p + done, len - done, 0);
#endif
        if (n > 0)
            return (int)(done + (size_t)n);
        if (n < 0 && errno == EINTR)
            continue;
        if (n < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) {
            if (remaining_ms(deadline) == 0)
                return XENUS_NET_ERR_TIMEOUT;
            continue;
        }
        return XENUS_NET_ERR_IO;
    }
    return (int)done;
}

int xenus_net_send_all(int fd, const void *data, size_t len, int timeout_ms)
{
    if (fd < 0 || (data == NULL && len > 0))
        return XENUS_NET_ERR_ARG;
    if (timeout_ms <= 0)
        timeout_ms = XENUS_NET_TIMEOUT_DEFAULT_MS;
    return send_all_fd(fd, data, len, timeout_ms);
}

int xenus_net_recv(int fd, void *data, size_t len, int timeout_ms)
{
    long long deadline;

    if (fd < 0 || data == NULL)
        return XENUS_NET_ERR_ARG;
    if (timeout_ms <= 0)
        timeout_ms = XENUS_NET_TIMEOUT_DEFAULT_MS;
    deadline = now_ms() + timeout_ms;
    for (;;) {
        ssize_t n;
        int rc = wait_fd(fd, POLLIN, remaining_ms(deadline));

        if (rc == 0)
            return XENUS_NET_ERR_TIMEOUT;
        n = recv(fd, data, len, 0);
        if (n >= 0)
            return (int)n;
        if (errno == EINTR)
            continue;
        if (errno == EAGAIN || errno == EWOULDBLOCK) {
            if (remaining_ms(deadline) == 0)
                return XENUS_NET_ERR_TIMEOUT;
            continue;
        }
        return XENUS_NET_ERR_IO;
    }
}

int xenus_net_recvfrom(int fd, void *data, size_t len, int timeout_ms,
                      xenus_net_addr_t *from, uint16_t *from_port)
{
    long long deadline;

    if (fd < 0 || data == NULL)
        return XENUS_NET_ERR_ARG;
    if (timeout_ms <= 0)
        timeout_ms = XENUS_NET_TIMEOUT_DEFAULT_MS;
    deadline = now_ms() + timeout_ms;
    for (;;) {
        struct sockaddr_storage ss;
        socklen_t ss_len = sizeof(ss);
        ssize_t n;
        int rc = wait_fd(fd, POLLIN, remaining_ms(deadline));

        if (rc == 0)
            return XENUS_NET_ERR_TIMEOUT;
        n = recvfrom(fd, data, len, 0, (struct sockaddr *)&ss, &ss_len);
        if (n >= 0) {
            if (from != NULL)
                memset(from, 0, sizeof(*from));
            if (from != NULL && ss.ss_family == AF_INET) {
                struct sockaddr_in *in = (struct sockaddr_in *)&ss;

                from->family = XENUS_NET_IPV4;
                memcpy(from->bytes, &in->sin_addr, 4);
                (void)inet_ntop(AF_INET, &in->sin_addr, from->text,
                                sizeof(from->text));
            } else if (from != NULL && ss.ss_family == AF_INET6) {
                struct sockaddr_in6 *in6 = (struct sockaddr_in6 *)&ss;

                from->family = XENUS_NET_IPV6;
                memcpy(from->bytes, &in6->sin6_addr, 16);
                (void)inet_ntop(AF_INET6, &in6->sin6_addr, from->text,
                                sizeof(from->text));
            }
            if (from_port != NULL) {
                if (ss.ss_family == AF_INET)
                    *from_port = ntohs(((struct sockaddr_in *)&ss)->sin_port);
                else if (ss.ss_family == AF_INET6)
                    *from_port = ntohs(((struct sockaddr_in6 *)&ss)->sin6_port);
            }
            return (int)n;
        }
        if (errno == EINTR)
            continue;
        if (errno == EAGAIN || errno == EWOULDBLOCK) {
            if (remaining_ms(deadline) == 0)
                return XENUS_NET_ERR_TIMEOUT;
            continue;
        }
        return XENUS_NET_ERR_IO;
    }
}

int xenus_net_close(int fd)
{
    if (fd < 0)
        return XENUS_NET_ERR_ARG;
    if (close(fd) != 0)
        return XENUS_NET_ERR_IO;
    return XENUS_NET_OK;
}

const char *xenus_net_strerror(int status)
{
    switch (status) {
    case XENUS_NET_OK:
        return "success";
    case XENUS_NET_ERR:
        return "network error";
    case XENUS_NET_ERR_ARG:
        return "invalid argument";
    case XENUS_NET_ERR_STATE:
        return "invalid state";
    case XENUS_NET_ERR_TIMEOUT:
        return "connection timed out";
    case XENUS_NET_ERR_RESOLVE:
        return "name resolution failed";
    case XENUS_NET_ERR_CONNECT:
        return "connection failed";
    case XENUS_NET_ERR_IO:
        return "socket i/o error";
    case XENUS_NET_ERR_NOMEM:
        return "out of memory";
    default:
        return "unknown network error";
    }
}

```

---
## FILE: `include/xenus/net.h`

```h
#ifndef XENUS_APP_NET_H
#define XENUS_APP_NET_H

#include <xenus/common.h>

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define XENUS_NET_HOST_MAX 255
#define XENUS_NET_NS_MAX 4
#define XENUS_NET_ADDR_MAX 8
#define XENUS_NET_TEXT_MAX 64
#define XENUS_NET_TIMEOUT_DEFAULT_MS 5000

typedef enum {
    XENUS_NET_IPV4 = 4,
    XENUS_NET_IPV6 = 6
} xenus_net_family_t;

typedef struct {
    xenus_net_family_t family;
    unsigned char bytes[16];
    char text[XENUS_NET_TEXT_MAX];
} xenus_net_addr_t;

typedef struct {
    int timeout_ms;
    int retries;
    int nameserver_count;
    char nameservers[XENUS_NET_NS_MAX][XENUS_NET_TEXT_MAX];
} xenus_net_config_t;

typedef struct {
    int available;
    int socket_ok;
    int nameserver_count;
    char nameservers[XENUS_NET_NS_MAX][XENUS_NET_TEXT_MAX];
} xenus_net_info_t;

enum {
    XENUS_NET_OK = 0,
    XENUS_NET_ERR = -20,
    XENUS_NET_ERR_ARG = -21,
    XENUS_NET_ERR_STATE = -22,
    XENUS_NET_ERR_TIMEOUT = -23,
    XENUS_NET_ERR_RESOLVE = -24,
    XENUS_NET_ERR_CONNECT = -25,
    XENUS_NET_ERR_IO = -26,
    XENUS_NET_ERR_NOMEM = -27
};

void xenus_net_config_default(xenus_net_config_t *out);
int xenus_net_init(const xenus_net_config_t *cfg);
void xenus_net_shutdown(void);
int xenus_net_is_ready(void);
const xenus_net_config_t *xenus_net_config(void);
int xenus_net_get_info(xenus_net_info_t *out);

int xenus_net_resolve(const char *host, xenus_net_addr_t *out,
                     size_t out_capacity, int timeout_ms);
int xenus_net_tcp_connect(const char *host, uint16_t port, int timeout_ms);
int xenus_net_tcp_connect_addr(const xenus_net_addr_t *addr, uint16_t port,
                              int timeout_ms);
int xenus_net_udp_open(const char *host, uint16_t port, int timeout_ms);
int xenus_net_udp_open_addr(const xenus_net_addr_t *addr, uint16_t port,
                           int timeout_ms);
int xenus_net_send(int fd, const void *data, size_t len, int timeout_ms);
int xenus_net_send_all(int fd, const void *data, size_t len, int timeout_ms);
int xenus_net_recv(int fd, void *data, size_t len, int timeout_ms);
int xenus_net_recvfrom(int fd, void *data, size_t len, int timeout_ms,
                      xenus_net_addr_t *from, uint16_t *from_port);
int xenus_net_close(int fd);
const char *xenus_net_strerror(int status);

#ifdef __cplusplus
}
#endif

#endif

```

---
## FILE: `rust/ucore/src/dns.rs`

```rs
//! DNS wire-format codec (query builder + response parser) for `src/api/net.c`.
//!
//! Only the hostile-input parsing layer lives here: the C side keeps socket
//! I/O, timeouts and nameserver configuration.  The parser walks untrusted
//! packets with slice bounds checks, never allocates and never copies the
//! packet, so a malformed response can only produce an error code.
//!
//! Kept in the same static library as the rest of the Rust runtime so the C
//! build links one Rust artifact and no extra build plumbing.

use core::ffi::{c_char, c_int};


const DNS_A: u16 = 1;
const DNS_AAAA: u16 = 28;
const DNS_CLASS_IN: u16 = 1;
const DNS_RCODE_NXDOMAIN: u16 = 3;

const ERR_ARG: c_int = -21;
const ERR_RESOLVE: c_int = -24;

const HOST_MAX: usize = 255;
const TEXT_MAX: usize = 64;

/// Mirrors `xenus_net_addr_t` from `include/xenus/net.h` (int + 16 bytes + 64
/// chars, align 4).  Layout is asserted in the C equivalence test.
#[repr(C)]
pub struct NetAddr {
    pub family: c_int,
    pub bytes: [u8; 16],
    pub text: [c_char; TEXT_MAX],
}

fn read_u16(p: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([p[at], p[at + 1]])
}

fn write_u16(p: &mut [u8], at: usize, v: u16) {
    p[at] = (v >> 8) as u8;
    p[at + 1] = (v & 0xff) as u8;
}

/// Append the dotted-quad form of `b` into `out`.  Returns the count written,
/// always 4..=15 for IPv4 so the caller can never overflow the 64-byte buffer.
fn format_v4(b: &[u8; 4], out: &mut [u8]) -> usize {
    let mut n = 0usize;
    for (i, octet) in b.iter().enumerate() {
        if i > 0 {
            out[n] = b'.';
            n += 1;
        }
        let v = *octet;
        if v >= 100 {
            out[n] = b'0' + v / 100;
            out[n + 1] = b'0' + (v / 10) % 10;
            out[n + 2] = b'0' + v % 10;
            n += 3;
        } else if v >= 10 {
            out[n] = b'0' + v / 10;
            out[n + 1] = b'0' + v % 10;
            n += 2;
        } else {
            out[n] = b'0' + v;
            n += 1;
        }
    }
    n
}

fn hex_digit(v: u8) -> u8 {
    if v < 10 {
        b'0' + v
    } else {
        b'a' + (v - 10)
    }
}

/// RFC 5952 rendering, identical to glibc `inet_ntop(AF_INET6)`.
fn format_v6(b: &[u8; 16], out: &mut [u8]) -> usize {
    let mut groups = [0u16; 8];
    for i in 0..8 {
        groups[i] = ((b[i * 2] as u16) << 8) | b[i * 2 + 1] as u16;
    }

    // Longest run of zero groups, first wins on ties, only runs >= 2 compress.
    let mut best_start = 0usize;
    let mut best_len = 0usize;
    let mut i = 0usize;
    while i < 8 {
        if groups[i] == 0 {
            let start = i;
            while i < 8 && groups[i] == 0 {
                i += 1;
            }
            let len = i - start;
            if len > best_len {
                best_len = len;
                best_start = start;
            }
        } else {
            i += 1;
        }
    }
    if best_len < 2 {
        best_len = 0;
    }

    let mut n = 0usize;
    let mut g = 0usize;
    while g < 8 {
        if best_len != 0 && g == best_start {
            out[n] = b':';
            out[n + 1] = b':';
            n += 2;
            g += best_len;
            continue;
        }
        if g > 0 && !(best_len != 0 && g == best_start + best_len) {
            out[n] = b':';
            n += 1;
        }
        let v = groups[g];
        let mut started = false;
        if v >= 0x1000 {
            out[n] = hex_digit((v >> 12) as u8);
            n += 1;
            started = true;
        }
        if started || v >= 0x100 {
            out[n] = hex_digit(((v >> 8) & 0xf) as u8);
            n += 1;
            started = true;
        }
        if started || v >= 0x10 {
            out[n] = hex_digit(((v >> 4) & 0xf) as u8);
            n += 1;
        }
        out[n] = hex_digit((v & 0xf) as u8);
        n += 1;
        g += 1;
    }
    n
}

/// Write a NUL-terminated text form into the trailing array of `NetAddr`.
/// Returns the number of non-NUL bytes written (never 0 for a valid length).
fn write_text(addr: &mut NetAddr, text: &[u8]) -> usize {
    let n = text.len().min(TEXT_MAX - 1);
    for (dst, src) in addr.text.iter_mut().zip(text.iter()).take(n) {
        *dst = *src as c_char;
    }
    addr.text[n] = 0;
    for dst in addr.text.iter_mut().skip(n + 1) {
        *dst = 0;
    }
    n
}

/// Build a DNS query for `host`.  `id` comes from the caller so the entropy
/// source stays in one place (C reads /dev/urandom).
///
/// # Safety
/// `host` must be NUL-terminated; `buf` must be valid for `cap` bytes;
/// `out_len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn xenus_dns_build_query(
    host: *const c_char,
    qtype: u16,
    id: u16,
    buf: *mut u8,
    cap: usize,
    out_len: *mut usize,
) -> c_int {
    if host.is_null() || buf.is_null() || out_len.is_null() {
        return ERR_ARG;
    }

    let mut len = 0usize;
    while len < HOST_MAX + 1 {
        if *host.add(len) == 0 {
            break;
        }
        len += 1;
    }
    if len == 0 || len > HOST_MAX {
        return ERR_ARG;
    }

    let host = core::slice::from_raw_parts(host as *const u8, len);
    let mut len = len;
    if host[len - 1] == b'.' {
        len -= 1;
    }
    if len == 0 {
        return ERR_ARG;
    }
    let name = &host[..len];

    if cap < 12 + len + 6 {
        return ERR_ARG;
    }

    let out = core::slice::from_raw_parts_mut(buf, cap);
    for b in out.iter_mut() {
        *b = 0;
    }
    write_u16(out, 0, id);
    write_u16(out, 2, 0x0100);
    write_u16(out, 4, 1);

    let mut pos = 12usize;
    for label in name.split(|b| *b == b'.') {
        if label.is_empty() || label.len() > 63 {
            return ERR_ARG;
        }
        if pos + 1 + label.len() >= cap {
            return ERR_ARG;
        }
        out[pos] = label.len() as u8;
        pos += 1;
        out[pos..pos + label.len()].copy_from_slice(label);
        pos += label.len();
    }
    out[pos] = 0;
    pos += 1;
    if pos + 4 > cap {
        return ERR_ARG;
    }
    write_u16(out, pos, qtype);
    pos += 2;
    write_u16(out, pos, DNS_CLASS_IN);
    pos += 2;

    *out_len = pos;
    0
}

/// Skip a (possibly compressed) DNS name.  Returns the offset after it.
fn skip_name(p: &[u8], mut i: usize) -> Option<usize> {
    let mut labels = 0u32;
    while i < p.len() {
        let c = p[i];
        if (c & 0xc0) == 0xc0 {
            if i + 1 >= p.len() {
                return None;
            }
            return Some(i + 2);
        }
        if (c & 0xc0) != 0 {
            return None;
        }
        if c == 0 {
            return Some(i + 1);
        }
        if i + 1 + c as usize > p.len() {
            return None;
        }
        i += 1 + c as usize;
        labels += 1;
        if labels > 128 {
            return None;
        }
    }
    None
}

/// Parse a DNS response into `out`.  Returns the address count, or an error.
/// A truncated reply reports `*truncated = 1` and returns 0 so the C side can
/// retry over TCP.
///
/// # Safety
/// `p` must be valid for `len` bytes; `out` for `out_capacity` entries.
#[no_mangle]
pub unsafe extern "C" fn xenus_dns_parse_response(
    p: *const u8,
    len: usize,
    want_id: u16,
    out: *mut NetAddr,
    out_capacity: usize,
    truncated: *mut c_int,
) -> c_int {
    if !truncated.is_null() {
        *truncated = 0;
    }
    if p.is_null() || len < 12 || out.is_null() || out_capacity == 0 {
        return ERR_RESOLVE;
    }
    let p = core::slice::from_raw_parts(p, len);

    if read_u16(p, 0) != want_id {
        return ERR_RESOLVE;
    }
    let flags = read_u16(p, 2);
    if flags & 0x8000 == 0 {
        return ERR_RESOLVE;
    }
    if flags & 0x0200 != 0 {
        if !truncated.is_null() {
            *truncated = 1;
        }
        return 0;
    }
    let rcode = flags & 0x000f;
    if rcode == DNS_RCODE_NXDOMAIN {
        return 0;
    }
    if rcode != 0 {
        return ERR_RESOLVE;
    }

    let qd = read_u16(p, 4);
    let an = read_u16(p, 6);
    let mut pos = 12usize;
    for _ in 0..qd {
        pos = match skip_name(p, pos) {
            Some(v) => v,
            None => return ERR_RESOLVE,
        };
        if pos + 4 > len {
            return ERR_RESOLVE;
        }
        pos += 4;
    }

    let out = core::slice::from_raw_parts_mut(out, out_capacity);
    let mut count = 0usize;
    for _ in 0..an {
        pos = match skip_name(p, pos) {
            Some(v) => v,
            None => return ERR_RESOLVE,
        };
        if pos + 10 > len {
            return ERR_RESOLVE;
        }
        let qtype = read_u16(p, pos);
        let class_id = read_u16(p, pos + 2);
        let rdlen = read_u16(p, pos + 8) as usize;
        pos += 10;
        if pos + rdlen > len {
            return ERR_RESOLVE;
        }
        if class_id == DNS_CLASS_IN && count < out_capacity {
            let slot = &mut out[count];
            let mut text = [0u8; TEXT_MAX];
            let text_len = if qtype == DNS_A && rdlen == 4 {
                let mut bytes = [0u8; 16];
                bytes[..4].copy_from_slice(&p[pos..pos + 4]);
                slot.family = 4;
                slot.bytes = bytes;
                format_v4(&[bytes[0], bytes[1], bytes[2], bytes[3]], &mut text)
            } else if qtype == DNS_AAAA && rdlen == 16 {
                let mut bytes = [0u8; 16];
                bytes.copy_from_slice(&p[pos..pos + 16]);
                slot.family = 6;
                slot.bytes = bytes;
                format_v6(&bytes, &mut text)
            } else {
                0
            };
            if text_len > 0 {
                write_text(slot, &text[..text_len]);
                count += 1;
            }
        }
        pos += rdlen;
    }
    count as c_int
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipv4_text() {
        let mut t = [0u8; TEXT_MAX];
        let n = format_v4(&[127, 0, 0, 1], &mut t);
        assert_eq!(&t[..n], b"127.0.0.1");
        let n = format_v4(&[255, 100, 10, 0], &mut t);
        assert_eq!(&t[..n], b"255.100.10.0");
    }

    #[test]
    fn ipv6_text_matches_inet_ntop() {
        let cases: [([u8; 16], &[u8]); 5] = [
            ([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1], b"::1"),
            ([0x20, 0x01, 0x0d, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1], b"2001:db8::1"),
            ([0xfe, 0x80, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8], b"fe80::102:304:506:708"),
            ([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff, 1, 2, 3, 4], b"::ffff:102:304"),
            ([0x20, 0x01, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1], b"2001:0:1::1"),
        ];
        for (bytes, want) in cases {
            let mut t = [0u8; TEXT_MAX];
            let n = format_v6(&bytes, &mut t);
            assert_eq!(&t[..n], want);
        }
    }
}

```

---
## FILE: `src/api/net_dns.h`

```h
/*
 * Internal C ABI for the Rust DNS codec (rust/ucore/src/dns.rs).
 *
 * The socket layer stays in net.c; only the wire-format builder and the
 * hostile-input parser are Rust.  Not part of the public XENUS API.
 */
#ifndef XENUS_API_NET_DNS_H
#define XENUS_API_NET_DNS_H

#include <xenus/net.h>

#include <stddef.h>
#include <stdint.h>

/* Returns 0 on success, XENUS_NET_ERR_ARG on bad input. */
int xenus_dns_build_query(const char *host, uint16_t qtype, uint16_t id,
                          unsigned char *buf, size_t cap, size_t *out_len);

/* Returns the address count (>= 0) or XENUS_NET_ERR_RESOLVE. */
int xenus_dns_parse_response(const unsigned char *p, size_t len,
                             uint16_t want_id, xenus_net_addr_t *out,
                             size_t out_capacity, int *truncated);

#endif

```

---
## FILE: `src/main.c`

```c
/*
 * XENUS - Solo Coding Desktop Environment
 * X11 connection, startup/shutdown and the single event loop.
 */
#include "xenus.h"
#include "motion.h"
#include "auth_screen.h"
#include "cache.h"
#include "settings_prefs.h"
#include <xenus/session.h>
#include <xenus/tray.h>
#include <xenus/notification_service.h>
#include <xenus/wallpaper.h>
#include <xenus/clipboard.h>
#include <xenus/status.h>

#include <xenus/app.h>
#include <xenus/bios.h>
#include <xenus/config_channels.h>
#include <xenus/net.h>
#include <xenus/event.h>
#include <xenus/plugin.h>
#include <xenus/security.h>
#include <xenus/security_bait.h>
#include <xenus/security_mirage.h>
#include <xenus/security_resource.h>
#include <xenus/ucore.h>
#include <xenus/runner.h>

#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#include <sys/stat.h>
#include <sys/types.h>

Xenus sc;
Config cfg;

static int x_error_code;
static int startup_phase;
static int another_wm;

/* --------------------------------------------------------------- errors -- */

static int on_xerror(Display *dpy, XErrorEvent *ev)
{
    char msg[256];

    (void)dpy;
    x_error_code = ev->error_code;

    if (startup_phase && ev->error_code == BadAccess)
        another_wm = 1;

    XGetErrorText(sc.dpy, ev->error_code, msg, sizeof(msg));
    /* a client that vanished between two events is completely normal */
    if (ev->error_code != BadWindow && ev->error_code != BadDrawable)
        log_msg("X error: %s (request %d.%d, resource 0x%lx)", msg,
                ev->request_code, ev->minor_code, (unsigned long)ev->resourceid);
    return 0;
}

static int trap_xerrors(void)
{
    x_error_code = 0;
    XSync(sc.dpy, False);
    return x_error_code;
}

/* -------------------------------------------------------------- signals -- */

static void on_signal(int sig)
{
    (void)sig;
    sc.running = 0;
}

static void setup_signals(void)
{
    struct sigaction sa;

    memset(&sa, 0, sizeof(sa));
    sa.sa_handler = on_signal;
    sigemptyset(&sa.sa_mask);
    sa.sa_flags = 0;                        /* no SA_RESTART: poll() wakes up */
    sigaction(SIGINT, &sa, NULL);
    sigaction(SIGTERM, &sa, NULL);
    sigaction(SIGHUP, &sa, NULL);

    signal(SIGPIPE, SIG_IGN);
    signal(SIGCHLD, SIG_IGN);               /* no zombies from spawned apps */
}

/* ----------------------------------------------------------------- lock -- */

static int acquire_lock(void)
{
    const char *home = getenv("HOME");
    const char *cache;
    char base[400];
    struct flock fl;
    int fd;

    if (!home || !*home)
        home = "/tmp";

    cache = getenv("XDG_CACHE_HOME");
    if (cache && *cache) {
        snprintf(base, sizeof(base), "%s", cache);
    } else {
        snprintf(base, sizeof(base), "%s/.cache", home);
    }
    if (mkdir(base, 0700) != 0 && errno != EEXIST) {
        log_msg("cannot create cache dir %s: %s", base, strerror(errno));
        return -2;
    }
    snprintf(sc.lock_path, sizeof(sc.lock_path), "%s/xenus", base);
    if (mkdir(sc.lock_path, 0700) != 0 && errno != EEXIST) {
        log_msg("cannot create dir %s: %s", sc.lock_path, strerror(errno));
        return -2;
    }
    snprintf(sc.lock_path, sizeof(sc.lock_path), "%s/xenus/xenus.lock", base);

    fd = open(sc.lock_path, O_RDWR | O_CREAT, 0600);
    if (fd < 0) {
        log_msg("cannot open lock file %s: %s", sc.lock_path, strerror(errno));
        return -2;
    }

    memset(&fl, 0, sizeof(fl));
    fl.l_type = F_WRLCK;
    fl.l_whence = SEEK_SET;
    if (fcntl(fd, F_SETLK, &fl) < 0) {
        close(fd);
        return -1;
    }

    if (ftruncate(fd, 0) == 0) {
        char pid[32];
        int n = snprintf(pid, sizeof(pid), "%d\n", (int)getpid());
        ssize_t wr = write(fd, pid, (size_t)n);
        (void)wr;                           /* informational only */
    }
    sc.lock_fd = fd;
    return 0;
}

/* ------------------------------------------------------------ font/atoms -- */

static void setup_atoms(void)
{
    sc.atom_wm_protocols = XInternAtom(sc.dpy, "WM_PROTOCOLS", False);
    sc.atom_wm_delete = XInternAtom(sc.dpy, "WM_DELETE_WINDOW", False);
    sc.atom_wm_state = XInternAtom(sc.dpy, "WM_STATE", False);
    sc.atom_net_active = XInternAtom(sc.dpy, "_NET_ACTIVE_WINDOW", False);
    sc.atom_net_client_list =
        XInternAtom(sc.dpy, "_NET_CLIENT_LIST", False);
    sc.atom_net_wm_name = XInternAtom(sc.dpy, "_NET_WM_NAME", False);
    sc.atom_utf8_string = XInternAtom(sc.dpy, "UTF8_STRING", False);
    sc.atom_net_wm_state = XInternAtom(sc.dpy, "_NET_WM_STATE", False);
    sc.atom_net_wm_state_fullscreen =
        XInternAtom(sc.dpy, "_NET_WM_STATE_FULLSCREEN", False);
    sc.atom_net_supported = XInternAtom(sc.dpy, "_NET_SUPPORTED", False);
    sc.atom_net_supporting_wm_check =
        XInternAtom(sc.dpy, "_NET_SUPPORTING_WM_CHECK", False);
    sc.atom_xenus_task_list = XInternAtom(sc.dpy, "_XENUS_TASK_LIST", False);
    sc.atom_net_wm_opacity =
        XInternAtom(sc.dpy, "_NET_WM_WINDOW_OPACITY", False);
    {
        char cm[32];

        snprintf(cm, sizeof(cm), "_NET_WM_CM_S%d", DefaultScreen(sc.dpy));
        sc.composited =
            XGetSelectionOwner(sc.dpy, XInternAtom(sc.dpy, cm, False)) != None;
    }
}

/* announce the EWMH hints we implement (lets tools such as xdotool see us) */
static void setup_ewmh(void)
{
    Atom supported[8];
    int n = 0;
    const char *name = "xenus";

    sc.wm_check = XCreateSimpleWindow(sc.dpy, sc.root, -10, -10, 1, 1, 0, 0, 0);
    XChangeProperty(sc.dpy, sc.wm_check, sc.atom_net_wm_name,
                    sc.atom_utf8_string, 8, PropModeReplace,
                    (const unsigned char *)name, (int)strlen(name));
    XChangeProperty(sc.dpy, sc.wm_check, sc.atom_net_supporting_wm_check,
                    XA_WINDOW, 32, PropModeReplace,
                    (unsigned char *)&sc.wm_check, 1);

    supported[n++] = sc.atom_net_active;
    supported[n++] = sc.atom_net_client_list;
    supported[n++] = sc.atom_net_wm_name;
    supported[n++] = sc.atom_net_wm_state;
    supported[n++] = sc.atom_net_wm_state_fullscreen;
    supported[n++] = sc.atom_net_supported;
    supported[n++] = sc.atom_net_supporting_wm_check;

    XChangeProperty(sc.dpy, sc.root, sc.atom_net_supported, XA_ATOM, 32,
                    PropModeReplace, (unsigned char *)supported, n);
    XChangeProperty(sc.dpy, sc.root, sc.atom_net_supporting_wm_check,
                    XA_WINDOW, 32, PropModeReplace,
                    (unsigned char *)&sc.wm_check, 1);
}

static void setup_cursors(void)
{
    trap_xerrors();
    sc.cur_normal = XCreateFontCursor(sc.dpy, XC_left_ptr);
    sc.cur_move = XCreateFontCursor(sc.dpy, XC_fleur);
    sc.cur_resize = XCreateFontCursor(sc.dpy, XC_bottom_right_corner);
    if (trap_xerrors()) {
        sc.cur_normal = None;
        sc.cur_move = None;
        sc.cur_resize = None;
        log_msg("cursor font unavailable, using server default");
    }
    XDefineCursor(sc.dpy, sc.root, sc.cur_normal);
}

/* ------------------------------------------------------------- wallpaper -- */

static Pixmap wallpaper_pm;

static int wp_isqrt(unsigned long v)
{
    unsigned long r = 0, b = 1UL << 30;

    while (b > v)
        b >>= 2;
    while (b) {
        if (v >= r + b) {
            v -= r + b;
            r = (r >> 1) + b;
        } else {
            r >>= 1;
        }
        b >>= 2;
    }
    return (int)r;
}

static void setup_wallpaper(void)
{
    int r1, g1, b1, r2, g2, b2, y;
    GC wgc;

    if (wallpaper_pm != None) {
        XSetWindowBackground(sc.dpy, sc.root, cfg.col_background);
        XFreePixmap(sc.dpy, wallpaper_pm);
        wallpaper_pm = None;
    }
    if (!color_rgb(cfg.s_wallpaper_top, &r1, &g1, &b1) ||
        !color_rgb(cfg.s_wallpaper_bottom, &r2, &g2, &b2)) {
        XSetWindowBackground(sc.dpy, sc.root, cfg.col_background);
        XClearWindow(sc.dpy, sc.root);
        return;
    }

    wallpaper_pm = XCreatePixmap(sc.dpy, sc.root, (unsigned)sc.sw,
                                 (unsigned)sc.sh, (unsigned)sc.depth);
    if (wallpaper_pm == None)
        return;
    wgc = XCreateGC(sc.dpy, wallpaper_pm, 0, NULL);

    for (y = 0; y < sc.sh; y++) {
        int r = r1 + ((r2 - r1) * y) / (sc.sh > 1 ? sc.sh - 1 : 1);
        int g = g1 + ((g2 - g1) * y) / (sc.sh > 1 ? sc.sh - 1 : 1);
        int b = b1 + ((b2 - b1) * y) / (sc.sh > 1 ? sc.sh - 1 : 1);
        unsigned long px;

        r = r < 0 ? 0 : (r > 255 ? 255 : r);
        g = g < 0 ? 0 : (g > 255 ? 255 : g);
        b = b < 0 ? 0 : (b > 255 ? 255 : b);
        px = (unsigned long)r << 16 | (unsigned long)g << 8 | (unsigned long)b;
        XSetForeground(sc.dpy, wgc, px);
        XFillRectangle(sc.dpy, wallpaper_pm, wgc, 0, y, (unsigned)sc.sw, 1);
    }
    if (cfg.col_wallpaper_top != cfg.col_wallpaper_bottom) {
        static const struct {
            unsigned long color;
            int cx, cy, rw, rh, strength;
        } glows[] = {
            { 0x3d6f9eUL, 82, 18, 64, 58, 18 },
            { 0x6b4f9aUL, 24, 82, 58, 52, 14 }
        };
        unsigned int gi;

        for (gi = 0; gi < sizeof(glows) / sizeof(glows[0]); gi++) {
            int cx = sc.sw * glows[gi].cx / 100;
            int cy = sc.sh * glows[gi].cy / 100;
            int rw = sc.sw * glows[gi].rw / 100;
            int rh = sc.sh * glows[gi].rh / 100;
            int sy;

            for (sy = cy - rh / 2; sy <= cy + rh / 2; sy++) {
                long dy = 2L * (sy - cy);
                long rem = (long)rh * rh - dy * dy;
                int halfw, seg;
                int br, bg, bb;
                unsigned long base;

                if (rem <= 0 || sy < 0 || sy >= sc.sh)
                    continue;
                halfw = (int)((long)rw * wp_isqrt((unsigned long)rem) /
                              (2L * rh));
                if (halfw < 1)
                    continue;
                br = r1 + ((r2 - r1) * sy) / (sc.sh > 1 ? sc.sh - 1 : 1);
                bg = g1 + ((g2 - g1) * sy) / (sc.sh > 1 ? sc.sh - 1 : 1);
                bb = b1 + ((b2 - b1) * sy) / (sc.sh > 1 ? sc.sh - 1 : 1);
                base = (unsigned long)br << 16 | (unsigned long)bg << 8 |
                       (unsigned long)bb;
                for (seg = 0; seg < 32; seg++) {
                    int x0 = cx - halfw + 2 * halfw * seg / 32;
                    int x1 = cx - halfw + 2 * halfw * (seg + 1) / 32;
                    double tx = -1.0 + (2.0 * seg + 1.0) / 32.0;
                    double fade = 1.0 - (double)(dy * dy) /
                                  ((double)rh * rh) - tx * tx;
                    int pct;

                    if (fade <= 0.0 || x1 <= x0)
                        continue;
                    pct = (int)(glows[gi].strength * fade + 0.5);
                    if (pct <= 0)
                        continue;
                    XSetForeground(sc.dpy, wgc,
                                   ui_mix(base, glows[gi].color, pct));
                    XFillRectangle(sc.dpy, wallpaper_pm, wgc, x0, sy,
                                   (unsigned)(x1 - x0), 1);
                }
            }
        }
    }
    XFreeGC(sc.dpy, wgc);
    XSetWindowBackgroundPixmap(sc.dpy, sc.root, wallpaper_pm);
    XClearWindow(sc.dpy, sc.root);
    XFlush(sc.dpy);
    wallpaper_manager_init();           /* image wallpaper overrides gradient */
}

/* Rebuild every shell surface after a live theme / accent change. */
void shell_refresh_theme(void)
{
    Client *c;

    ui_set_accent(cfg.accent);
    setup_wallpaper();
    desktop_refresh();
    for (c = sc.clients; c; c = c->next)
        frame_paint(c);
    panel_update();
    system_center_redraw();
    settings_redraw();
    control_center_tick();
    notification_center_tick();
    XFlush(sc.dpy);
}

/* --------------------------------------------------------------- startup -- */

static void setup_root(void)
{
    XSetWindowAttributes attrs;

    XSetErrorHandler(on_xerror);

    attrs.event_mask = SubstructureRedirectMask | SubstructureNotifyMask |
                       ButtonPressMask | ButtonReleaseMask | KeyPressMask |
                       PropertyChangeMask | StructureNotifyMask |
                       ExposureMask | PointerMotionMask;
    XChangeWindowAttributes(sc.dpy, sc.root, CWEventMask, &attrs);

    startup_phase = 1;
    XSync(sc.dpy, False);
    startup_phase = 0;

    if (another_wm) {
        char dpy_name[256];
        str_copy(dpy_name, sizeof(dpy_name), DisplayString(sc.dpy));
        close(sc.lock_fd);
        XCloseDisplay(sc.dpy);
        sc.dpy = NULL;
        die("another window manager is already running on display %s",
            dpy_name);
    }

    XSetWindowBackground(sc.dpy, sc.root, cfg.col_background);
    XClearWindow(sc.dpy, sc.root);

    sc.gc = XCreateGC(sc.dpy, sc.root, 0, NULL);
    input_grab_keys();
    input_grab_buttons();
}

/* ----------------------------------------------------------------- loop -- */

static void dispatch(XEvent *ev)
{
    if (auth_screen_active()) {
        auth_screen_handle_event(ev);
        return;
    }

    switch (ev->type) {
    case ClientMessage:
        if (tray_handle_event(ev))
            break;
        handle_client_message(&ev->xclient);
        break;
    case MapRequest:
        handle_map_request(&ev->xmaprequest);
        break;
    case ConfigureRequest:
        handle_configure_request(&ev->xconfigurerequest);
        break;
    case DestroyNotify:
        handle_destroy_notify(&ev->xdestroywindow);
        break;
    case UnmapNotify:
        handle_unmap_notify(&ev->xunmap);
        break;
    case EnterNotify:
        handle_enter_notify(&ev->xcrossing);
        break;
    case LeaveNotify:
        if (ev->xcrossing.window == sc.dock)
            dock_leave();
        break;
    case KeyPress:
        if (session_dialog_open())
            session_dialog_key(&ev->xkey);
        else
            handle_key_press(&ev->xkey);
        break;
    case ButtonPress:
        if (!session_dialog_button(&ev->xbutton))
            handle_button_press(&ev->xbutton);
        break;
    case ButtonRelease:
        break;
    case MotionNotify:
        if (session_dialog_motion(&ev->xmotion))
            break;
        if (msgbox_motion(&ev->xmotion))
            break;
        if (system_center_motion(&ev->xmotion))
            break;
        if (settings_motion(&ev->xmotion))
            break;
        if (control_center_motion(&ev->xmotion))
            break;
        if (notification_center_motion(&ev->xmotion))
            break;
        if (clipboard_motion(&ev->xmotion))
            break;
        if (security_gui_motion(&ev->xmotion))
            break;
        if (fm_motion(&ev->xmotion))
            break; else if (ev->xmotion.window == sc.root)
            desktop_motion(&ev->xmotion);
        else if (ev->xmotion.window == sc.panel)
            panel_motion(&ev->xmotion);
        else if (ev->xmotion.window == sc.dock)
            dock_motion(&ev->xmotion);
        else if (ev->xmotion.window == sc.menu)
            menu_motion(&ev->xmotion);
        else
            handle_frame_motion(&ev->xmotion);
        break;
    case Expose:
        if (session_dialog_expose(&ev->xexpose))
            break;
        if (clipboard_expose(&ev->xexpose))
            break;
        if (ev->xexpose.window == sc.root)
            desktop_expose(&ev->xexpose);
        else
            handle_expose(&ev->xexpose);
        break;
    case PropertyNotify:
        handle_property_notify(&ev->xproperty);
        if (ev->xproperty.window == sc.root)
            desktop_root_property(&ev->xproperty);
        break;
    case SelectionRequest:
    case SelectionClear:
        clipboard_handle_event(ev);
        break;
    case MappingNotify:
        handle_mapping_notify(&ev->xmapping);
        break;
    case FocusIn:
        /* some clients try to steal focus - keep ours if the pointer is
           sitting in one of our managed windows */
        break;
    default:
        break;
    }
}

static void event_loop(void)
{
    enum { X_EVENT_BATCH = 32 };

    while (sc.running) {
        xenus_cache_tick();
        xenus_core_tick();
        system_center_tick();
        control_center_tick();
        notification_center_tick();
        auth_screen_tick();

        if (xenus_security_pending()) {
            xenus_security_pump();

            if (xenus_bait_enabled())
                xenus_bait_check();

            security_gui_redraw();
        }

        struct pollfd pfds[3];
        int np = 1;
        int sec_idx = -1;
        int dbus_idx = -1;
        int wfd;
        int dfd;
        int timeout;
        int rc;
        int processed = 0;

        xenus_event_dispatch();

        /* Process a bounded batch so other services cannot starve. */
        int auth_batch = auth_screen_active();

        while (processed < X_EVENT_BATCH && XPending(sc.dpy) > 0) {
            XEvent ev;
            event_next_coalesced(&ev);

            if (auth_batch) {
                if (auth_screen_active())
                    auth_screen_handle_event(&ev);
            } else {
                dispatch(&ev);

                if (auth_screen_active())
                    auth_batch = 1;
            }

            processed++;
        }

        /* Discard stale desktop events queued before authentication ended. */
        if (auth_batch && !auth_screen_active()) {
            XEvent stale;
            while (XPending(sc.dpy) > 0)
                XNextEvent(sc.dpy, &stale);
        }

        XFlush(sc.dpy);

        pfds[0].fd = ConnectionNumber(sc.dpy);
        pfds[0].events = POLLIN;
        pfds[0].revents = 0;

        wfd = xenus_security_watch_fd();
        if (wfd >= 0) {
            sec_idx = np;
            pfds[sec_idx].fd = wfd;
            pfds[sec_idx].events = POLLIN;
            pfds[sec_idx].revents = 0;
            np++;
        }
        dfd = notification_service_fd();
        if (dfd >= 0) {
            dbus_idx = np;
            pfds[dbus_idx].fd = dfd;
            pfds[dbus_idx].events = POLLIN;
            pfds[dbus_idx].revents = 0;
            np++;
        }

        /* If the X queue is still busy, poll without blocking. */
        timeout = (processed == X_EVENT_BATCH || xenus_security_pending()) ? 0 : panel_timeout_ms();
        {
            int mms = motion_timeout_ms();

            if (mms >= 0 && (timeout < 0 || mms < timeout))
                timeout = mms;
        }
        if (auth_screen_active()) {
            int ats = auth_screen_timeout_ms();

            if (ats >= 0 && (timeout < 0 || ats < timeout))
                timeout = ats;
        }
        if (notification_service_ready() &&
            (timeout < 0 || timeout > 1000))
            timeout = 1000;     /* notification expiry stays responsive */
        rc = poll(pfds, (nfds_t)np, timeout);

        if (rc < 0) {
            if (errno == EINTR)
                continue;
            log_msg("poll failed: %s", strerror(errno));
            break;
        }

        if (pfds[0].revents & (POLLERR | POLLHUP | POLLNVAL)) {
            log_msg("X11 connection poll error: 0x%x",
                    (unsigned int)pfds[0].revents);
            break;
        }

        if (sec_idx >= 0) {
            short errors = POLLERR | POLLHUP | POLLNVAL;

            if (pfds[sec_idx].revents & errors) {
                log_msg("security watcher poll error: 0x%x",
                        (unsigned int)pfds[sec_idx].revents);
                break;
            }

            if (pfds[sec_idx].revents & POLLIN) {
                xenus_security_pump();

                if (xenus_bait_enabled())
                    xenus_bait_check();

                security_gui_redraw();
            }
        }

        if (dbus_idx >= 0 && (pfds[dbus_idx].revents & (POLLIN | POLLERR |
                                                       POLLHUP)))
            notification_service_tick();
        else if (notification_service_ready())
            notification_service_tick();

        motion_tick();
        panel_tick();
        dock_tick();
        session_dialog_tick();

        if (session_pending_action() != SESSION_ACTION_NONE)
            sc.running = 0;
    }
}

/* -------------------------------------------------------------- shutdown -- */

static void cleanup(void)
{
    clipboard_cleanup();
    clipboard_shutdown();
    notification_service_stop();
    wallpaper_manager_shutdown();
    status_shutdown();
    session_shutdown();
    system_center_cleanup();
    settings_cleanup();
    settings_prefs_shutdown();
    control_center_cleanup();
    notification_center_cleanup();
    security_gui_cleanup();
    text_editor_cleanup();
    xenus_core_shutdown();
    xenus_bait_shutdown();
    xenus_mirage_shutdown();
    xenus_security_shutdown();
    xenus_plugins_shutdown();
    xenus_net_shutdown();
    xenus_app_shutdown();
    xenus_channels_shutdown();

    overview_cleanup();
    menu_hide();
    cmd_hide();
    fm_cleanup();
    desktop_cleanup();

    while (sc.clients) {
        Client *c = sc.clients;

        sc.clients = c->next;
        if (c->frame != None) {
            XSelectInput(sc.dpy, c->win, NoEventMask);
            XReparentWindow(sc.dpy, c->win, sc.root, c->x + c->bw,
                            c->y + c->bw + c->title_h);
            XRemoveFromSaveSet(sc.dpy, c->win);
            XDestroyWindow(sc.dpy, c->frame);
        }
        free(c);
    }
    sc.focused = NULL;
    apps_free();

    XUngrabKey(sc.dpy, AnyKey, AnyModifier, sc.root);
    XUngrabButton(sc.dpy, AnyButton, AnyModifier, sc.root);
    XUngrabKeyboard(sc.dpy, CurrentTime);
    XUngrabPointer(sc.dpy, CurrentTime);

    tray_shutdown();
    panel_destroy();
    if (sc.menu != None) {
        XDestroyWindow(sc.dpy, sc.menu);
        sc.menu = None;
    }
    if (sc.cmd != None) {
        XDestroyWindow(sc.dpy, sc.cmd);
        sc.cmd = None;
    }
    if (sc.wm_check != None) {
        XDestroyWindow(sc.dpy, sc.wm_check);
        sc.wm_check = None;
    }

    XDeleteProperty(sc.dpy, sc.root, sc.atom_net_client_list);
    XDeleteProperty(sc.dpy, sc.root, sc.atom_xenus_task_list);
    XDeleteProperty(sc.dpy, sc.root, sc.atom_net_active);
    XDeleteProperty(sc.dpy, sc.root, sc.atom_net_supported);
    XDeleteProperty(sc.dpy, sc.root, sc.atom_net_supporting_wm_check);

    if (wallpaper_pm != None) {
        XFreePixmap(sc.dpy, wallpaper_pm);
        wallpaper_pm = None;
    }
    if (sc.gc)
        XFreeGC(sc.dpy, sc.gc);
    ui_cleanup_fonts();
    if (sc.cur_normal)
        XFreeCursor(sc.dpy, sc.cur_normal);
    if (sc.cur_move)
        XFreeCursor(sc.dpy, sc.cur_move);
    if (sc.cur_resize)
        XFreeCursor(sc.dpy, sc.cur_resize);

    XSync(sc.dpy, False);
    XCloseDisplay(sc.dpy);
    sc.dpy = NULL;
    motion_shutdown();

    if (sc.lock_fd >= 0) {
        close(sc.lock_fd);
        sc.lock_fd = -1;
    }
    log_msg("clean shutdown");
}

/* ------------------------------------------------------------------ main -- */

static void runner_usage(int code)
{
    printf("XENUS Universal Application Runner\n"
           "usage: xenus run [options] <application> [arguments...]\n\n"
           "  -d, --detach   start detached and print the child PID\n"
           "  -s, --shell    run through /bin/sh -c (explicit only)\n"
           "  -h, --help     show this help\n"
           "      --         stop parsing runner options\n\n"
           "Applications are resolved through PATH, or may use an absolute\n"
           "or relative path.  Arguments are passed directly with execv();\n"
           "no shell expansion, pipes or redirection are performed unless\n"
           "--shell is requested.\n\n"
           "examples:\n"
           "  xenus run firefox\n"
           "  xenus run /usr/bin/mpv --fullscreen video.mkv\n"
           "  xenus run ./build/tool --verbose\n"
           "  xenus run --shell 'echo $HOME && date'\n");
    exit(code);
}

static int runner_cli(int argc, char **argv)
{
    int flags = 0;
    int i = 0;
    int rc;

    while (i < argc) {
        const char *a = argv[i];

        if (strcmp(a, "--") == 0) {
            i++;
            break;
        }
        if (strcmp(a, "-d") == 0 || strcmp(a, "--detach") == 0) {
            flags |= XENUS_RUN_DETACH;
        } else if (strcmp(a, "-s") == 0 || strcmp(a, "--shell") == 0) {
            flags |= XENUS_RUN_SHELL;
        } else if (strcmp(a, "-h") == 0 || strcmp(a, "--help") == 0) {
            runner_usage(0);
        } else if (a[0] == '-') {
            fprintf(stderr, "xenus run: unknown option '%s'\n", a);
            runner_usage(2);
        } else {
            break;
        }
        i++;
    }

    if (i >= argc) {
        fprintf(stderr, "xenus run: missing application\n");
        runner_usage(2);
    }

    /* UCore records the launch, emits a process event and keeps the bounded
       child registry.  The runner works without a display, so this is safe
       for `xenus run` from an SSH session or a regular terminal. */
    (void)xenus_core_init(NULL);

    if (flags & XENUS_RUN_DETACH)
        rc = xenus_runner_spawn(argc - i, (const char *const *)(argv + i),
                                flags);
    else
        rc = xenus_runner_run(argc - i, (const char *const *)(argv + i),
                              flags);

    xenus_core_shutdown();

    if (rc < 0) {
        fprintf(stderr, "xenus run: %s\n", xenus_runner_last_error());
        return 126;
    }
    if (flags & XENUS_RUN_DETACH) {
        printf("%d\n", rc);
        return 0;
    }
    return rc;
}

static void usage(int code)
{
    printf("XENUS %s - Solo Coding Desktop Environment\n", XENUS_VERSION);
    printf("usage: xenus [-c config] [-v] [-h]\n"
           "       xenus run [options] <application> [arguments...]\n\n"
           "  -c FILE   read configuration from FILE\n"
           "            (default: ~/.config/xenus/config)\n"
           "  -v        print version and exit\n"
           "  -h        show this help\n\n"
           "  xenus run --help  universal application runner (GUI + CLI)\n\n");
    printf("bindings:\n"
           "  Alt+F4        close window          Alt+Tab      switch windows\n"
           "  Alt+F2        run a command         Alt+Space    application menu\n"
           "  Alt+L-drag    move window           Alt+R-drag   resize window\n"
           "  Alt+Enter     start terminal        Alt+E        file manager\n"
           "  Alt+S         security center       Alt+Up       maximize\n"
           "  Alt+I         settings              Alt+C        control center\n"
           "  Alt+Down      minimize              Alt+Left/Right snap halves\n"
           "  Alt+D         show desktop\n"
           "  right click desktop   desktop menu\n"
           "\n"
           "desktop shortcuts:\n"
           "  click  select        double click  open\n"
           "  right click icon     icon menu     drag  move\n"
           "  shortcuts are files in ~/Desktop (*.desktop runs Exec=)\n");
    exit(code);
}

int main(int argc, char **argv)
{
    char default_path[512];
    const char *home;
    const char *conf = NULL;
    int opt;
    int bios_safe = 0;
    int bios_diagnostic = 0;
    int bios_delay = 0;

    if (argc > 1 && strcmp(argv[1], "run") == 0)
        return runner_cli(argc - 2, argv + 2);

    memset(&sc, 0, sizeof(sc));
    sc.lock_fd = -1;
    sc.running = 1;

    while ((opt = getopt(argc, argv, "c:vh")) != -1) {
        switch (opt) {
        case 'c':
            conf = optarg;
            break;
        case 'v':
            printf("xenus %s\n", XENUS_VERSION);
            return 0;
        case 'h':
            usage(0);
            return 0;
        default:
            usage(1);
            return 1;
        }
    }

    setup_signals();
    config_defaults(&cfg);

    home = getenv("HOME");
    if (!home)
        home = "";
    snprintf(default_path, sizeof(default_path), "%s/.config/xenus/config", home);
    str_copy(cfg.config_path, sizeof(cfg.config_path),
             conf ? conf : default_path);

    if (config_load(&cfg, cfg.config_path) != 0) {
        if (conf)
            die("config file not found: %s", cfg.config_path);
        log_msg("no config at %s, using defaults", cfg.config_path);
    } else {
        log_msg("loaded config %s", cfg.config_path);
    }
    config_add_defaults_menu(&cfg);

    /* Settings-owned keys are validated through the Phase 2 Config Manager.
       The manager shares this same user file and only touches its own keys. */
    if (settings_prefs_init() != 0)
        log_msg("Settings preferences unavailable: %s",
                settings_prefs_error());

    /* Namespaced configuration channels share the same user file and post
     * change events through the existing App API queue. */
    if (xenus_channels_init(NULL, NULL) != XENUS_OK)
        log_msg("Configuration channels unavailable: %s",
                xenus_channels_error());
    else if (xenus_channels_load() != XENUS_OK)
        log_msg("Configuration channels: %s", xenus_channels_error());

    /* XENUS BIOS startup flags are optional: no store means normal boot with
       no delay.  Safe mode is consumed here so the setup app can recover a
       desktop that would otherwise start plugins or motion. */
    bios_safe = xenus_bios_runtime_boot_mode() == XENUS_BIOS_BOOT_SAFE;
    bios_diagnostic = xenus_bios_runtime_boot_diagnostic();
    bios_delay = xenus_bios_runtime_boot_delay();
    if (bios_safe) {
        cfg.animations = 0;
        log_msg("BIOS: safe startup mode; plugins and shell motion disabled");
    }
    if (bios_diagnostic)
        log_msg("BIOS: diagnostic boot; config=%s safe=%d delay=%d",
                cfg.config_path, bios_safe, bios_delay);

    /* sandbox resource limits: one ceiling per sandboxed process.
       RAM comes from sandbox_memory_mb (default 3072 MiB = 3 GiB); XENUS
       imposes no CPU quota of its own - the host scheduler decides. */
    {
        xenus_resource_limits_t rl;

        xenus_resource_defaults(&rl);
        rl.ram_bytes = (unsigned long)cfg.sandbox_memory_mb * 1024ul *
                       1024ul;
        rl.cpu_seconds = 0;
        xenus_resource_set(&rl);
    }

    {
        int lock_rc = acquire_lock();
        if (lock_rc == -1)
            die("another XENUS instance is already running (lock %s)",
                sc.lock_path);
        if (lock_rc != 0)
            die("cannot create lock file %s", sc.lock_path);
    }

    sc.dpy = XOpenDisplay(NULL);
    if (!sc.dpy) {
        if (sc.lock_fd >= 0) {
            close(sc.lock_fd);
        }
        die("cannot open display '%s'",
            getenv("DISPLAY") ? getenv("DISPLAY") : "");
    }

    if (bios_delay > 0) {
        log_msg("BIOS: startup delay %d second(s)", bios_delay);
        sleep((unsigned)bios_delay);
    }

    sc.screen = DefaultScreen(sc.dpy);
    sc.visual = DefaultVisual(sc.dpy, sc.screen);
    sc.root = RootWindow(sc.dpy, sc.screen);
    sc.sw = DisplayWidth(sc.dpy, sc.screen);
    sc.sh = DisplayHeight(sc.dpy, sc.screen);
    sc.depth = DefaultDepth(sc.dpy, sc.screen);
    sc.cmap = DefaultColormap(sc.dpy, sc.screen);

    XSetErrorHandler(on_xerror);

    config_resolve_colors(&cfg);
    ui_load_fonts();
    setup_atoms();
    setup_cursors();
    setup_root();
    setup_ewmh();
    setup_wallpaper();
    motion_init();
    overview_init();

    log_msg("XENUS %s started on %dx%d (display %s)", XENUS_VERSION, sc.sw,
            sc.sh, DisplayString(sc.dpy));

    {
        xenus_app_info_t app = { XENUS_NAME, XENUS_VERSION,
                                "Solo Coding Desktop Environment", NULL };

        xenus_app_init(&app);
        xenus_net_init(NULL);
    }

    xenus_core_init(cfg.config_path);

    /* Startup authentication: desktop belum dibuat sebelum login. */
    if (xenus_auth_init() != 0) {
        log_msg("XENUS: authentication initialization failed");
        return 1;
    }

    if (xenus_auth_enabled()) {
        if (auth_screen_open() != 0) {
            log_msg("XENUS: unable to open authentication screen");
            return 1;
        }

        while (auth_screen_active()) {
            XEvent auth_event;

            while (XPending(sc.dpy) > 0) {
                XNextEvent(sc.dpy, &auth_event);
                auth_screen_handle_event(&auth_event);
            }

            if (!auth_screen_active())
                break;

            {
                int timeout = auth_screen_timeout_ms();
                struct pollfd pfd;

                if (timeout < 0)
                    timeout = 1000;

                pfd.fd = ConnectionNumber(sc.dpy);
                pfd.events = POLLIN;
                pfd.revents = 0;
                (void)poll(&pfd, 1, timeout);
            }

            auth_screen_tick();
        }
    }

    apps_scan();
    panel_create();
    if (tray_init() != 0)
        log_msg("tray: protocol host unavailable (another tray owner?)");
    manage_existing();
    desktop_init();
    panel_update();

    /* Session state is restored after the shell exists so workspace and
     * application restoration can use the live window manager. */
    session_init();
    session_restore_workspace();
    {
        int autostart = 1;

        if (xenus_channels_ready() &&
            xenus_channels_get_bool(XENUS_CH_SESSION, "autostart",
                                    &autostart) == XENUS_OK &&
            autostart) {
            int n = session_autostart_run();

            if (n > 0)
                log_msg("session: %d autostart entr%s started", n,
                        n == 1 ? "y" : "ies");
        }
    }
    session_restore_apps();
    panel_update();

    /* The first hardware probe may block on Termux/Android command bridges
     * for about a second.  Flush the already-queued shell windows first so
     * the panel and EWMH properties are visible while it runs instead of
     * leaving a blank screen until the event loop starts. */
    XFlush(sc.dpy);
    status_init();

    if (clipboard_init() != 0)
        log_msg("clipboard: selection owner unavailable");
    if (notification_service_start() != 0)
        log_msg("notifications: %s", notification_service_status());


    xenus_security_init(NULL);        /* scanner + policy + audit + gate */

    if (!bios_safe && xenus_plugins_init(NULL) == XENUS_OK) {
        xenus_plugins_discover();
        xenus_plugins_load_all();
    } else if (bios_safe) {
        log_msg("BIOS: plugin loading skipped by safe startup mode");
    }

    event_loop();

    {
        int action = session_pending_action();

        session_consume_action();
        cleanup();

        if (action == SESSION_ACTION_RESTART) {
            /* Restart the XENUS session process only; never the host. */
            char exe[512];
            ssize_t n = readlink("/proc/self/exe", exe, sizeof(exe) - 1);

            if (n > 0) {
                exe[n] = '\0';
                execl(exe, "xenus", "-c", cfg.config_path, (char *)NULL);
            }
            log_msg("session: restart requested but /proc/self/exe failed");
        }
    }
    return 0;
}

```

---
## FILE: `tests/net_dns_test.c`

```c
/*
 * Equivalence test: Rust DNS codec (rust/ucore/src/dns.rs) vs the original C
 * implementation kept here verbatim as a reference oracle.
 *
 * The reference copy is test-only: production net.c calls the Rust codec.
 * Any divergence in return code, truncated flag, produced bytes or address
 * text (validated against glibc inet_ntop) fails the test.
 */
#include <xenus/net.h>

#include <arpa/inet.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <time.h>

#include "api/net_dns.h"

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

static uint16_t read_u16(const unsigned char *p)
{
    return (uint16_t)(((uint16_t)p[0] << 8) | p[1]);
}

static void write_u16(unsigned char *p, uint16_t v)
{
    p[0] = (unsigned char)(v >> 8);
    p[1] = (unsigned char)(v & 0xff);
}

/* ---- reference implementation (verbatim from pre-migration net.c) ---- */

static int ref_build_query(const char *host, uint16_t qtype, uint16_t id,
                           unsigned char *buf, size_t cap, size_t *out_len)
{
    size_t len = strlen(host);
    size_t pos = 12;
    const char *p = host;

    if (len == 0 || len > XENUS_NET_HOST_MAX)
        return XENUS_NET_ERR_ARG;
    if (host[len - 1] == '.')
        len--;
    if (len == 0 || len > XENUS_NET_HOST_MAX)
        return XENUS_NET_ERR_ARG;
    if (cap < 12 + len + 6)
        return XENUS_NET_ERR_ARG;
    memset(buf, 0, cap);
    write_u16(buf, id);
    write_u16(buf + 2, 0x0100);
    write_u16(buf + 4, 1);
    while ((size_t)(p - host) < len) {
        const char *dot = memchr(p, '.', len - (size_t)(p - host));
        size_t label = dot != NULL ? (size_t)(dot - p) : len - (size_t)(p - host);

        if (label == 0 || label > 63)
            return XENUS_NET_ERR_ARG;
        if (pos + 1 + label >= cap)
            return XENUS_NET_ERR_ARG;
        buf[pos++] = (unsigned char)label;
        memcpy(buf + pos, p, label);
        pos += label;
        if (dot == NULL)
            break;
        p = dot + 1;
    }
    buf[pos++] = 0;
    if (pos + 4 > cap)
        return XENUS_NET_ERR_ARG;
    write_u16(buf + pos, qtype);
    pos += 2;
    write_u16(buf + pos, 1);
    pos += 2;
    *out_len = pos;
    return 0;
}

static int ref_skip_name(const unsigned char *p, size_t len, size_t *pos)
{
    size_t i = *pos;
    int labels = 0;

    while (i < len) {
        unsigned char c = p[i];

        if ((c & 0xc0) == 0xc0) {
            if (i + 1 >= len)
                return -1;
            *pos = i + 2;
            return 0;
        }
        if ((c & 0xc0) != 0)
            return -1;
        if (c == 0) {
            *pos = i + 1;
            return 0;
        }
        if (i + 1 + c > len)
            return -1;
        i += 1 + c;
        if (++labels > 128)
            return -1;
    }
    return -1;
}

static int ref_parse_response(const unsigned char *p, size_t len,
                              uint16_t want_id, xenus_net_addr_t *out,
                              size_t out_capacity, int *truncated)
{
    uint16_t flags, qd, an;
    size_t pos = 12;
    size_t count = 0;
    unsigned int i;
    int rcode;

    if (len < 12)
        return XENUS_NET_ERR_RESOLVE;
    if (read_u16(p) != want_id)
        return XENUS_NET_ERR_RESOLVE;
    flags = read_u16(p + 2);
    if ((flags & 0x8000) == 0)
        return XENUS_NET_ERR_RESOLVE;
    if ((flags & 0x0200) != 0) {
        if (truncated != NULL)
            *truncated = 1;
        return 0;
    }
    rcode = flags & 0x000f;
    if (rcode == 3)
        return 0;
    if (rcode != 0)
        return XENUS_NET_ERR_RESOLVE;
    qd = read_u16(p + 4);
    an = read_u16(p + 6);
    for (i = 0; i < qd; i++) {
        if (ref_skip_name(p, len, &pos) != 0 || pos + 4 > len)
            return XENUS_NET_ERR_RESOLVE;
        pos += 4;
    }
    for (i = 0; i < an; i++) {
        uint16_t type, class_id, rdlen;

        if (ref_skip_name(p, len, &pos) != 0 || pos + 10 > len)
            return XENUS_NET_ERR_RESOLVE;
        type = read_u16(p + pos);
        class_id = read_u16(p + pos + 2);
        rdlen = read_u16(p + pos + 8);
        pos += 10;
        if (pos + rdlen > len)
            return XENUS_NET_ERR_RESOLVE;
        if (class_id == 1 && count < out_capacity) {
            if (type == 1 && rdlen == 4) {
                struct in_addr v4;

                memset(&out[count], 0, sizeof(out[count]));
                out[count].family = XENUS_NET_IPV4;
                memcpy(out[count].bytes, p + pos, 4);
                memcpy(&v4, p + pos, 4);
                if (inet_ntop(AF_INET, &v4, out[count].text,
                              sizeof(out[count].text)) != NULL)
                    count++;
            } else if (type == 28 && rdlen == 16) {
                struct in6_addr v6;

                memset(&out[count], 0, sizeof(out[count]));
                out[count].family = XENUS_NET_IPV6;
                memcpy(out[count].bytes, p + pos, 16);
                memcpy(&v6, p + pos, 16);
                if (inet_ntop(AF_INET6, &v6, out[count].text,
                              sizeof(out[count].text)) != NULL)
                    count++;
            }
        }
        pos += rdlen;
    }
    return (int)count;
}

/* ------------------------------------------------------------- fuzzing -- */

static uint64_t rng_state = 0x9e3779b97f4a7c15ull;

static uint32_t rnd(void)
{
    uint64_t x = rng_state;

    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    rng_state = x;
    return (uint32_t)(x >> 32);
}

static uint32_t rnd_below(uint32_t n)
{
    return n == 0 ? 0 : rnd() % n;
}

static size_t put_name(unsigned char *buf, size_t pos, int compressible)
{
    if (compressible) {
        buf[pos++] = 0xc0;
        buf[pos++] = 0x0c;
        return pos;
    }
    buf[pos++] = 3;
    buf[pos++] = 'w';
    buf[pos++] = 'w';
    buf[pos++] = 'w';
    buf[pos++] = 7;
    buf[pos++] = 'e';
    buf[pos++] = 'x';
    buf[pos++] = 'a';
    buf[pos++] = 'm';
    buf[pos++] = 'p';
    buf[pos++] = 'l';
    buf[pos++] = 'e';
    buf[pos++] = 0;
    return pos;
}

static void compare_buffers(const unsigned char *a, const unsigned char *b,
                            size_t n, int line)
{
    checks++;
    if (memcmp(a, b, n) != 0) {
        failures++;
        printf("FAIL %s:%d: query bytes diverge\n", __FILE__, line);
    }
}

static void test_build(void)
{
    static const char *hosts[] = {
        "example.com", "a.b.c", "localhost", "x", "a.", "a..b", ".a",
        ".....", "a b.c", "verylonglabel0123456789012345678901234567890123456789012345678901234.com",
        "012345678901234567890123456789012345678901234567890123456789012.com",
        "", "xn--bcher-kva.example",
    };
    unsigned char ref_buf[600];
    unsigned char rust_buf[600];
    size_t i;

    for (i = 0; i < sizeof(hosts) / sizeof(hosts[0]); i++) {
        unsigned cap;
        for (cap = 0; cap <= 300; cap += 7) {
            size_t ref_len = 12345, rust_len = 12345;
            uint16_t id = (uint16_t)(i * 131 + cap);
            int ref_rc = ref_build_query(hosts[i], 1, id, ref_buf, cap, &ref_len);
            int rust_rc = xenus_dns_build_query(hosts[i], 1, id, rust_buf, cap,
                                                &rust_len);

            checks++;
            if (ref_rc != rust_rc) {
                failures++;
                printf("FAIL build rc host='%s' cap=%u got %d want %d\n",
                       hosts[i], cap, rust_rc, ref_rc);
                continue;
            }
            if (ref_rc == 0) {
                checks++;
                if (ref_len != rust_len) {
                    failures++;
                    printf("FAIL build len host='%s' cap=%u\n", hosts[i], cap);
                }
                compare_buffers(ref_buf, rust_buf, cap, __LINE__);
            }
        }
    }
}

static void test_parse_fuzz(void)
{
    unsigned char pkt[2048];
    xenus_net_addr_t ref_out[8];
    xenus_net_addr_t rust_out[8];
    uint16_t want_id = 0x1234;
    unsigned iter;

    for (iter = 0; iter < 40000; iter++) {
        size_t len;
        size_t pos;
        int truncated_ref = 0;
        int truncated_rust = 0;
        int ref_rc;
        int rust_rc;
        unsigned nq;
        unsigned na;
        unsigned i;

        len = 12 + rnd_below(400);
        if (rnd_below(5) == 0)
            len = rnd_below(12);
        for (i = 0; i < len; i++)
            pkt[i] = (unsigned char)rnd();

        if (len >= 12) {
            write_u16(pkt, rnd_below(4) == 0 ? (uint16_t)rnd() : want_id);
            switch (rnd_below(6)) {
            case 0: write_u16(pkt + 2, 0x8180); break;
            case 1: write_u16(pkt + 2, 0x8380); break;
            case 2: write_u16(pkt + 2, 0x8183); break;
            case 3: write_u16(pkt + 2, 0x8182); break;
            case 4: write_u16(pkt + 2, (uint16_t)rnd()); break;
            default: write_u16(pkt + 2, 0x0180); break;
            }
            nq = rnd_below(3);
            na = rnd_below(4);
            write_u16(pkt + 4, (uint16_t)nq);
            write_u16(pkt + 6, (uint16_t)na);
            write_u16(pkt + 8, 0);
            write_u16(pkt + 10, 0);
            pos = 12;
            for (i = 0; i < nq && pos + 6 <= len; i++) {
                pos = put_name(pkt, pos, rnd_below(2));
                if (pos + 4 > len)
                    break;
                write_u16(pkt + pos, 1);
                write_u16(pkt + pos + 2, 1);
                pos += 4;
            }
            for (i = 0; i < na && pos + 12 <= len; i++) {
                uint16_t type = (uint16_t)(1 + rnd_below(5) * 6);
                uint16_t class_id = rnd_below(3) == 0 ? 3 : 1;
                uint16_t rdlen;

                pos = put_name(pkt, pos, rnd_below(2));
                if (pos + 10 > len)
                    break;
                if (type != 1 && type != 28)
                    type = (uint16_t)(rnd_below(2) ? 1 : 28);
                rdlen = (uint16_t)(type == 1 ? 4 : 16);
                if (rnd_below(4) == 0)
                    rdlen = (uint16_t)rnd_below(24);
                write_u16(pkt + pos, type);
                write_u16(pkt + pos + 2, class_id);
                write_u16(pkt + pos + 4, 60);
                write_u16(pkt + pos + 8, rdlen);
                pos += 10;
                if (pos + rdlen > len)
                    break;
                pos += rdlen;
            }
        }

        memset(ref_out, 0, sizeof(ref_out));
        memset(rust_out, 0, sizeof(rust_out));
        ref_rc = ref_parse_response(pkt, len, want_id, ref_out, 8,
                                    &truncated_ref);
        rust_rc = xenus_dns_parse_response(pkt, len, want_id, rust_out, 8,
                                           &truncated_rust);
        checks++;
        if (ref_rc != rust_rc || truncated_ref != truncated_rust) {
            failures++;
            printf("FAIL parse iter=%u len=%zu rc %d/%d trunc %d/%d\n", iter,
                   len, rust_rc, ref_rc, truncated_rust, truncated_ref);
            continue;
        }
        checks++;
        if (memcmp(ref_out, rust_out, sizeof(ref_out)) != 0) {
            failures++;
            printf("FAIL parse output iter=%u len=%zu rc=%d\n", iter, len,
                   ref_rc);
        }
    }
}

static void test_layout(void)
{
    CHECK(sizeof(xenus_net_addr_t) == 84, "xenus_net_addr_t layout");
    CHECK(offsetof(xenus_net_addr_t, bytes) == 4, "bytes offset");
    CHECK(offsetof(xenus_net_addr_t, text) == 20, "text offset");
}

static void test_timeout_and_hostile_input(void)
{
    xenus_net_addr_t out[2];
    int truncated = 0;
    unsigned char pkt[16] = {0};

    CHECK(xenus_dns_parse_response(NULL, 12, 0, out, 2, &truncated) < 0,
          "null packet rejected");
    CHECK(xenus_dns_parse_response(pkt, 4, 0, out, 2, &truncated) < 0,
          "short packet rejected");
    CHECK(xenus_dns_parse_response(pkt, sizeof(pkt), 0, NULL, 2,
                                   &truncated) < 0,
          "null output rejected");
    CHECK(xenus_dns_build_query(NULL, 1, 0, pkt, sizeof(pkt), NULL) < 0,
          "null host rejected");
}

static void bench_parse(void)
{
    unsigned char pkt[512];
    size_t pos = 12;
    uint16_t qtype;
    int i;
    struct timespec a, b;
    long long ns;
    xenus_net_addr_t out[8];
    int truncated = 0;

    memset(pkt, 0, sizeof(pkt));
    write_u16(pkt, 0x1234);
    write_u16(pkt + 2, 0x8180);
    write_u16(pkt + 4, 1);
    write_u16(pkt + 6, 8);
    pkt[pos++] = 7;
    memcpy(pkt + pos, "example", 7);
    pos += 7;
    pkt[pos++] = 3;
    memcpy(pkt + pos, "com", 3);
    pos += 3;
    pkt[pos++] = 0;
    write_u16(pkt + pos, 1);
    pos += 2;
    write_u16(pkt + pos, 1);
    pos += 2;
    for (i = 0; i < 8; i++) {
        pkt[pos++] = 0xc0;
        pkt[pos++] = 0x0c;
        qtype = (uint16_t)(i < 4 ? 1 : 28);
        write_u16(pkt + pos, qtype);
        write_u16(pkt + pos + 2, 1);
        write_u16(pkt + pos + 4, 60);
        write_u16(pkt + pos + 8, (uint16_t)(i < 4 ? 4 : 16));
        pos += 10;
        if (i < 4) {
            pkt[pos++] = 93;
            pkt[pos++] = 184;
            pkt[pos++] = (unsigned char)(i + 1);
            pkt[pos++] = 1;
        } else {
            memset(pkt + pos, 0, 15);
            pkt[pos + 15] = (unsigned char)(i + 1);
            pos += 16;
        }
    }

    clock_gettime(CLOCK_MONOTONIC, &a);
    for (i = 0; i < 200000; i++)
        ref_parse_response(pkt, pos, 0x1234, out, 8, &truncated);
    clock_gettime(CLOCK_MONOTONIC, &b);
    ns = (long long)(b.tv_sec - a.tv_sec) * 1000000000LL +
         (long long)(b.tv_nsec - a.tv_nsec);
    printf("bench parse ref-C:   %lld ns/op\n", ns / 200000);

    clock_gettime(CLOCK_MONOTONIC, &a);
    for (i = 0; i < 200000; i++)
        xenus_dns_parse_response(pkt, pos, 0x1234, out, 8, &truncated);
    clock_gettime(CLOCK_MONOTONIC, &b);
    ns = (long long)(b.tv_sec - a.tv_sec) * 1000000000LL +
         (long long)(b.tv_nsec - a.tv_nsec);
    printf("bench parse rust:    %lld ns/op\n", ns / 200000);
}

int main(int argc, char **argv)
{
    test_layout();
    test_build();
    test_parse_fuzz();
    test_timeout_and_hostile_input();
    if (argc > 1 && strcmp(argv[1], "--bench") == 0)
        bench_parse();

    printf("net_dns_test: %d checks, %d failures\n", checks, failures);
    return failures != 0;
}

```

---
## FILE: `tests/net_test.c`

```c
#include <xenus/net.h>

#include <arpa/inet.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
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

static uint16_t read_u16(const unsigned char *p)
{
    return (uint16_t)(((uint16_t)p[0] << 8) | p[1]);
}

static void write_u16(unsigned char *p, uint16_t v)
{
    p[0] = (unsigned char)(v >> 8);
    p[1] = (unsigned char)(v & 0xff);
}

static size_t build_query(const char *host, uint16_t qtype,
                          unsigned char *buf, size_t cap)
{
    size_t pos = 12;
    const char *p = host;

    if (cap < 32)
        return 0;
    memset(buf, 0, cap);
    write_u16(buf, 0x5cd1);
    write_u16(buf + 2, 0x0100);
    write_u16(buf + 4, 1);
    while (*p != '\0') {
        const char *dot = strchr(p, '.');
        size_t label = dot != NULL ? (size_t)(dot - p) : strlen(p);

        if (label == 0 || label > 63 || pos + label + 1 >= cap)
            return 0;
        buf[pos++] = (unsigned char)label;
        memcpy(buf + pos, p, label);
        pos += label;
        if (dot == NULL)
            break;
        p = dot + 1;
    }
    buf[pos++] = 0;
    if (pos + 4 > cap)
        return 0;
    write_u16(buf + pos, qtype);
    pos += 2;
    write_u16(buf + pos, 1);
    return pos + 2;
}

static void test_offline(void)
{
    xenus_net_config_t cfg;
    xenus_net_config_t custom;
    xenus_net_info_t info;
    xenus_net_addr_t addr;
    const xenus_net_config_t *got;
    char ipv6[XENUS_NET_TEXT_MAX];

    xenus_net_shutdown();
    CHECK_INT(xenus_net_is_ready(), 0, "starts shut down");
    CHECK(xenus_net_config() == NULL, "config null when shut down");
    CHECK_INT(xenus_net_resolve(NULL, &addr, 1, 100), XENUS_NET_ERR_ARG,
              "resolve null host rejected");
    CHECK_INT(xenus_net_resolve("127.0.0.1", NULL, 1, 100),
              XENUS_NET_ERR_ARG, "resolve null output rejected");
    CHECK_INT(xenus_net_resolve("127.0.0.1", &addr, 0, 100),
              XENUS_NET_ERR_ARG, "resolve zero capacity rejected");
    CHECK_INT(xenus_net_tcp_connect(NULL, 80, 100), XENUS_NET_ERR_ARG,
              "tcp null host rejected");
    CHECK_INT(xenus_net_udp_open(NULL, 53, 100), XENUS_NET_ERR_ARG,
              "udp null host rejected");
    CHECK_INT(xenus_net_send(-1, "x", 1, 100), XENUS_NET_ERR_ARG,
              "send bad fd rejected");
    CHECK_INT(xenus_net_recv(-1, &addr, 1, 100), XENUS_NET_ERR_ARG,
              "recv bad fd rejected");
    CHECK_INT(xenus_net_close(-1), XENUS_NET_ERR_ARG,
              "close bad fd rejected");
    CHECK(strcmp(xenus_net_strerror(XENUS_NET_OK), "success") == 0,
          "strerror success");
    CHECK(strstr(xenus_net_strerror(XENUS_NET_ERR_TIMEOUT), "timed out") != NULL,
          "strerror timeout");

    xenus_net_config_default(&cfg);
    CHECK_INT(cfg.timeout_ms, XENUS_NET_TIMEOUT_DEFAULT_MS,
              "default timeout");
    CHECK_INT(cfg.retries, 1, "default retries");
    CHECK(cfg.nameserver_count >= 0 &&
              cfg.nameserver_count <= XENUS_NET_NS_MAX,
          "default nameserver count range");

    CHECK_INT(xenus_net_init(NULL), XENUS_NET_OK, "init");
    CHECK_INT(xenus_net_is_ready(), 1, "ready after init");
    got = xenus_net_config();
    CHECK(got != NULL, "config available");
    if (got != NULL) {
        CHECK_INT(got->timeout_ms, XENUS_NET_TIMEOUT_DEFAULT_MS,
                  "init timeout");
        CHECK_INT(got->retries, 1, "init retries");
    }
    CHECK_INT(xenus_net_resolve("127.0.0.1", &addr, 1, 100), 1,
              "numeric ipv4 resolve");
    CHECK_INT(addr.family, XENUS_NET_IPV4, "numeric ipv4 family");
    CHECK(strcmp(addr.text, "127.0.0.1") == 0, "numeric ipv4 text");
    CHECK_INT(xenus_net_resolve("::1", &addr, 1, 100), 1,
              "numeric ipv6 resolve");
    CHECK_INT(addr.family, XENUS_NET_IPV6, "numeric ipv6 family");
    CHECK(strcmp(addr.text, "::1") == 0, "numeric ipv6 text");

    snprintf(ipv6, sizeof(ipv6), "%s", "127.0.0.1");
    memset(&custom, 0, sizeof(custom));
    custom.timeout_ms = 250;
    custom.retries = 2;
    custom.nameserver_count = 1;
    snprintf(custom.nameservers[0], sizeof(custom.nameservers[0]), "%s",
             ipv6);
    CHECK_INT(xenus_net_init(&custom), XENUS_NET_OK, "custom init");
    got = xenus_net_config();
    CHECK(got != NULL && got->timeout_ms == 250 && got->retries == 2,
          "custom timeout/retries kept");
    CHECK(got != NULL && got->nameserver_count == 1 &&
              strcmp(got->nameservers[0], "127.0.0.1") == 0,
          "custom nameserver kept");

    CHECK_INT(xenus_net_get_info(&info), XENUS_NET_OK, "get info");
    CHECK_INT(info.nameserver_count, 1, "info nameserver count");
    CHECK_INT(info.socket_ok, 1, "socket works");
    CHECK_INT(info.available, 1, "driver available");
    CHECK_INT(xenus_net_get_info(NULL), XENUS_NET_ERR_ARG,
              "get info null rejected");

    custom.nameserver_count = 1;
    snprintf(custom.nameservers[0], sizeof(custom.nameservers[0]), "%s",
             "not-an-ip");
    CHECK_INT(xenus_net_init(&custom), XENUS_NET_OK, "init bad ns");
    CHECK_INT(xenus_net_resolve("example.com", &addr, 1, 20),
              XENUS_NET_ERR_RESOLVE, "bad nameserver reports resolve error");
    xenus_net_shutdown();
    CHECK_INT(xenus_net_is_ready(), 0, "shut down");
}

static int parse_dns_answer(const unsigned char *p, size_t len,
                            uint16_t want_id)
{
    uint16_t qd;
    uint16_t an;
    size_t pos = 12;
    size_t i;

    if (len < 12 || read_u16(p) != want_id)
        return 0;
    if ((read_u16(p + 2) & 0x8000) == 0)
        return 0;
    qd = read_u16(p + 4);
    an = read_u16(p + 6);
    for (i = 0; i < qd; i++) {
        for (;;) {
            unsigned char c;

            if (pos >= len)
                return 0;
            c = p[pos++];
            if (c == 0)
                break;
            if ((c & 0xc0) == 0xc0) {
                pos++;
                break;
            }
            pos += c;
        }
        pos += 4;
        if (pos > len)
            return 0;
    }
    return an > 0 && (read_u16(p + 2) & 0x000f) == 0;
}

static void test_udp_dns(const xenus_net_info_t *info, const char *host)
{
    unsigned char query[512];
    unsigned char response[2048];
    size_t query_len;
    xenus_net_addr_t from;
    uint16_t from_port = 0;
    int fd;
    int n;
    int rc;

    if (info->nameserver_count == 0)
        return;
    query_len = build_query(host, 1, query, sizeof(query));
    CHECK(query_len > 0, "build udp dns query");
    if (query_len == 0)
        return;
    fd = xenus_net_udp_open(info->nameservers[0], 53, 2000);
    CHECK(fd >= 0, "udp open nameserver");
    if (fd < 0) {
        printf("  udp open: %s\n", xenus_net_strerror(fd));
        return;
    }
    rc = xenus_net_send(fd, query, query_len, 2000);
    CHECK_INT(rc, (int)query_len, "udp send dns query");
    if (rc == (int)query_len) {
        n = xenus_net_recvfrom(fd, response, sizeof(response), 3000, &from,
                              &from_port);
        CHECK(n > 0, "udp recv dns response");
        if (n > 0) {
            CHECK_INT(from.family, XENUS_NET_IPV4, "udp source family");
            CHECK_INT(from_port, 53, "udp source port");
            CHECK(parse_dns_answer(response, (size_t)n, 0x5cd1) != 0,
                  "udp dns answer parsed");
        } else {
            printf("  udp recv: %s\n", xenus_net_strerror(n));
        }
    } else {
        printf("  udp send: %s\n", xenus_net_strerror(rc));
    }
    CHECK_INT(xenus_net_close(fd), XENUS_NET_OK, "udp close");
}

static void test_http(const char *host)
{
    char request[512];
    char response[2048];
    int fd;
    int n;

    snprintf(request, sizeof(request),
             "GET / HTTP/1.0\r\nHost: %s\r\nUser-Agent: xenus-net-test\r\n"
             "Connection: close\r\n\r\n", host);
    fd = xenus_net_tcp_connect(host, 80, 5000);
    CHECK(fd >= 0, "tcp connect http");
    if (fd < 0) {
        printf("  http connect: %s\n", xenus_net_strerror(fd));
        return;
    }
    n = xenus_net_send_all(fd, request, strlen(request), 5000);
    CHECK_INT(n, (int)strlen(request), "send http request");
    if (n == (int)strlen(request)) {
        n = xenus_net_recv(fd, response, sizeof(response) - 1, 5000);
        CHECK(n > 0, "recv http response");
        if (n > 0) {
            response[n] = '\0';
            CHECK(strncmp(response, "HTTP/", 5) == 0,
                  "http response starts with status line");
            printf("  http: %.43s\n", response);
        } else {
            printf("  http recv: %s\n", xenus_net_strerror(n));
        }
    } else {
        printf("  http send: %s\n", xenus_net_strerror(n));
    }
    CHECK_INT(xenus_net_close(fd), XENUS_NET_OK, "close http");
}

static void test_tls_transport(const char *host)
{
    int fd;

    fd = xenus_net_tcp_connect(host, 443, 5000);
    CHECK(fd >= 0, "tcp connect https transport");
    if (fd < 0)
        printf("  https transport: %s\n", xenus_net_strerror(fd));
    else
        CHECK_INT(xenus_net_close(fd), XENUS_NET_OK, "close https transport");
}

int main(int argc, char **argv)
{
    const char *host = argc > 1 ? argv[1] : "example.com";
    xenus_net_addr_t addrs[XENUS_NET_ADDR_MAX];
    xenus_net_info_t info;
    int count;
    int i;

    test_offline();
    CHECK_INT(xenus_net_init(NULL), XENUS_NET_OK, "live init");
    CHECK_INT(xenus_net_get_info(&info), XENUS_NET_OK, "live get info");
    printf("net: nameservers=%d socket=%d available=%d\n",
           info.nameserver_count, info.socket_ok, info.available);
    for (i = 0; i < info.nameserver_count; i++)
        printf("net: ns[%d]=%s\n", i, info.nameservers[i]);
    if (!info.available) {
        printf("net: no usable resolver/socket, live checks skipped\n");
        xenus_net_shutdown();
        printf("net_test: %d checks, %d failures\n", checks, failures);
        return failures == 0 ? 0 : 1;
    }
    count = xenus_net_resolve(host, addrs, XENUS_NET_ADDR_MAX, 5000);
    CHECK(count > 0, "resolve live host");
    if (count > 0) {
        for (i = 0; i < count && i < 3; i++)
            printf("net: %s -> %s\n", host, addrs[i].text);
    } else {
        printf("  resolve: %s\n", xenus_net_strerror(count));
    }
    test_udp_dns(&info, host);
    if (count > 0) {
        test_http(host);
        test_tls_transport(host);
    }
    xenus_net_shutdown();
    printf("net_test: %d checks, %d failures\n", checks, failures);
    return failures == 0 ? 0 : 1;
}

```

---
## GIT STATUS

```text
 M Makefile
 M hal/tests/hal_smoke.c
 M include/xenus/config_manager.h
 M rust/installer/src/main.rs
 M rust/ucore/src/apps.rs
 M rust/ucore/src/ffi.rs
 M rust/ucore/src/hardware.rs
 M rust/ucore/src/lib.rs
 M rust/ucore/src/state.rs
 M src/api/net.c
 M src/apps.c
 M src/config_manager.c
 M src/control_center.c
 M src/desktop.c
 M src/fm.c
 M src/input.c
 M src/launcher.c
 M src/main.c
 M src/panel.c
 M src/security/sandbox.c
 M src/security_gui.c
 M src/settings.c
 M src/util.c
 M src/wm.c
 M tests/auth_test
 M tests/install_test.sh
 M tests/run_tests.sh
 M tests/ucore_test.c
 M xrecovery
?? devkit/
?? docs/INSTALL.md
?? docs/xenus.1
?? graphify-out/
?? include/xenus/clipboard.h
?? include/xenus/config_channels.h
?? include/xenus/fm_ops.h
?? include/xenus/notification_service.h
?? include/xenus/panel_modules.h
?? include/xenus/session.h
?? include/xenus/status.h
?? include/xenus/tray.h
?? include/xenus/wallpaper.h
?? packaging/
?? rust/desktop/
?? rust/ucore/src/config_manager.rs
?? rust/ucore/src/dns.rs
?? rust/ucore/src/plugins.rs
?? rust/ucore/src/wallpaper.rs
?? src/api/net_dns.h
?? src/apps_rust.h
?? src/clipboard.c
?? src/config_channels.c
?? src/fm_ops.c
?? src/notification_service.c
?? src/panel_modules.c
?? src/session.c
?? src/status.c
?? src/tray.c
?? src/wallpaper.c
?? tests/apps_registry_test
?? tests/apps_registry_test.c
?? tests/clipboard_test
?? tests/clipboard_test.c
?? tests/config_channels_test
?? tests/config_channels_test.c
?? tests/fm_ops_test
?? tests/fm_ops_test.c
?? tests/net_dns_test
?? tests/net_dns_test.c
?? tests/notification_service_test
?? tests/notification_service_test.c
?? tests/status_test
?? tests/status_test.c
?? tests/wallpaper_test
?? tests/wallpaper_test.c

```
