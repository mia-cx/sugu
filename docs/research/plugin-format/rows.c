// Linux, Wasmtime C API. Build and method in ../plugin-format.md.
#include <err.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
#include <wasmtime.h>

enum { height = 4096, stride = 4096 * 4, image = height * stride,
       band = 32 * stride, samples = 9 };
static uint8_t input[image], output[image];
static uint8_t *staging;
static int channel;
static wasmtime_context_t *context;
static wasmtime_extern_t copy, memory;

static void check(wasmtime_error_t *error, wasm_trap_t *trap) {
    if (!error && !trap) return;
    wasm_name_t message;
    if (error) wasmtime_error_message(error, &message);
    else wasm_trap_message(trap, &message);
    errx(1, "%.*s", (int)message.size, message.data);
}

static wasmtime_store_t *setup(void) {
    // Two fixed 512 KiB slots. A zero-byte copy measures dispatch alone.
    const char wat[] =
        "(module (memory (export \"mem\") 16 16)"
        " (func (export \"copy\") (param i32)"
        " (memory.copy (i32.const 524288) (i32.const 0) (local.get 0))))";
    wasm_config_t *config = wasm_config_new();
    wasmtime_config_consume_fuel_set(config, true);
    wasm_engine_t *engine = wasm_engine_new_with_config(config);
    wasmtime_store_t *store = wasmtime_store_new(engine, NULL, NULL);
    context = wasmtime_store_context(store);
    check(wasmtime_context_set_fuel(context, UINT64_MAX), NULL);
    wasm_byte_vec_t code;
    check(wasmtime_wat2wasm(wat, strlen(wat), &code), NULL);
    wasmtime_module_t *module;
    check(wasmtime_module_new(engine, (const uint8_t *)code.data, code.size,
                              &module), NULL);
    wasm_byte_vec_delete(&code);
    wasmtime_instance_t instance;
    wasm_trap_t *trap = NULL;
    wasmtime_error_t *error = wasmtime_instance_new(context, module, NULL, 0,
                                                    &instance, &trap);
    check(error, trap);
    if (!wasmtime_instance_export_get(context, &instance, "mem", 3, &memory) ||
        !wasmtime_instance_export_get(context, &instance, "copy", 4, &copy))
        errx(1, "missing export");
    wasmtime_module_delete(module);
    wasm_engine_delete(engine);
    return store;
}

static void teardown(wasmtime_store_t *store) {
    wasmtime_extern_delete(&copy);
    wasmtime_extern_delete(&memory);
    wasmtime_store_delete(store);
}

typedef void transfer(uint8_t *dst, const uint8_t *src, int bytes);

static void native(uint8_t *dst, const uint8_t *src, int bytes) {
    memcpy(dst, src, bytes);
}

static void wasm(uint8_t *dst, const uint8_t *src, int bytes) {
    uint8_t *data = wasmtime_memory_data(context, &memory.of.memory);
    if (bytes) memcpy(data, src, bytes);
    wasmtime_val_t size = {.kind = WASMTIME_I32, .of.i32 = bytes};
    wasm_trap_t *trap = NULL;
    wasmtime_error_t *error = wasmtime_func_call(context, &copy.of.func, &size,
                                                 1, NULL, 0, &trap);
    check(error, trap);
    if (bytes) memcpy(dst, data + band, bytes);
}

static void remote(uint8_t *dst, const uint8_t *src, int bytes) {
    if (bytes) memcpy(staging, src, bytes);
    int reply;
    if (write(channel, &bytes, sizeof bytes) != sizeof bytes ||
        read(channel, &reply, sizeof reply) != sizeof reply || reply != bytes)
        errx(1, "worker failed");
    if (bytes) memcpy(dst, staging + band, bytes);
}

static double milliseconds(void) {
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t)) err(1, "clock");
    return t.tv_sec * 1000.0 + t.tv_nsec / 1e6;
}

// Sample after the last reply, while both processes still map the staging area.
static void report_memory(pid_t pid) {
    char path[64], line[128];
    snprintf(path, sizeof path, "/proc/%d/smaps_rollup", pid);
    FILE *file = fopen(path, "r");
    if (!file) err(1, "%s", path);
    while (fgets(line, sizeof line, file)) {
        if (!strncmp(line, "Rss:", 4) || !strncmp(line, "Pss:", 4))
            printf("helper %s", line);
    }
    if (ferror(file)) err(1, "%s", path);
    fclose(file);
}

static int compare(const void *a, const void *b) {
    double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}

static void measure(const char *label, transfer *call, int rows, int payload) {
    double times[samples];
    int step = rows * stride;
    for (int run = -1; run < samples; run++) {
        if (payload) memset(output, 0, image);
        double start = milliseconds();
        for (int i = 0; i < image; i += step)
            call(output + i, input + i, payload ? step : 0);
        double elapsed = milliseconds() - start;
        if (payload && memcmp(input, output, image)) errx(1, "wrong pixels");
        if (run >= 0) times[run] = elapsed;
    }
    qsort(times, samples, sizeof *times, compare);
    printf("%-7s %4d rows %6d bytes/call  %8.4f ms  [%.4f, %.4f]\n",
           label, rows, payload ? step : 0, times[samples / 2], times[0],
           times[samples - 1]);
}

int main(void) {
    int pair[2];
    if (socketpair(AF_UNIX, SOCK_SEQPACKET, 0, pair)) err(1, "socketpair");
    staging = mmap(NULL, 2 * band, PROT_READ | PROT_WRITE,
                   MAP_SHARED | MAP_ANONYMOUS, -1, 0);
    if (staging == MAP_FAILED) err(1, "mmap");
    pid_t pid = fork();
    if (pid < 0) err(1, "fork");
    if (!pid) {
        close(pair[0]);
        wasmtime_store_t *store = setup();
        int bytes;
        ssize_t n;
        while ((n = read(pair[1], &bytes, sizeof bytes)) > 0) {
            if (n != sizeof bytes || bytes < 0 || bytes > band)
                errx(1, "bad request");
            wasm(staging + band, staging, bytes);
            if (write(pair[1], &bytes, sizeof bytes) != sizeof bytes)
                err(1, "reply");
        }
        if (n < 0) err(1, "read");
        teardown(store);
        _exit(0);
    }
    close(pair[1]);
    channel = pair[0];
    wasmtime_store_t *store = setup();
    for (int i = 0; i < image; i++) input[i] = (i ^ (i >> 14) ^ (i >> 22)) & 255;
    for (int rows = 1; rows <= 32; rows *= 32) {
        for (int payload = 0; payload <= 1; payload++) {
            measure("native", native, rows, payload);
            measure("wasm", wasm, rows, payload);
            measure("helper", remote, rows, payload);
        }
    }
    report_memory(pid);
    close(channel);
    teardown(store);
    int status;
    if (waitpid(pid, &status, 0) < 0 || status) errx(1, "worker exit");
}
