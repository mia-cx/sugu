/* What object files from the probe call. Matches probe/src/runtime.rs. */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
struct str { const char *ptr; size_t len; };
void rt_print_int(int32_t n) { printf("%d\n", n); }
void rt_print_bool(int32_t b) { puts(b & 0xff ? "true" : "false"); }
void rt_print_str(const struct str *s) { fwrite(s->ptr, 1, s->len, stdout); putchar('\n'); }
void rt_panic(int32_t code, int32_t line, int32_t col) {
    const char *text[] = {"integer overflow", "division by zero", "call depth limit exceeded"};
    fflush(stdout);
    fprintf(stderr, "panic: %s\n  at %d:%d\n", text[code], line, col);
    exit(101);
}
/* The probe's QBE output has its own main. Its Cranelift output does not. */
__attribute__((weak)) void sugu_main(void);
__attribute__((weak)) int main(void) { sugu_main(); return 0; }
