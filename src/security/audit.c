#define _DEFAULT_SOURCE
/*
 * XENUS Security Center - audit ring.  Short metadata only, never file
 * contents or credentials.  All-time per-event counters survive ring
 * rotation.
 */
#include <xenus/security.h>

#include "security_internal.h"

#include <stdio.h>
#include <string.h>

static xenus_audit_entry_t ring[XENUS_AUDIT_RING];
static size_t ring_len;
static size_t ring_head;
static uint32_t totals[XENUS_AUDIT_EVENT_COUNT];

static const char *const event_names[XENUS_AUDIT_EVENT_COUNT] = {
    "UNKNOWN",
    "POLICY_CHANGED",
    "TRUST_CHANGED",
    "PERMISSION_CHANGED",
    "CAPABILITY_DENIED",
    "CAPABILITY_GRANTED",
    "POLICY_DENIED",
    "PROCESS_BLOCKED",
    "PROCESS_RESTRICTED",
    "SANDBOX_CREATED",
    "SANDBOX_FAILED",
    "PLUGIN_REJECTED",
    "PLUGIN_TRUSTED",
    "TRUST_REQUIRED",
    "FEATURE_UNAVAILABLE"
};

static int event_ok(int event)
{
    return event > 0 && event < XENUS_AUDIT_EVENT_COUNT;
}

const char *xenus_audit_event_name(int event)
{
    if (!event_ok(event))
        return "UNKNOWN";
    return event_names[event];
}

int xenus_audit_log(int event, const char *subject, int risk,
                    const char *detail)
{
    xenus_audit_entry_t *slot;

    if (!event_ok(event))
        return XENUS_ERR_ARG;
    if (risk < 0)
        risk = 0;
    if (risk > 100)
        risk = 100;
    if (ring_len == XENUS_AUDIT_RING) {
        slot = &ring[ring_head];
        ring_head = (ring_head + 1) % XENUS_AUDIT_RING;
    } else {
        slot = &ring[(ring_head + ring_len) % XENUS_AUDIT_RING];
        ring_len++;
    }
    memset(slot, 0, sizeof(*slot));
    slot->time_ms = xenus_event_now_ms();
    slot->event = (int16_t)event;
    slot->risk = (int16_t)risk;
    snprintf(slot->subject, sizeof(slot->subject), "%.*s",
             (int)(sizeof(slot->subject) - 1), subject ? subject : "-");
    snprintf(slot->detail, sizeof(slot->detail), "%.*s",
             (int)(sizeof(slot->detail) - 1), detail ? detail : "");
    totals[event]++;

    switch (event) {
    case XENUS_AUDIT_PROCESS_BLOCKED:
    case XENUS_AUDIT_SANDBOX_FAILED:
    case XENUS_AUDIT_PLUGIN_REJECTED:
    case XENUS_AUDIT_CAPABILITY_DENIED:
    case XENUS_AUDIT_POLICY_DENIED:
    case XENUS_AUDIT_TRUST_REQUIRED:
    case XENUS_AUDIT_FEATURE_UNAVAILABLE:
        xenus_logf(XENUS_LOG_WARN, "security: %s %s (%.48s)",
                   event_names[event], slot->subject, slot->detail);
        break;
    case XENUS_AUDIT_TRUST_CHANGED:
    case XENUS_AUDIT_POLICY_CHANGED:
    case XENUS_AUDIT_PERMISSION_CHANGED:
    case XENUS_AUDIT_CAPABILITY_GRANTED:
    case XENUS_AUDIT_PROCESS_RESTRICTED:
    case XENUS_AUDIT_SANDBOX_CREATED:
    case XENUS_AUDIT_PLUGIN_TRUSTED:
        xenus_logf(XENUS_LOG_INFO, "security: %s %s (%.48s)",
                   event_names[event], slot->subject, slot->detail);
        break;
    default:
        break;
    }
    return XENUS_OK;
}

int xenus_audit_count(void)
{
    return (int)ring_len;
}

int xenus_audit_get(int index, xenus_audit_entry_t *out)
{
    if (!out || index < 0 || (size_t)index >= ring_len)
        return XENUS_ERR_NOT_FOUND;
    *out = ring[(ring_head + (size_t)index) % XENUS_AUDIT_RING];
    return XENUS_OK;
}

uint32_t xenus_audit_total(int event)
{
    if (!event_ok(event))
        return 0;
    return totals[event];
}

int xenus_audit_clear(void)
{
    memset(ring, 0, sizeof(ring));
    memset(totals, 0, sizeof(totals));
    ring_len = 0;
    ring_head = 0;
    return XENUS_OK;
}
