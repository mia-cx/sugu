// Count all backing requested by the generated program until it calls free,
// even if no Sugu variable can reach it. The counter's own header is separate.
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>

typedef union { max_align_t align; size_t bytes; } Header;
static size_t buffers, peak_buffers, live, peak, checkpoints[2], lines;
static size_t allocations_between_lines;

static void *grow(void *old, size_t bytes) {
    if (getenv("FAIL_GROW")) return NULL;
    Header *header = old ? (Header *)old - 1 : NULL;
    size_t previous = old ? header->bytes : 0;
    Header *next = realloc(header, sizeof *next + bytes);
    if (!next) return NULL;
    if (lines == 1) allocations_between_lines++;
    if (!previous && ++buffers > peak_buffers) peak_buffers = buffers;
    next->bytes = bytes;
    live = live - previous + bytes;
    if (live > peak) peak = live;
    return next + 1;
}

static void release(void *old) {
    if (!old) return;
    Header *header = (Header *)old - 1;
    live -= header->bytes;
    buffers--;
    free(header);
}

// The undo example prints its first two lines before consuming history.
static int record(int ch, FILE *file) {
    if (ch == '\n' && lines < 2) checkpoints[lines++] = live;
    return fputc(ch, file);
}

#define fputc record
#define malloc(bytes) grow(NULL, bytes)
#define realloc grow
#define free release
#define main run_sugu
#include "program.c"
#undef main

_Static_assert(sizeof(void *) != 8 || sizeof(sugu_str) == 16, "String layout");

int main(int argc, char **argv) {
    int status = run_sugu(argc, argv);
    fprintf(stderr, "%zu %zu %zu %zu %zu\n", peak_buffers, checkpoints[0], checkpoints[1], peak,
            allocations_between_lines);
    return status || buffers || live;
}
