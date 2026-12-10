#include <errno.h>
#include <stdint.h>

int32_t Twice(int32_t value) {
    errno = 1234;
    return value * 2;
}
