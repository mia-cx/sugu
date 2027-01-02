/* All that this machine gives a Sugu program: a start, a serial port, a stop, and the
   few functions of a C library behind `print`. It is QEMU's `virt` board with an ARM64 processor. */
#include <inttypes.h>
#include <stdarg.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

/* The processor starts here. Decimal numbers need their registers switched on first. */
__asm__(
    ".section .text.start\n"
    ".globl start\n"
    "start:\n"
    "    mov x0, #(3 << 20)\n"
    "    msr cpacr_el1, x0\n"
    "    isb\n"
    "    ldr x0, =stack_top\n"
    "    mov sp, x0\n"
    "    mov x29, #0\n"
    "    mov w0, #0\n"
    "    mov x1, #0\n"
    "    bl main\n"
    "    bl _exit\n"
    ".text\n");

/* The PL011 serial port. Bit 5 of its flags means that it can't take a byte right now. */
static volatile uint32_t *const serial = (volatile uint32_t *)0x09000000;
static const int DATA = 0x00 / 4, FLAGS = 0x18 / 4;

int fputc(int byte, FILE *to) {
    (void)to;
    while (serial[FLAGS] & 1 << 5) {}
    serial[DATA] = (unsigned char)byte;
    return (unsigned char)byte;
}

/* Asks QEMU to end, with this status. */
_Noreturn void _exit(int status) {
    uint64_t block[] = {0x20026, (uint64_t)status};
    register uint64_t call __asm__("x0") = 0x20, argument __asm__("x1") = (uint64_t)block;
    for (;;) __asm__ volatile("hlt #0xf000" : "+r"(call) : "r"(argument) : "memory");
}

/* Every Sugu panic ends up here. */
_Noreturn void sugu_stop(const char *message, const char *path, int line, int col) {
    fputs("machine stopped: ", stderr);
    fputs(message, stderr);
    fputs(" at ", stderr);
    fputs(path, stderr);
    fprintf(stderr, ":%" PRId32, line);
    fprintf(stderr, ":%" PRId32, col);
    fputc('\n', stderr);
    _exit(101);
}

struct machine_stream { char unused; };
static const struct machine_stream port;
FILE *const stdout = &port, *const stderr = &port;

int fputs(const char *text, FILE *to) {
    while (*text) fputc(*text++, to);
    return 0;
}

size_t fwrite(const void *from, size_t size, size_t count, FILE *to) {
    const char *bytes = from;
    for (size_t i = 0; i < size * count; i++) fputc(bytes[i], to);
    return count;
}

/* Sugu only asks for whole numbers, as in "%d". */
int fprintf(FILE *to, const char *format, ...) {
    va_list values;
    va_start(values, format);
    for (; *format; format++) {
        if (*format != '%') {
            fputc(*format, to);
            continue;
        }
        format++;
        int64_t value = va_arg(values, int32_t);
        if (value < 0) fputc('-', to), value = -value;
        char digits[10];
        int count = 0;
        do digits[count++] = (char)('0' + value % 10); while (value /= 10);
        while (count) fputc(digits[--count], to);
    }
    va_end(values);
    return 0;
}

int fflush(FILE *to) { return (void)to, 0; }
int ferror(FILE *to) { return (void)to, 0; }

/* C compilers may call these without being asked to. */
void *memcpy(void *to, const void *from, size_t n) {
    for (size_t i = 0; i < n; i++) ((volatile char *)to)[i] = ((const char *)from)[i];
    return to;
}

void *memmove(void *to, const void *from, size_t n) {
    if ((uintptr_t)to < (uintptr_t)from) return memcpy(to, from, n);
    while (n--) ((volatile char *)to)[n] = ((const char *)from)[n];
    return to;
}

void *memset(void *to, int byte, size_t n) {
    for (size_t i = 0; i < n; i++) ((volatile char *)to)[i] = (char)byte;
    return to;
}

int memcmp(const void *a, const void *b, size_t n) {
    const unsigned char *x = a, *y = b;
    for (size_t i = 0; i < n; i++) if (x[i] != y[i]) return x[i] - y[i];
    return 0;
}
