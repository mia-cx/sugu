//! Prepares the embedded library and selects the platforms with a direct generator.

use std::fs;
use std::path::PathBuf;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=std");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    for entry in fs::read_dir("std").unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "sg") {
            let source = fs::read_to_string(&path).unwrap();
            // A nested Cargo build (examples/photo) can sit inside a tree checked by sugu fmt.
            let generated = out.join(path.file_name().unwrap()).with_extension("sg.inc");
            fs::write(generated, shipped(&source)).unwrap();
        }
    }

    println!("cargo::rustc-check-cfg=cfg(generator)");
    let get = |name: &str| std::env::var(name).unwrap_or_default();
    let system = ["OS", "ARCH", "POINTER_WIDTH"].map(|n| get(&format!("CARGO_CFG_TARGET_{n}")));
    // Linux amd64 also exists with pointers of 32 bits, where a decimal doesn't fit a word.
    let supported = [["linux", "x86_64", "64"], ["macos", "aarch64", "64"]];
    if std::env::var_os("CARGO_FEATURE_DIRECT").is_some() && supported.iter().any(|s| system == *s)
    {
        println!("cargo::rustc-cfg=generator");
    }
}

/// The library is checked by `sugu fmt`, so only a top-level block closes in column one.
/// Keep every newline so diagnostics still point into the original file.
fn shipped(source: &str) -> String {
    let mut text = String::new();
    let mut test = false;
    for line in source.lines() {
        test |= line.starts_with("test \"");
        let trimmed = line.trim_start();
        if !test && (!trimmed.starts_with("//") || trimmed.starts_with("///")) {
            text.push_str(line);
        }
        text.push('\n');
        if line.starts_with('}') {
            test = false;
        }
    }
    assert!(!test, "unclosed standard library test");
    text
}
