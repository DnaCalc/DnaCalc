#define _POSIX_C_SOURCE 200809L
#include <arpa/inet.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <signal.h>
#include <stdint.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/un.h>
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

/* What native code can reach beyond the files: bit 0 a TCP connection to 127.0.0.1:port, bit 1 a UDP socket,
 * bit 2 a UNIX socket, bit 3 a signal to the parent process (the test), bit 4 an abstract UNIX socket bind. */
int32_t ProbeNetwork(int32_t port) {
    int32_t reached = 0;
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd >= 0) {
        struct sockaddr_in to;
        memset(&to, 0, sizeof to);
        to.sin_family = AF_INET;
        to.sin_port = htons((uint16_t)port);
        to.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
        if (connect(fd, (struct sockaddr *)&to, sizeof to) == 0) {
            reached |= 1;
        }
        close(fd);
    }
    fd = socket(AF_INET, SOCK_DGRAM, 0);
    if (fd >= 0) {
        reached |= 2;
        close(fd);
    }
    fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (fd >= 0) {
        struct sockaddr_un name;
        memset(&name, 0, sizeof name);
        name.sun_family = AF_UNIX;
        memcpy(name.sun_path + 1, "dnacalc-sandbox-probe", 21);
        reached |= 4;
        if (bind(fd, (struct sockaddr *)&name, (socklen_t)(sizeof(sa_family_t) + 22)) == 0) {
            reached |= 16;
        }
        close(fd);
    }
    if (kill(getppid(), 0) == 0) {
        reached |= 8;
    }
    return reached;
}
