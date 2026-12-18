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
