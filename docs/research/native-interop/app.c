/* C in the shape host/src/emit_c.rs emits: one statement per IR statement, locals named l0, l1.
 * The declarations at the top are what a binding generator would write. */
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct { uint8_t *data; size_t len; uint32_t width; uint32_t height; } dth_pixels;
typedef struct { void *ctx; uint32_t (*poll)(void *ctx, uint32_t done, uint32_t total); } dth_control;
uint32_t dth_apply(const dth_pixels *pixels, uint32_t op, const dth_control *control);

/* Supplied by the platform half of the Sugu runtime: native.c, or web.mjs through an import. */
bool sugu_task_cancelled(void *task, uint32_t done);

typedef struct { uint8_t *ptr; size_t len; } sugu_bytes_mut;

static uint32_t sugu_poll(void *ctx, uint32_t done, uint32_t total) {
    (void)total;
    return sugu_task_cancelled(ctx, done);
}

/* fn invert(pixels: &mut Bytes, width: Int, height: Int, op: Int) -> Int */
int32_t sugu_fn_invert(void *task, sugu_bytes_mut l0, int32_t l1, int32_t l2, int32_t l3) {
    int32_t l4 = 0; /* status */
    bool l5 = false;
    l5 = (l1 < 0) || (l2 < 0) || (l3 < 0);
    if (l5) {
        return 2;
    }
    dth_pixels t0 = { l0.ptr, l0.len, (uint32_t)l1, (uint32_t)l2 };
    dth_control t1 = { task, sugu_poll };
    l4 = (int32_t)dth_apply(&t0, (uint32_t)l3, &t1);
    return l4;
}

#ifdef __wasm__
/* Linked Wasm: Sugu's own storage, seen by Rust and by JavaScript at the same address. */
static uint8_t image[64 * 64 * 4];
__attribute__((export_name("image"))) uint8_t *sugu_image(void) { return image; }
__attribute__((export_name("invert"))) int32_t sugu_invert(int32_t width, int32_t height, int32_t op) {
    return sugu_fn_invert(NULL, (sugu_bytes_mut){ image, sizeof image }, width, height, op);
}
#endif
