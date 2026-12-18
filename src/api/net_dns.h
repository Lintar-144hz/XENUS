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
