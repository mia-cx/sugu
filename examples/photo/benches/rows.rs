//! Time one megapixel through the same path with and without Bayer, and down to half its size.
#[path = "../src/plugin.rs"]
mod plugin;

use std::time::Instant;

const IDENTITY: &str =
    "fn apply(row: Array<Int>, y: Int, strength: Int) -> Array<Int> { return move row }";

fn main() {
    const SIDE: u32 = 1000;
    let pixels: Vec<u8> = (0..SIDE * SIDE * 4).map(|i| (i * 73) as u8).collect();
    for (name, source) in [
        ("identity", IDENTITY),
        ("Bayer", include_str!("../bayer.sg")),
    ] {
        let start = Instant::now();
        let result = plugin::apply(source, &pixels, SIDE, 1000).unwrap();
        println!("{name}: {:.3?}", start.elapsed());
        assert_eq!(result == pixels, name == "identity");
    }
    let start = Instant::now();
    let half = plugin::shrink(include_str!("../half.sg"), &pixels, SIDE).unwrap();
    println!("half size: {:.3?}", start.elapsed());
    assert_eq!((half.0, half.1), (SIDE / 2, SIDE / 2));
}
