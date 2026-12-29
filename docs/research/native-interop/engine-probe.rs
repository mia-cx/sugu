//! Measures how quickly the real Ditherette engine stops through its existing progress hook.
//! Copy this to `src/main.rs` of a crate that depends on `ditherette-wasm` (ditherette commit
//! bccea972) by path, then `cargo run --release`. It takes about five seconds.

use ditherette_wasm::{
    image::ImageDimensions,
    prod::{
        contract::{
            error::ErrorCode,
            failure::{ErrorPath, Failure},
            lifecycle::Progress,
            request::{decode_recipe, MAX_MEMORY_LIMIT_BYTES},
        },
        pipeline::{process::ProcessRequest, processor::*, progress::Callback, quantize::*},
    },
};
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::SeqCst},
        Arc,
    },
    time::{Duration, Instant},
};
struct Host<'a> {
    input: &'a [u8],
    start: Instant,
    last: Instant,
    gap: Duration,
    polls: u32,
    stop: Arc<AtomicBool>,
    copies: Duration,
}
impl Callback for Host<'_> {
    fn now_ms(&mut self) -> Result<u64, Failure> {
        let now = Instant::now();
        self.gap = self.gap.max(now - self.last);
        self.last = now;
        self.polls += 1;
        if self.stop.load(SeqCst) {
            return Err(Failure::new(ErrorCode::Callback, ErrorPath::OnProgress));
        }
        Ok(self.start.elapsed().as_millis() as u64)
    }
    fn report(&mut self, _: Progress) -> Result<(), ()> {
        Ok(())
    }
}
impl InputBoundary for Host<'_> {
    fn progress(&mut self) -> Option<&mut dyn Callback> {
        Some(self)
    }
    fn input_len(&mut self) -> Result<usize, Failure> {
        Ok(self.input.len())
    }
    fn copy_input(&mut self, d: &mut [u8]) -> Result<(), Failure> {
        let t = Instant::now();
        d.copy_from_slice(self.input);
        self.copies += t.elapsed();
        Ok(())
    }
}
impl Boundary for Host<'_> {
    type Output = usize;
    fn complete(&mut self, b: &[u8], _: ImageDimensions) -> Result<usize, Failure> {
        let t = Instant::now();
        let v = b.to_vec();
        self.copies += t.elapsed();
        Ok(std::hint::black_box(v).len())
    }
}
impl QuantizeBoundary for Host<'_> {
    type Output = usize;
    fn complete(
        &mut self,
        b: &[u8],
        _: ImageDimensions,
        _: IndexedMetadataRef<'_>,
    ) -> Result<usize, Failure> {
        Ok(b.to_vec().len())
    }
}
fn main() {
    let (sw, sh, ow, oh) = (8192u32, 6144u32, 4096u32, 3072u32);
    let input: Vec<u8> = (0..sw as usize * sh as usize * 4)
        .map(|i| if i % 4 == 3 { 255 } else { (i * 31 >> 3) as u8 })
        .collect();
    let out = |r: &str| format!(r#"{{"width":{ow},"height":{oh},"resize":{r}}}"#);
    let recipe = |r: &str, d: &str| {
        decode_recipe(&format!(r#"{{"version":1,"output":{},"alpha":{{"mode":"preserve","threshold":128}},"match":"oklab-euclidean","dither":{d}}}"#, out(r))).unwrap()
    };
    let none = r#"{"family":"none"}"#;
    let fs = r#"{"family":"diffusion","kernel":"floyd-steinberg","strength":1.0,"placement":{"mode":"everywhere"},"serpentine":true,"feedback":"srgb-bytes"}"#;
    let cases = [
        ("resize area", r#"{"algorithm":"area"}"#, none, false),
        (
            "resize lanczos3",
            r#"{"algorithm":"lanczos3","anchor":"center","support":"scale-aware"}"#,
            none,
            false,
        ),
        (
            "resize trilinear",
            r#"{"algorithm":"trilinear","anchor":"center"}"#,
            none,
            false,
        ),
        (
            "process area + diffusion",
            r#"{"algorithm":"area"}"#,
            fs,
            true,
        ),
    ];
    let palette = palette();
    for (name, r, d, process) in cases {
        let recipe = recipe(r, d);
        let mut total = Duration::ZERO;
        for cancel in [false, true] {
            let stop = Arc::new(AtomicBool::new(false));
            let at = Arc::new(AtomicU64::new(0));
            let start = Instant::now();
            let mut host = Host {
                input: &input,
                start,
                last: start,
                gap: Duration::ZERO,
                polls: 0,
                stop: stop.clone(),
                copies: Duration::ZERO,
            };
            let timer = cancel.then(|| {
                let (stop, at, wait) = (stop.clone(), at.clone(), total * 6 / 10);
                std::thread::spawn(move || {
                    std::thread::sleep(wait);
                    at.store(start.elapsed().as_nanos() as u64, SeqCst);
                    stop.store(true, SeqCst);
                })
            });
            let mut p = Processor::new(MAX_MEMORY_LIMIT_BYTES, 4096).unwrap();
            let result = if process {
                p.process(
                    ProcessRequest {
                        source_width: sw,
                        source_height: sh,
                        palette: &palette,
                        recipe,
                    },
                    &mut host,
                )
            } else {
                p.resize(
                    ResizeRequest {
                        source_width: sw,
                        source_height: sh,
                        output: recipe.output,
                    },
                    &mut host,
                )
            };
            let took = start.elapsed();
            if let Some(t) = timer {
                t.join().unwrap();
            }
            if cancel {
                println!(
                    "{name}: cancelled={} stop latency {:?}",
                    result.is_err(),
                    took.saturating_sub(Duration::from_nanos(at.load(SeqCst)))
                );
            } else {
                total = took;
                println!("{name}: ok={} total {took:?} copies {:?} polls {} longest gap {:?} engine peak {} MiB", result.is_ok(), host.copies, host.polls, host.gap, p.peak_capacity_bytes() >> 20);
            }
        }
    }
}
fn palette() -> Vec<ditherette_wasm::image::contracts::PaletteEntry> {
    (0..32u32)
        .map(|i| ditherette_wasm::image::contracts::PaletteEntry::Color {
            rgb: [(i * 8) as u8, (i * 53) as u8, (i * 97) as u8],
        })
        .collect()
}
