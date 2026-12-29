#define _POSIX_C_SOURCE 200809L
#include "store.h"
#include <inttypes.h>
#include <stdio.h>
#include <string.h>
#include <time.h>

extern size_t heap_bytes(void);
static uint64_t *samples;
static size_t ops;

static uint64_t now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (uint64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}

static int order(const void *a, const void *b) {
    uint64_t x = *(const uint64_t *)a;
    uint64_t y = *(const uint64_t *)b;
    return (x > y) - (x < y);
}

/* Pause with the last result still live for the parent to read RSS. */
static void report(uint64_t hash) {
    printf("%" PRIu64 " %zu 0 0 %zu %zu %zu %zu %zu %zu %zu %zu\n", hash,
           heap_bytes(), bytes.live, bytes.peak, bytes.backing, bytes.peak_backing,
           bytes.slack, bytes.copies, bytes.drops, bytes.dead);
    fflush(stdout);
    getchar();
    qsort(samples, ops, sizeof(*samples), order);
    size_t tail = (ops + 99) / 100;
    uint64_t total = 0, slow = 0;
    for (size_t i = 0; i < ops; i++) {
        total += samples[i];
        if (i >= ops - tail) slow += samples[i];
    }
    printf("%.2f %" PRIu64 " %.2f\n", (double)total / ops, samples[ops - 1 - ops/100],
           (double)slow / tail);
}

enum { TILE = 256 * 256 * 4, TILES = 16, HISTORY = 8, KEYS = 1024, VALUE = 96 };
typedef struct { size_t index; unsigned char *before; } change;

static void sugu_fn_image(void) {
    unsigned char *doc[TILES];
    change ring[HISTORY] = {0};
    for (size_t i = 0; i < TILES; i++) {
        doc[i] = sugu_new(TILE, false);
        memset(doc[i], (int)i, TILE);
    }
    for (size_t i = 0; i < ops; i++) {
        uint64_t start = now();
        size_t k = i % TILES;
        unsigned char *draft = sugu_new(TILE, false);
        memcpy(draft, doc[k], TILE);
        COUNT(bytes.copies += TILE);
        draft[(i * 17 % (TILE / 4)) * 4] ^= 255;
        unsigned char *old = doc[k];
        doc[k] = draft;
        change evicted = ring[i % HISTORY];
        ring[i % HISTORY] = (change){k, old};
        if (evicted.before) sugu_drop(evicted.before, TILE);
        samples[i] = now() - start;
    }
    uint64_t hash = 0;
    for (size_t j = 0; j < TILES + HISTORY; j++) {
        unsigned char *p = j < TILES ? doc[j] : ring[j - TILES].before;
        if (j >= TILES) hash += ring[j - TILES].index;
        for (size_t b = 0; b < TILE; b++) hash += p[b];
    }
    report(hash);
    for (size_t j = 0; j < HISTORY; j++) sugu_drop(ring[j].before, TILE);
    for (size_t j = 0; j < TILES; j++) sugu_drop(doc[j], TILE);
}

static void sugu_fn_map(void) {
    unsigned char *map[KEYS];
    for (size_t j = 0; j < KEYS; j++) {
        map[j] = sugu_new(VALUE, false);
        memset(map[j], 0, VALUE);
    }
    uint64_t hash = 0;
    for (size_t i = 0; i < ops; i++) {
        uint64_t start = now();
        size_t key = i * 31 % KEYS;
        unsigned char *next = sugu_new(VALUE, false);
        memset(next, (unsigned char)i, VALUE);
        unsigned char *old = map[key];
        map[key] = next;
        hash += old[i % VALUE];
        sugu_drop(old, VALUE);
        samples[i] = now() - start;
    }
    for (size_t j = 0; j < KEYS; j++) hash += map[j][0];
    report(hash);
    for (size_t j = 0; j < KEYS; j++) sugu_drop(map[j], VALUE);
}

enum { LINES = 64, LINE = 2048 };
typedef struct { unsigned char *lines[LINES]; } document;

static document *sugu_fn_edit(document *prev, size_t i) {
    document *doc = sugu_new(sizeof(*doc), false);
    for (size_t j = 0; j < LINES; j++) {
        doc->lines[j] = sugu_new(LINE, false);
        if (prev) {
            memcpy(doc->lines[j], prev->lines[j], LINE);
            COUNT(bytes.copies += LINE);
        } else memset(doc->lines[j], (int)j, LINE);
    }
    doc->lines[i % LINES][0] = (unsigned char)i;
    return doc;
}

static void drop_doc(document *doc) {
    for (size_t j = LINES; j != 0; j--) sugu_drop(doc->lines[j-1], LINE);
    sugu_drop(doc, sizeof(*doc));
}

