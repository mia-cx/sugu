/* Throwaway, single-threaded C11 runtime. Compile once per storage policy. */
#include <assert.h>
#include <malloc.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>

enum { REGION, SYSTEM, CLASSES, MIXED };
enum { PAGE = 65536, STEP = 16, MAX_SMALL = 256 };

typedef struct page {
    struct page *prev;
    size_t used;
    _Alignas(max_align_t) unsigned char data[];
} page;

typedef struct slot { struct slot *next; } slot;
typedef struct { page *pages; slot *free; } pool;
static pool owned[MAX_SMALL / STEP + 1], scratch;

typedef struct {
    size_t live, peak, backing, peak_backing, slack, copies, drops, dead;
} counters;
static counters bytes;

#ifdef METER
#define COUNT(...) do { __VA_ARGS__; } while (0)
#else
#define COUNT(...) ((void)0)
#endif

static void *reserve(size_t n) {
    void *p = malloc(n);
    if (!p) abort();
    COUNT(bytes.backing += malloc_usable_size(p);
          if (bytes.backing > bytes.peak_backing) bytes.peak_backing = bytes.backing);
    return p;
}

static void release(void *p) {
    COUNT(bytes.backing -= malloc_usable_size(p));
    free(p);
}

static void *bump(pool *s, size_t width) {
    page *p = s->pages;
    if (!p || p->used + width > PAGE - sizeof(page)) {
        size_t n = sizeof(page) + width;
        p = reserve(n > PAGE ? n : PAGE);
        p->prev = s->pages;
        p->used = 0;
        s->pages = p;
    }
    void *result = p->data + p->used;
    p->used += width;
    return result;
}

static void clear(pool *s) {
    while (s->pages) {
        page *p = s->pages;
        s->pages = p->prev;
        release(p);
    }
    s->free = NULL;
}

static size_t width(size_t n) { return (n + STEP - 1) / STEP * STEP; }

/* Lifetime and layout are constants at the generated call site. */
static void *sugu_new(size_t n, bool local) {
    COUNT(bytes.live += n;
          if (bytes.live > bytes.peak) bytes.peak = bytes.live);
    if (MODE == REGION || (MODE == MIXED && local)) {
        COUNT(bytes.slack += width(n) - n);
        return bump(local ? &scratch : &owned[0], width(n));
    }
    if (MODE == CLASSES && n <= MAX_SMALL) {
        pool *s = &owned[width(n) / STEP];
        COUNT(bytes.slack += width(n) - n);
        if (!s->free) return bump(s, width(n));
        slot *p = s->free;
        s->free = p->next;
        return p;
    }
    void *p = reserve(n);
    COUNT(bytes.slack += malloc_usable_size(p) - n);
    return p;
}

static void sugu_drop(void *p, size_t n) {
    COUNT(assert(bytes.live >= n); bytes.live -= n; bytes.drops++);
    if (MODE == REGION) {
        COUNT(bytes.dead += width(n); bytes.slack -= width(n) - n);
    } else if (MODE == CLASSES && n <= MAX_SMALL) {
        pool *s = &owned[width(n) / STEP];
        slot *item = p;
        item->next = s->free;
        s->free = item;
        COUNT(bytes.slack -= width(n) - n);
    } else {
        COUNT(bytes.slack -= malloc_usable_size(p) - n);
        release(p);
    }
}

/* One frame of plain nodes, all dead. Keep one scratch page for the next. */
static void sugu_reset(size_t count, size_t n) {
    (void)count;
    (void)n;
    COUNT(bytes.live -= count * n; bytes.slack -= count * (width(n) - n);
          bytes.drops += count);
    assert(scratch.pages && !scratch.pages->prev);
    scratch.pages->used = 0;
}

static void sugu_finish(void) {
    clear(&scratch);
    for (size_t i = 0; i <= MAX_SMALL / STEP; i++) clear(&owned[i]);
    assert(!bytes.live && !bytes.backing && !bytes.slack);
}
