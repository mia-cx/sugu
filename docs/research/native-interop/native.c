/* Native half: runs the call on a worker thread and cancels it from this one. */
#include <pthread.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { WIDTH = 64, HEIGHT = 64, LEN = WIDTH * HEIGHT * 4, CANCEL_AT = 10 };

typedef struct { uint8_t *ptr; size_t len; } sugu_bytes_mut;
int32_t sugu_fn_invert(void *task, sugu_bytes_mut pixels, int32_t width, int32_t height, int32_t op);

typedef struct {
    atomic_bool cancelled;
    atomic_uint done;
    bool wait_for_cancel;
    uint8_t *pixels;
    size_t len;
    int32_t op, status;
} task;

bool sugu_task_cancelled(void *ctx, uint32_t done) {
    task *t = ctx;
    atomic_store(&t->done, done);
    /* Hold the engine mid-image until the other thread cancels, so the test cannot race. */
    while (t->wait_for_cancel && done == CANCEL_AT && !atomic_load(&t->cancelled)) {}
    return atomic_load(&t->cancelled);
}

static void *work(void *ctx) {
    task *t = ctx;
    t->status = sugu_fn_invert(t, (sugu_bytes_mut){ t->pixels, t->len }, WIDTH, HEIGHT, t->op);
    return NULL;
}

static int32_t run(uint8_t *pixels, size_t len, int32_t op, bool cancel) {
    task t = { .wait_for_cancel = cancel, .pixels = pixels, .len = len, .op = op };
    pthread_t thread;
    if (pthread_create(&thread, NULL, work, &t) != 0) abort();
    if (cancel) {
        while (atomic_load(&t.done) < CANCEL_AT) {}
        atomic_store(&t.cancelled, true);
    }
    pthread_join(thread, NULL);
    return t.status;
}

static void check(const char *what, bool ok) {
    printf("%s native: %s\n", ok ? "ok  " : "FAIL", what);
    if (!ok) exit(1);
}

int main(void) {
    uint8_t *pixels = malloc(LEN);
    if (!pixels) abort();
    memset(pixels, 10, LEN);
    check("in-place edit", run(pixels, LEN, 0, false) == 0 && pixels[0] == 245 && pixels[3] == 10
        && pixels[LEN - 2] == 245);
    check("short buffer is invalid-image (2)", run(pixels, LEN - 1, 0, false) == 2);
    check("unknown operation is unsupported (5)", run(pixels, LEN, 9, false) == 5);
    memset(pixels, 10, LEN);
    check("cancelled mid-image (14)", run(pixels, LEN, 0, true) == 14);
    check("rows before the cancel changed, rows after did not",
        pixels[(CANCEL_AT * WIDTH - 1) * 4] == 245 && pixels[CANCEL_AT * WIDTH * 4] == 10);
    check("panic is runtime (13)", run(pixels, LEN, 1, false) == 13);
    memset(pixels, 10, LEN);
    check("next call works after a panic", run(pixels, LEN, 0, false) == 0 && pixels[0] == 245);
    free(pixels);
    return 0;
}
