//! What generated code calls: printing and panics, as in the C emitter.

/// A string literal as generated code sees it.
#[repr(C)]
pub struct Str {
    pub ptr: *const u8,
    pub len: usize,
}

pub extern "C" fn print_int(value: i32) {
    println!("{value}");
}

pub extern "C" fn print_bool(value: i32) {
    println!("{}", value & 0xff != 0);
}

pub extern "C" fn print_str(text: *const Str) {
    // SAFETY: generated code passes only pointers to literals that outlive it.
    let bytes = unsafe { std::slice::from_raw_parts((*text).ptr, (*text).len) };
    println!("{}", String::from_utf8_lossy(bytes));
}

/// Panic codes shared by every backend here.
pub const OVERFLOW: i32 = 0;
pub const DIVIDE_BY_ZERO: i32 = 1;
pub const CALL_DEPTH: i32 = 2;

pub extern "C" fn panic(code: i32, line: i32, col: i32) -> ! {
    let message = [
        "integer overflow",
        "division by zero",
        "call depth limit exceeded",
    ][code as usize];
    eprintln!("panic: {message}\n  at {line}:{col}");
    std::process::exit(101);
}
