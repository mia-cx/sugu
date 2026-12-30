//! Native helpers for owned text and print. Handle zero marks an empty slot.
use std::io::{self, Write};

pub(super) struct Runtime<'a> {
    output: &'a mut dyn Write,
    pub error: Option<io::Error>,
    strings: Vec<Text>,
    free: Vec<usize>,
    #[cfg(test)]
    lines: usize,
    #[cfg(test)]
    pub releases: Vec<(String, usize)>,
}

struct Text {
    value: String,
    references: usize,
}

impl<'a> Runtime<'a> {
    pub fn new(output: &'a mut dyn Write) -> Self {
        Self {
            output,
            error: None,
            strings: Vec::new(),
            free: Vec::new(),
            #[cfg(test)]
            lines: 0,
            #[cfg(test)]
            releases: Vec::new(),
        }
    }

    pub fn all_released(&self) -> bool {
        self.strings.len() == self.free.len()
    }
}

/// The next instruction sequence installs the first owning reference.
pub(super) extern "C" fn from_int(rt: &mut Runtime, value: usize) -> usize {
    let text = Text {
        value: (value as i32).to_string(),
        references: 0,
    };
    if let Some(handle) = rt.free.pop() {
        rt.strings[handle - 1] = text;
        return handle;
    }
    rt.strings.push(text);
    rt.strings.len()
}

/// Both assignment and cleanup go through here. Retain before releasing
/// because the new value may also be the old one.
pub(super) extern "C" fn assign(rt: &mut Runtime, slot: &mut usize, next: usize) {
    if next != 0 {
        rt.strings[next - 1].references += 1;
    }
    let old = std::mem::replace(slot, next);
    if old != 0 {
        let text = &mut rt.strings[old - 1];
        text.references -= 1;
        if text.references == 0 {
            #[cfg(test)]
            rt.releases.push((text.value.clone(), rt.lines));
            text.value = String::new();
            rt.free.push(old);
        }
    }
}

pub(super) const INT: u32 = 0;
pub(super) const TEXT: u32 = 1;
pub(super) const BOOL: u32 = 2;

/// A failed write uses the same cleanup path as a panic.
pub(super) extern "C" fn print(rt: &mut Runtime, value: usize, kind: u32, last: usize) -> usize {
    let result = match kind {
        INT => write!(rt.output, "{}", value as i32),
        TEXT => rt.output.write_all(rt.strings[value - 1].value.as_bytes()),
        BOOL => rt
            .output
            .write_all(if value == 0 { b"false" } else { b"true" }),
        _ => unreachable!(),
    };
    let separator = if last == 0 { b' ' } else { b'\n' };
    if let Err(error) = result.and_then(|()| rt.output.write_all(&[separator])) {
        rt.error = Some(error);
        return 1;
    }
    #[cfg(test)]
    {
        rt.lines += last;
    }
    0
}
