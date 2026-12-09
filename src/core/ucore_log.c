/*
 * UCore variadic logging shim.
 *
 * Stable Rust cannot define a C variadic function, so this one boundary keeps
 * its C signature.  It only formats the caller's arguments into the fixed
 * 192-byte record; sequence numbers, timestamps, ring storage and retrieval
 * are implemented by the Rust runtime (xenus_core_log_write).
 */
#include <xenus/ucore.h>

#include <stdarg.h>
#include <stdio.h>

void xenus_core_log_write(int level, const char *text);

void xenus_core_log(int level, const char *fmt, ...)
{
    char text[192];
    va_list ap;

    va_start(ap, fmt);
    vsnprintf(text, sizeof(text), fmt ? fmt : "", ap);
    va_end(ap);
    xenus_core_log_write(level, text);
}