static void sugu_fn_leaf(void) {
    uint64_t *labels = sugu_new(ops * sizeof(*labels), false);
    document *doc = sugu_fn_edit(NULL, 0);
    for (size_t i = 0; i < ops; i++) {
        uint64_t start = now();
        document *next = sugu_fn_edit(doc, i);
        memcpy(&labels[i], doc->lines[i % LINES], sizeof(*labels));
        COUNT(bytes.copies += sizeof(*labels));
        document *old = doc;
        doc = next;
        drop_doc(old);
        samples[i] = now() - start;
    }
    uint64_t hash = 0;
    for (size_t i = 0; i < ops; i++) hash += labels[i];
    for (size_t j = 0; j < LINES; j++)
        for (size_t k = 0; k < LINE; k++) hash += doc->lines[j][k];
    report(hash);
    drop_doc(doc);
    sugu_drop(labels, ops * sizeof(*labels));
}

typedef struct { uint64_t key, start, end; } symbol;

static void insert(symbol *table, size_t cap, symbol item) {
    size_t j = (item.key * 2654435761u) % cap;
    while (table[j].key) j = (j + 1) % cap;
    table[j] = item;
}

static symbol *empty(size_t cap) {
    symbol *p = sugu_new(cap * sizeof(symbol), false);
    memset(p, 0, cap * sizeof(symbol));
    return p;
}

static void sugu_fn_symbols(void) {
    size_t cap = 16;
    symbol *map = empty(cap);
    for (size_t i = 0; i < ops; i++) {
        uint64_t start = now();
        if (i == cap / 2) {
            symbol *next = empty(2 * cap);
            for (size_t j = 0; j < cap; j++)
                if (map[j].key) insert(next, 2 * cap, map[j]);
            COUNT(bytes.copies += i * sizeof(symbol));
            symbol *old = map;
            map = next;
            sugu_drop(old, cap * sizeof(symbol));
            cap *= 2;
        }
        insert(map, cap, (symbol){i + 1, i * 3, i * 3 + 2});
        samples[i] = now() - start;
    }
    uint64_t hash = 0;
    for (size_t i = 0; i < cap; i++) hash += map[i].key * i + map[i].start + map[i].end;
    report(hash);
    sugu_drop(map, cap * sizeof(symbol));
}

typedef struct expr { struct expr *inner; uint64_t start, end; } expr;

static void sugu_fn_tree(void) {
    expr *root = NULL;
    for (size_t i = 0; i < ops; i++) {
        uint64_t start = now();
        expr *parent = sugu_new(sizeof(expr), false);
        *parent = (expr){root, i, i + 1};
        root = parent;
        samples[i] = now() - start;
    }
    uint64_t hash = 0;
    for (expr *p = root; p; p = p->inner) hash += p->start + p->end;
    report(hash);
    while (root) {
        expr *old = root;
        root = root->inner;
        sugu_drop(old, sizeof(expr));
    }
}

enum { NODES = 1000 };
typedef struct element { struct element *left, *right; uint64_t id, style; } element;

static element *sugu_fn_build(size_t i, size_t frame) {
    if (i > NODES) return NULL;
    element *p = sugu_new(sizeof(element), true);
    p->id = i;
    p->style = i ^ frame;
    p->left = sugu_fn_build(2 * i, frame);
    p->right = sugu_fn_build(2 * i + 1, frame);
    return p;
}

static uint64_t sugu_fn_draw(element *p) {
    if (!p) return 0;
    uint64_t a = sugu_fn_draw(p->left);
    uint64_t b = sugu_fn_draw(p->right);
    return a + b + p->id * p->style;
}

static void drop_ui(element *p) {
    if (!p) return;
    drop_ui(p->right);
    drop_ui(p->left);
    sugu_drop(p, sizeof(*p));
}

static void sugu_fn_ui(void) {
    uint64_t hash = 0;
    for (size_t i = 0; i < ops; i++) {
        uint64_t start = now();
        element *tree = sugu_fn_build(1, i);
        hash += sugu_fn_draw(tree);
        if (MODE == MIXED || MODE == REGION) sugu_reset(NODES, sizeof(element));
        else drop_ui(tree);
        samples[i] = now() - start;
    }
    report(hash);
}

int main(int argc, char **argv) {
    assert(argc == 3);
    ops = strtoul(argv[2], NULL, 10);
    assert(ops >= HISTORY && ops <= 1000000);
    samples = calloc(ops, sizeof(*samples));
    assert(samples);
    if (!strcmp(argv[1], "image")) sugu_fn_image();
    else if (!strcmp(argv[1], "map")) sugu_fn_map();
    else if (!strcmp(argv[1], "leaf")) sugu_fn_leaf();
    else if (!strcmp(argv[1], "symbols")) sugu_fn_symbols();
    else if (!strcmp(argv[1], "tree")) sugu_fn_tree();
    else if (!strcmp(argv[1], "ui")) sugu_fn_ui();
    else abort();
    sugu_finish();
    free(samples);
}
