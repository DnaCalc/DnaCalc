#define _POSIX_C_SOURCE 200809L
#include <fcntl.h>
#include <stdint.h>
#include <unistd.h>

static int can_open(const char *path, int flags) {
    int fd = open(path, flags, 0600);
    if (fd < 0) {
        return 0;
    }
    close(fd);
    return 1;
}

int32_t ProbeMounts(const char *read_only, const char *writable, const char *outside) {
    return can_open(read_only, O_RDONLY)
        | (can_open(read_only, O_WRONLY | O_TRUNC) << 1)
        | (can_open(writable, O_WRONLY | O_CREAT) << 2)
        | (can_open(outside, O_RDONLY) << 3)
        | ((truncate(outside, 0) == 0) << 4)
        | ((fcntl(254, F_GETFD) >= 0) << 5);
}
