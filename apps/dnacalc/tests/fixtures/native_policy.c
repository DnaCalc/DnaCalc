#include <errno.h>
#include <stdint.h>

#ifndef FACTOR
#define FACTOR 2
#endif

int32_t Twice(int32_t value) {
    errno = 1234;
    return value * FACTOR;
}
