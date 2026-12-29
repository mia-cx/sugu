/* Floyd-Steinberg over an RGBA image, in raster order, on one thread.
 *
 *   dither MODE HEIGHT
 *
 * MODE 2 rounds each channel to 0 or 255. MODE 16 picks the nearest of 16
 * palette colours by squared RGB distance. The width is always 4096, so a
 * smaller HEIGHT gives slow engines a shorter run with the same work per pixel.
 * The clock covers the dither loop only, not start-up, compilation or setup.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

enum { WIDTH = 4096, MAX_HEIGHT = 4096 };

static uint8_t image[WIDTH * MAX_HEIGHT * 4];
/* Errors in sixteenths, with one spare pixel at each end of the row. */
static int32_t error_rows[2][(WIDTH + 2) * 3];
static int32_t palette[16][3];

static void fill_image(int height) {
    uint32_t noise = 1;
    for (int y = 0; y < height; y++)
        for (int x = 0; x < WIDTH; x++) {
            uint8_t *p = &image[(y * WIDTH + x) * 4];
            noise = noise * 1664525u + 1013904223u;
            p[0] = (uint8_t)(x >> 4);
            p[1] = (uint8_t)(y >> 4);
            p[2] = (uint8_t)(((x + y) >> 5) ^ (noise >> 28));
            p[3] = 255;
        }
    for (int i = 0; i < 16; i++)
        for (int c = 0; c < 3; c++)
            palette[i][c] = (i >> c & 1) ? 255 : (i & 8) ? 96 : 0;
}

static inline int32_t clamp_byte(int32_t v) { return v < 0 ? 0 : v > 255 ? 255 : v; }

static void dither(int mode, int height) {
    for (int y = 0; y < height; y++) {
        int32_t *here = error_rows[y & 1], *below = error_rows[(y + 1) & 1];
        for (int i = 0; i < (WIDTH + 2) * 3; i++) below[i] = 0;
        for (int x = 0; x < WIDTH; x++) {
            uint8_t *p = &image[(y * WIDTH + x) * 4];
            int32_t want[3], got[3];
            for (int c = 0; c < 3; c++)
                want[c] = clamp_byte(p[c] + (here[(x + 1) * 3 + c] >> 4));
            if (mode == 2) {
                for (int c = 0; c < 3; c++) got[c] = want[c] < 128 ? 0 : 255;
            } else {
                int32_t best = INT32_MAX, pick = 0;
                for (int i = 0; i < 16; i++) {
                    int32_t r = want[0] - palette[i][0];
                    int32_t g = want[1] - palette[i][1];
                    int32_t b = want[2] - palette[i][2];
                    int32_t distance = r * r + g * g + b * b;
                    if (distance < best) { best = distance; pick = i; }
                }
                for (int c = 0; c < 3; c++) got[c] = palette[pick][c];
            }
            for (int c = 0; c < 3; c++) {
                int32_t e = want[c] - got[c];
                p[c] = (uint8_t)got[c];
                here[(x + 2) * 3 + c] += e * 7;
                below[x * 3 + c] += e * 3;
                below[(x + 1) * 3 + c] += e * 5;
                below[(x + 2) * 3 + c] += e;
            }
        }
    }
}

int main(int argc, char **argv) {
    int mode = argc > 1 ? atoi(argv[1]) : 2;
    int height = argc > 2 ? atoi(argv[2]) : MAX_HEIGHT;
    if ((mode != 2 && mode != 16) || height < 1 || height > MAX_HEIGHT) {
        fprintf(stderr, "usage: dither 2|16 [1..4096]\n");
        return 2;
    }
    fill_image(height);
    struct timespec start, end;
    clock_gettime(CLOCK_MONOTONIC, &start);
    dither(mode, height);
    clock_gettime(CLOCK_MONOTONIC, &end);
    uint32_t hash = 2166136261u;
    for (int i = 0; i < height * WIDTH * 4; i++) hash = (hash ^ image[i]) * 16777619u;
    double ms = (double)(end.tv_sec - start.tv_sec) * 1e3 + (double)(end.tv_nsec - start.tv_nsec) / 1e6;
    printf("%d %d %.1f %08x\n", mode, height, ms, hash);
    return 0;
}
