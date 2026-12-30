//! Functions with numbers and borrows need no C library, no heap and no operating
//! system. A module of them runs here with nothing but a tiny start file.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use std::fs;
use std::path::Path;
use std::process::Command;

use sugu::native::Unit;

const LIB: &str = "\
export struct Point {
    x: Int
    y: Int
}

export struct Line {
    from: Point
    to: Point
}

export fn stretch(line: &mut Line, by: Int) {
    let old = line.to
    grow(&mut line.to.x, by)
    line.to.y = old.x + old.y
}

fn grow(n: &mut Int, by: Int) {
    let i = 0
    while i < by {
        n = n + 1
        i = i + 1
    }
}

export fn length(line: &Line) -> Int {
    return line.to.x - line.from.x + (line.to.y - line.from.y)
}

export fn divide(a: Int, b: Int) -> Int {
    return a / b
}

export fn first(xs: &Array<Int>) -> Int {
    return xs[0]
}

export fn echo(s: String) -> String {
    return s
}
";

/// What a target supplies: the end of a program, the end of its stack, and the four
/// functions that every C compiler may call without being asked to.
const TARGET: &str = r#"
#include <stddef.h>
#include <stdint.h>

typedef struct { int32_t x, y; } point;
typedef struct { point from, to; } line;
void STRETCH(line *, int32_t, uint32_t);
int32_t LENGTH(const line *, uint32_t);
int32_t DIVIDE(int32_t, int32_t, uint32_t);

uintptr_t sugu_stack_end;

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

static _Noreturn void leave(int status) {
    for (;;) __asm__ volatile("syscall" : : "a"(60), "D"(status) : "rcx", "r11", "memory");
}

/* The status says which panic arrived. */
_Noreturn void sugu_stop(const char *message, const char *path, int row, int col) {
    (void)path;
    leave(message[0] == 'd' && row == 30 && col == 14 ? 42 : 1);
}

__attribute__((used)) static void run(void) {
    line l = {{1, 2}, {3, 4}};
    STRETCH(&l, 5, 1);
    if (l.to.x != 8 || l.to.y != 7 || LENGTH(&l, 1) != 12) leave(2);
    if (DIVIDE(7, -2, 1) != -3) leave(3);
    volatile int32_t zero = 0;
    DIVIDE(7, zero, 1);
    leave(4);
}

__asm__(".globl _start\n_start:\n    xor %ebp, %ebp\n    and $-16, %rsp\n    call run\n");
"#;

#[test]
fn numbers_and_borrows_run_without_the_c_library() {
    let dir =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("freestanding-{}", std::process::id()));
    fs::create_dir_all(dir.join("package")).unwrap();
    fs::write(dir.join("package/lib.sg"), LIB).unwrap();
    fs::write(dir.join("package/main.sg"), "import lib\nfn main() {}\n").unwrap();
    let units = sugu::package::build_inputs(&dir.join("package"), false, true);
    let units = units.unwrap_or_else(|_| panic!("the package is correct"));
    let lib = units
        .units
        .iter()
        .find(|(path, _)| path.ends_with("lib.sg"));
    let Some((_, Unit::Source(c))) = lib else {
        panic!("every module has C")
    };
    fs::write(dir.join("lib.c"), c).unwrap();
    // Exported functions keep their names after a prefix for the module.
    let symbol = |name: &str| {
        let end = c.find(&format!("{name}(")).unwrap() + name.len();
        let start = c[..end].rfind("sugu_fn_").unwrap();
        c[start..end].to_string()
    };
    let target = TARGET
        .replace("STRETCH", &symbol("stretch"))
        .replace("LENGTH", &symbol("length"))
        .replace("DIVIDE", &symbol("divide"));
    fs::write(dir.join("target.c"), target).unwrap();

    let compiler = std::env::var_os("CC").unwrap_or_else(|| "cc".into());
    let built = Command::new(compiler)
        .args([
            "-std=gnu11",
            "-O2",
            "-Wall",
            "-Wextra",
            "-Wno-unused-function",
        ])
        .args([
            "-ffreestanding",
            "-fno-stack-protector",
            "-nostdlib",
            "-static",
        ])
        .args(["-Werror", "lib.c", "target.c", "-o", "program"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(built.status.success(), "{built:?}");
    let run = Command::new(dir.join("program")).output().unwrap();
    assert_eq!(run.status.code(), Some(42), "{run:?}");
    fs::remove_dir_all(dir).unwrap();
}
