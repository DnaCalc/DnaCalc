/* The C library's headers since glibc 2.38 give these functions new names that older systems do not have. The Linux
 * host uses nothing of what changed (binary numbers such as 0b11), so it takes the old ones and runs from glibc 2.34 on.
 * Compiled without _GNU_SOURCE, so that the names below are the old functions. */
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>

#define HIDDEN __attribute__((visibility("hidden")))

HIDDEN long __isoc23_strtol(const char *text, char **end, int base) { return strtol(text, end, base); }

HIDDEN int __isoc23_sscanf(const char *text, const char *format, ...)
{
    va_list values;
    va_start(values, format);
    int read = vsscanf(text, format, values);
    va_end(values);
    return read;
}
