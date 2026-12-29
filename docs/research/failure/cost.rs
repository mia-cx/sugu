//! Same eight live owners, two ways to get back to the host.
use std::{cell::Cell, hint::black_box, time::Instant};

struct Guard<'a>(&'a Cell<u64>, u8);

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        self.0.set(black_box(self.0.get() * 10 + u64::from(self.1)));
    }
}

#[inline(never)]
fn frame(depth: u8, stop: bool, log: &Cell<u64>) -> Result<(), ()> {
    let _guard = Guard(log, depth);
    if depth > 1 {
        return frame(depth - 1, stop, log);
    }
    if stop {
        #[cfg(native)]
        panic!("stop");
        #[cfg(not(native))]
        return Err(());
    }
    Ok(())
}

fn call(stop: bool) {
    let log = Cell::new(0);
    #[cfg(native)]
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        frame(8, black_box(stop), &log)
    }))
    .is_err();
    #[cfg(not(native))]
    let failed = frame(8, black_box(stop), &log).is_err();
    assert_eq!((failed, log.get()), (stop, 12345678));
}

fn main() {
    #[cfg(native)]
    std::panic::set_hook(Box::new(|_| {}));
    for (stop, count) in [(false, 100_000), (true, 10_000)] {
        call(stop);
        let mut samples = [0; 9];
        for sample in &mut samples {
            let start = Instant::now();
            for _ in 0..count {
                call(stop);
            }
            *sample = start.elapsed().as_nanos();
        }
        samples.sort_unstable();
        println!(
            "stop={stop} {:.1} ns/call",
            samples[4] as f64 / count as f64
        );
    }
}
