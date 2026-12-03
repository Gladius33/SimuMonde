/* Test-only Linux seam, preloaded only in an owned temporary CLI child. */
#define _GNU_SOURCE
#include <fcntl.h>
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/syscall.h>
#include <unistd.h>

static void stop_owned_stage(int fd, const char *phase) {
    const char *wanted = getenv("SIMUMONDE_TEST_STAGE_PHASE");
    const char *directory = getenv("SIMUMONDE_TEST_STAGE_DIR");
    const char *marker = getenv("SIMUMONDE_TEST_STAGE_MARKER");
    if (!wanted || !directory || !marker || strcmp(wanted, phase)) return;
    char link[64], actual[PATH_MAX], expected[PATH_MAX];
    snprintf(link, sizeof link, "/proc/self/fd/%d", fd);
    int len = snprintf(expected, sizeof expected, "%s/.simumonde-stage-%ld-0",
        directory, (long)getpid());
    if (len < 0 || (size_t)len >= sizeof expected) return;
    ssize_t found = readlink(link, actual, sizeof actual);
    if (found != len || memcmp(actual, expected, (size_t)len)) return;
    const int ready = open(marker, O_CREAT | O_EXCL | O_WRONLY, 0600);
    if (ready < 0) _exit(97);
    close(ready);
    for (;;) pause();
}

ssize_t write(int fd, const void *buf, size_t count) {
    const ssize_t out = syscall(SYS_write, fd, buf, count);
    if (out == 4 && lseek(fd, 0, SEEK_CUR) == 12) stop_owned_stage(fd, "header");
    return out;
}

int fsync(int fd) {
    const int out = (int)syscall(SYS_fsync, fd);
    if (out == 0) stop_owned_stage(fd, "synced");
    return out;
}
