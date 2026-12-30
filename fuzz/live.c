/* Loaded into a finished program with LD_PRELOAD. Counts what it allocates and frees,
   and writes at the end how many allocations are still in use. Needs glibc. */
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

void *__libc_malloc(size_t);
void *__libc_calloc(size_t, size_t);
void *__libc_realloc(void *, size_t);
void __libc_free(void *);

static long live;

static void *count(void *p) {
    if (p) live++;
    return p;
}

void *malloc(size_t n) { return count(__libc_malloc(n)); }
void *calloc(size_t n, size_t size) { return count(__libc_calloc(n, size)); }

void free(void *p) {
    if (p) live--;
    __libc_free(p);
}

void *realloc(void *p, size_t n) {
    if (!p) return malloc(n);
    if (n == 0) {
        free(p);
        return NULL;
    }
    return __libc_realloc(p, n);
}

__attribute__((destructor)) static void report(void) {
    char text[32];
    int length = snprintf(text, sizeof text, "%ld", live);
    int file = open(getenv("SUGU_LIVE"), O_WRONLY | O_CREAT | O_TRUNC, 0600);
    if (file < 0 || write(file, text, (size_t)length) != length) _exit(99);
}
