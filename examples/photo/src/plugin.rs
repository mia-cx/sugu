//! A same-size colour pass. Only the host opens the photo or publishes the result.
use std::error::Error;

use sugu::Runtime;

/// Run a plugin with no host services and a fresh budget for every row.
/// Discard the whole output if any row fails.
pub fn apply(
    source: &str,
    pixels: &[u8],
    width: u32,
    strength: i32,
) -> Result<Vec<u8>, Box<dyn Error>> {
    if !(0..=1000).contains(&strength) {
        return Err("give a strength from 0 to 1000".into());
    }
    let mut runtime = Runtime::new();
    let script = runtime.compile(source)?;
    let stride = width as usize * 4;
    let mut output = Vec::with_capacity(pixels.len());
    for (y, row) in pixels.chunks_exact(stride).enumerate() {
        let input: Vec<i32> = row.iter().copied().map(i32::from).collect();
        let result: Vec<i32> = runtime.call_as(&script, "apply", (input, y as i32, strength))?;
        // A plugin's prints must not accumulate over the whole picture.
        runtime.take_output();
        runtime.take_errors();
        if result.len() != stride {
            return Err(format!("row {y} has {} channels, expected {stride}", result.len()).into());
        }
        for channel in result {
            output.push(
                u8::try_from(channel)
                    .map_err(|_| format!("row {y} has a channel outside 0 to 255"))?,
            );
        }
    }
    Ok(output)
}
