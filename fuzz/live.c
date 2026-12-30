/* Loaded into a finished program with LD_PRELOAD. Counts what it allocates and frees,
   and writes to the file `live` how many allocations are still in use. The last 65,536
   freed ones are filled with a pattern and kept, so writing to one of those or freeing
   it again is noticed as well. Needs glibc. */
#include <fcntl.h>
#include <malloc.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

void *__libc_malloc(size_t);
void __libc_free(void *);

enum { PATTERN = 0xDB, KEPT = 1 << 16 };
static long live;
static unsigned char *kept[KEPT];
static size_t frees;

static int changed(const unsigned char *p) {
    for (size_t i = 0, n = malloc_usable_size((void *)p); i < n; i++)
        if (p[i] != PATTERN) return 1;
    return 0;
}

static void finish(const char *format, long number) {
    char text[64];
    int length = snprintf(text, sizeof text, format, number);
    int file = open("live", O_WRONLY | O_CREAT | O_TRUNC, 0600);
    if (file < 0 || write(file, text, (size_t)length) != length) _exit(99);
}

void *malloc(size_t n) {
    void *p = __libc_malloc(n);
    if (p) live++;
    return p;
}

void *calloc(size_t n, size_t size) {
    size_t bytes;
    if (__builtin_mul_overflow(n, size, &bytes)) return NULL;
    void *p = malloc(bytes);
    return p ? memset(p, 0, bytes) : NULL;
}

static long wrong;

void free(void *p) {
    if (!p) return;
    for (size_t i = 0; i < KEPT && kept[i]; i++)
        if (kept[i] == p) {
            wrong++;
            return;
        }
    live--;
    memset(p, PATTERN, malloc_usable_size(p));
    /* The oldest makes room. */
    unsigned char **slot = &kept[frees++ % KEPT];
    if (*slot) {
        wrong += changed(*slot);
        __libc_free(*slot);
    }
    *slot = p;
}

void *realloc(void *p, size_t n) {
    if (n == 0) {
        free(p);
        return NULL;
    }
    /* Always moves, so an old address is never right by luck. */
    void *next = malloc(n);
    if (next && p) {
        size_t old = malloc_usable_size(p);
        memcpy(next, p, old < n ? old : n);
        free(p);
    }
    return next;
}

__attribute__((destructor)) static void report(void) {
    for (size_t i = 0; i < KEPT && kept[i]; i++) wrong += changed(kept[i]);
    if (wrong)
        finish("%ld times, freed memory was changed or freed again", wrong);
    else if (live)
        finish("%ld allocations are still in use", live);
    else
        finish("", 0);
}
