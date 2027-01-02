//! Times one megapixel through each plugin, interpreted and as machine code. Each time has one
//! compilation, all conversions and all checks in it.
#[path = "../src/plugin.rs"]
mod plugin;

use std::time::{Duration, Instant};

use plugin::{Plugin, Run};

const SIDE: u32 = 1000;
const IDENTITY: &str =
    "fn apply(row: Array<Int>, y: Int, strength: Int) -> Array<Int> { return move row }";
const BAYER: &str = include_str!("../bayer.sg");
const HALF: &str = include_str!("../half.sg");

/// The middle one of five runs, and what they gave.
fn median<T: PartialEq>(run: impl Fn() -> T) -> (Duration, T) {
    let mut runs: Vec<_> = (0..5)
        .map(|_| {
            let start = Instant::now();
            let result = run();
            (start.elapsed(), result)
        })
        .collect();
    runs.sort_by_key(|(time, _)| *time);
    let (time, result) = runs.swap_remove(2);
    assert!(runs.iter().all(|(_, other)| *other == result));
    (time, result)
}

/// `run` tells whether the plugin that it timed had machine code, and what it made.
fn compare<T: PartialEq>(name: &str, run: impl Fn(Run) -> (bool, T)) {
    let (slow, (_, expected)) = median(|| run(Run::Interpreted));
    let (fast, (generated, got)) = median(|| run(Run::Generated));
    assert!(got == expected, "{name} differs");
    if !generated {
        println!("{name}: {slow:.1?} interpreted, no machine code here");
        // Falling back without a word would look like a slow generator.
        let supported = cfg!(all(target_os = "linux", target_arch = "x86_64"))
            || cfg!(all(target_os = "macos", target_arch = "aarch64"));
        assert!(!supported, "{name} should have machine code on this system");
        return;
    }
    println!("{name}: {slow:.1?} interpreted, {fast:.1?} as machine code");
}

fn main() {
    let pixels: Vec<u8> = (0..SIDE * SIDE * 4).map(|i| (i * 73) as u8).collect();
    let pixels = &pixels;
    for (name, source) in [("identity", IDENTITY), ("Bayer", BAYER)] {
        compare(name, |run| {
            let mut plugin = Plugin::new(source, "apply", run).unwrap();
            let made = plugin.apply(pixels, SIDE, 1000, || Ok(())).unwrap();
            (plugin.script.generated(), made)
        });
    }
    compare("half size", |run| {
        let mut plugin = Plugin::new(HALF, "shrink", run).unwrap();
        let made = plugin.shrink(pixels, SIDE, || Ok(())).unwrap();
        (plugin.script.generated(), made)
    });
}
