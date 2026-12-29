/* Startup time and memory of a program: footprint RUNS PROGRAM.
   Memory is read from the kernel at the moment the program exits, so it is
   what a small program holds once started. */
#define _GNU_SOURCE
#include <fcntl.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ptrace.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static void quiet(void) {
    int null = open("/dev/null", O_WRONLY);
    dup2(null, 1);
    dup2(null, 2);
}

static int by_value(const void *a, const void *b) {
    double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}

int main(int argc, char **argv) {
    if (argc != 3) return 2;
    int runs = atoi(argv[1]), status;
    double *ms = malloc(sizeof *ms * runs);
    for (int i = 0; i < runs; i++) {
        struct timespec a, b;
        clock_gettime(CLOCK_MONOTONIC, &a);
        pid_t pid = vfork();
        if (pid == 0) {
            quiet();
            execl(argv[2], argv[2], (char *)NULL);
            _exit(127);
        }
        waitpid(pid, &status, 0);
        clock_gettime(CLOCK_MONOTONIC, &b);
        if (status) return 1;
        ms[i] = (b.tv_sec - a.tv_sec) * 1e3 + (b.tv_nsec - a.tv_nsec) / 1e6;
    }
    qsort(ms, runs, sizeof *ms, by_value);

    pid_t pid = fork();
    if (pid == 0) {
        quiet();
        ptrace(PTRACE_TRACEME, 0, 0, 0);
        execl(argv[2], argv[2], (char *)NULL);
        _exit(127);
    }
    waitpid(pid, &status, 0);
    ptrace(PTRACE_SETOPTIONS, pid, 0, PTRACE_O_TRACEEXIT);
    int sig = 0;
    while (ptrace(PTRACE_CONT, pid, 0, sig), waitpid(pid, &status, 0) == pid && !WIFEXITED(status)) {
        if (status >> 8 == (SIGTRAP | PTRACE_EVENT_EXIT << 8)) break;
        sig = WSTOPSIG(status) == SIGTRAP ? 0 : WSTOPSIG(status);
    }
    char path[64], line[256];
    long rss = 0, dirty = 0, n;
    snprintf(path, sizeof path, "/proc/%d/smaps_rollup", pid);
    FILE *maps = fopen(path, "r");
    while (maps && fgets(line, sizeof line, maps)) {
        if (sscanf(line, "Rss: %ld", &n) == 1) rss = n;
        if (sscanf(line, "Private_Dirty: %ld", &n) == 1) dirty = n;
    }
    ptrace(PTRACE_CONT, pid, 0, 0);
    printf("start %.2f ms (fastest %.2f), resident %ld KB, private %ld KB\n", ms[runs / 2], ms[0], rss, dirty);
    return 0;
}
