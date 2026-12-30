//! Tells the compiler and its tests whether this build has the direct generator, so that
//! the systems it supports stand in one place.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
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
