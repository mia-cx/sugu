//! Colour passes and a resize, written in Sugu. Only the host opens the photo or publishes the
//! result. It is asked before every row whether to go on. A plugin has no host services and gets a fresh budget for every row, which grows with
//! its width. If any row fails, the whole output is discarded.
use std::error::Error;

use sugu::{CompileError, Runtime, Script};

/// How the plugin runs. Both give the same bytes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Run {
    Interpreted,
    /// As machine code, where this system and the plugin allow it.
    Generated,
}

/// Many times what the plugins here need, and still an end to a loop that has none.
const FUEL_PER_PIXEL: u64 = 500;

/// A script and what it runs on. `entry` names the function that a [`Run`] is about.
pub struct Plugin {
    runtime: Runtime,
    pub script: Script,
}

impl Plugin {
    pub fn new(source: &str, entry: &str, run: Run) -> Result<Self, CompileError> {
        let runtime = Runtime::new();
        let script = match run {
            Run::Interpreted => runtime.compile(source),
            Run::Generated => runtime.compile_entry(source, entry),
        }?;
        Ok(Self { runtime, script })
    }

    /// Runs `apply`, a colour pass, which keeps the size.
    pub fn apply(
        &mut self,
        pixels: &[u8],
        width: u32,
        strength: i32,
        go_on: impl Fn() -> Result<(), Box<dyn Error>>,
    ) -> Result<Vec<u8>, Box<dyn Error>> {
        if !(0..=1000).contains(&strength) {
            return Err("give a strength from 0 to 1000".into());
        }
        let Self { runtime, script } = self;
        runtime.set_fuel(FUEL_PER_PIXEL * u64::from(width.max(100)));
        let stride = width as usize * 4;
        let mut output = Vec::with_capacity(pixels.len());
        for (y, row) in pixels.chunks_exact(stride).enumerate() {
            go_on()?;
            let made = runtime.call_as(script, "apply", (integers(row), y as i32, strength));
            take(runtime, made?, y, stride, &mut output)?;
        }
        Ok(output)
    }

    /// Runs `shrink`, a resize that makes one row from two, such as `half.sg`. The first row decides the new
    /// width. Without a last partner, a row goes in twice. Gives the new width, height and pixels.
    pub fn shrink(
        &mut self,
        pixels: &[u8],
        width: u32,
        go_on: impl Fn() -> Result<(), Box<dyn Error>>,
    ) -> Result<(u32, u32, Vec<u8>), Box<dyn Error>> {
        let Self { runtime, script } = self;
        runtime.set_fuel(FUEL_PER_PIXEL * u64::from(width.max(100)));
        let mut output = Vec::with_capacity(pixels.len() / 4);
        let (mut stride, mut height) = (0, 0);
        let rows: Vec<&[u8]> = pixels.chunks_exact(width as usize * 4).collect();
        for (y, pair) in rows.chunks(2).enumerate() {
            go_on()?;
            let (top, bottom) = (pair[0], pair[pair.len() - 1]);
            let made: Vec<i32> =
                runtime.call_as(script, "shrink", (integers(top), integers(bottom)))?;
            if y == 0 {
                stride = made.len();
                if stride == 0 || stride % 4 != 0 || stride > top.len() {
                    return Err(format!("the first row has {stride} channels").into());
                }
            }
            take(runtime, made, y, stride, &mut output)?;
            height += 1;
        }
        Ok((stride as u32 / 4, height, output))
    }
}

fn integers(row: &[u8]) -> Vec<i32> {
    row.iter().copied().map(i32::from).collect()
}

/// Checks a row before it counts.
fn take(
    runtime: &mut Runtime,
    row: Vec<i32>,
    y: usize,
    stride: usize,
    output: &mut Vec<u8>,
) -> Result<(), Box<dyn Error>> {
    // A plugin's prints must not accumulate over the whole picture.
    runtime.take_output();
    runtime.take_errors();
    if row.len() != stride {
        return Err(format!("row {y} has {} channels, expected {stride}", row.len()).into());
    }
    for channel in row {
        let byte = u8::try_from(channel);
        output.push(byte.map_err(|_| format!("row {y} has a channel outside 0 to 255"))?);
    }
    Ok(())
}
