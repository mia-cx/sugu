//! Native helpers for owned text and print. Handle zero marks an empty slot.
use std::fmt::Write;

#[derive(Default)]
pub(super) struct Runtime {
    pub output: String,
    strings: Vec<Text>,
    #[cfg(test)]
    pub releases: Vec<(String, usize)>,
}

struct Text {
    value: String,
    references: usize,
}

impl Runtime {
    pub fn all_released(&self) -> bool {
        self.strings.iter().all(|text| text.references == 0)
    }
}

/// The next instruction sequence installs the first owning reference.
pub(super) extern "C" fn from_int(rt: &mut Runtime, value: usize) -> usize {
    rt.strings.push(Text {
        value: (value as i32).to_string(),
        references: 0,
    });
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
            rt.releases.push((text.value.clone(), rt.output.len()));
            text.value = String::new();
        }
    }
}

pub(super) extern "C" fn print(rt: &mut Runtime, value: usize, string: usize, last: usize) {
    if string == 0 {
        write!(rt.output, "{}", value as i32).unwrap();
    } else {
        rt.output.push_str(&rt.strings[value - 1].value);
    }
    rt.output.push(if last == 0 { ' ' } else { '\n' });
}
