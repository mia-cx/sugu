//! Handle zero marks an empty slot. Literal handles precede the reusable
//! slots for computed strings and live as long as the program.
mod array;
mod float;
mod map;
mod services;
use crate::interp::TEXT_BUFFER_OVERHEAD;
use crate::ir::{PANIC_BOUNDARY, PANIC_SLICE};
use crate::world::World;
pub(super) use array::*;
pub(super) use float::*;
pub(super) use map::*;
pub(super) use services::*;
use std::cell::Cell;
use std::io;
use std::rc::Rc;
use std::sync::atomic::AtomicBool;

// An entry compiled with checks can run again after the host removes its flag.
static RUNNING: AtomicBool = AtomicBool::new(false);

pub(super) struct Runtime<'a> {
    world: Option<World<'a>>,
    pub fuel: u64,
    pub stop: &'a AtomicBool,
    /// What the last program wrote to both its outputs, until the library takes it.
    wrote: [String; 2],
    pub error: Option<io::Error>,
    pub message: Option<&'static str>,
    /// The number of a trap at the running `json#decode`, for a panic in a shared reader.
    site: usize,
    pool: Pool,
    free: Vec<usize>,
    arrays: Vec<array::Array>,
    free_arrays: Vec<usize>,
    pub layouts: Vec<super::layout::Layout>,
    pub stack: super::stack::Stack,
    remaining: Rc<Cell<usize>>,
    #[cfg(test)]
    lines: usize,
    #[cfg(test)]
    pub releases: Vec<(String, usize)>,
}

#[derive(Default)]
struct Pool {
    literals: Vec<Rc<str>>,
    strings: Vec<Text>,
}

impl Pool {
    fn get(&self, handle: usize) -> &str {
        if handle <= self.literals.len() {
            return &self.literals[handle - 1];
        }
        &self.strings[handle - self.literals.len() - 1].value
    }

    fn index(&self, handle: usize) -> Option<usize> {
        handle.checked_sub(self.literals.len() + 1)
    }
}

struct Text {
    value: String,
    references: usize,
}

impl<'a> Runtime<'a> {
    pub fn new(world: Option<World<'a>>, heap_limit: usize) -> Self {
        Self {
            world,
            fuel: 0,
            stop: &RUNNING,
            wrote: Default::default(),
            error: None,
            message: None,
            site: 0,
            pool: Pool::default(),
            free: Vec::new(),
            arrays: Vec::new(),
            free_arrays: Vec::new(),
            layouts: Vec::new(),
            stack: Default::default(),
            remaining: Rc::new(Cell::new(heap_limit)),
            #[cfg(test)]
            lines: 0,
            #[cfg(test)]
            releases: Vec::new(),
        }
    }

    /// The trap with this number, which stands at the running decoder if it has no place.
    pub fn trap(&self, traps: &[super::Site], number: usize) -> super::Site {
        let (module, mut span, message) = traps[number - 1].clone();
        if span.line == 0 {
            span = traps[self.site - 1].1;
        }
        (module, span, message)
    }

    pub fn all_released(&self, heap_limit: usize) -> bool {
        self.pool.strings.len() == self.free.len()
            && self.arrays.len() == self.free_arrays.len()
            && self.remaining.get() == heap_limit
    }

    pub fn literals(&mut self, strings: impl IntoIterator<Item = Rc<str>>) -> usize {
        let first = self.pool.literals.len() + 1;
        self.pool.literals.extend(strings);
        first
    }

    /// How long a new text may be now.
    fn longest(&self) -> usize {
        let free = self.remaining.get().saturating_sub(TEXT_BUFFER_OVERHEAD);
        free.min(i32::MAX as usize)
    }

    // Check the budget before copying, while the old destination is still live.
    fn allocate(&self, len: usize) -> Option<String> {
        if len > self.longest() {
            return None;
        }
        let mut value = String::new();
        value.try_reserve_exact(len).ok()?;
        Some(value)
    }

    // The next instruction sequence installs the first owning reference.
    fn install(&mut self, value: String) -> usize {
        self.remaining.set(self.remaining.get() - cost(value.len()));
        let text = Text {
            value,
            references: 0,
        };
        let index = if let Some(index) = self.free.pop() {
            self.pool.strings[index] = text;
            index
        } else {
            self.pool.strings.push(text);
            self.pool.strings.len() - 1
        };
        self.pool.literals.len() + index + 1
    }
}

fn cost(len: usize) -> usize {
    if len == 0 {
        0
    } else {
        len + TEXT_BUFFER_OVERHEAD
    }
}

pub(super) extern "C" fn retain(rt: &mut Runtime, handle: usize) {
    if let Some(index) = rt.pool.index(handle) {
        rt.pool.strings[index].references += 1;
    }
}

/// Both assignment and cleanup go through here. Retain before releasing
/// because the new value may also be the old one.
pub(super) extern "C" fn assign(rt: &mut Runtime, slot: &mut usize, next: usize) {
    retain(rt, next);
    move_text(rt, slot, next);
}

pub(super) extern "C" fn move_text(rt: &mut Runtime, slot: &mut usize, next: usize) {
    release(rt, std::mem::replace(slot, next));
}

fn release(rt: &mut Runtime, old: usize) {
    if let Some(index) = rt.pool.index(old) {
        let text = &mut rt.pool.strings[index];
        text.references -= 1;
        if text.references == 0 {
            #[cfg(test)]
            rt.releases.push((text.value.clone(), rt.lines));
            rt.remaining
                .set(rt.remaining.get() + cost(text.value.len()));
            text.value = String::new();
            rt.free.push(index);
        }
    }
}

pub(super) extern "C" fn from_int(rt: &mut Runtime, n: usize) -> usize {
    number(rt, (n as i32).to_string())
}

pub(super) extern "C" fn encode(rt: &mut Runtime, n: usize) -> usize {
    number(rt, crate::interp::encode(n as i32).into())
}

fn number(rt: &mut Runtime, value: String) -> usize {
    if cost(value.len()) > rt.remaining.get() {
        return 0;
    }
    rt.install(value)
}

pub(super) extern "C" fn len(rt: &Runtime, handle: usize) -> usize {
    rt.pool.get(handle).len()
}

pub(super) extern "C" fn equal(rt: &Runtime, a: usize, b: usize) -> usize {
    (rt.pool.get(a) == rt.pool.get(b)).into()
}

pub(super) extern "C" fn less(rt: &Runtime, a: usize, b: usize) -> usize {
    (rt.pool.get(a) < rt.pool.get(b)).into()
}

pub(super) extern "C" fn concat(rt: &mut Runtime, a: usize, b: usize) -> usize {
    let (a, b) = (rt.pool.get(a), rt.pool.get(b));
    let Some(mut out) = rt.allocate(a.len() + b.len()) else {
        return 0;
    };
    out.push_str(a);
    out.push_str(b);
    rt.install(out)
}

pub(super) extern "C" fn byte_at(
    rt: &Runtime,
    s: usize,
    index: usize,
    dst: &mut std::mem::MaybeUninit<usize>,
) -> usize {
    let Some(&byte) = rt.pool.get(s).as_bytes().get(index) else {
        return 0;
    };
    dst.write(byte.into());
    1
}

pub(super) extern "C" fn slice(rt: &mut Runtime, s: usize, start: usize, end: usize) -> usize {
    let text = rt.pool.get(s);
    let Some(part) = text.get(start..end) else {
        rt.message = Some(if start > end || end > text.len() {
            PANIC_SLICE
        } else {
            PANIC_BOUNDARY
        });
        return 0;
    };
    let Some(mut out) = rt.allocate(part.len()) else {
        return 0;
    };
    out.push_str(part);
    rt.install(out)
}

pub(super) const INT: u32 = 0;
pub(super) const TEXT: u32 = 1;
pub(super) const BOOL: u32 = 2;
pub(super) const FLOAT: u32 = 3;
pub extern "C" fn site(rt: &mut Runtime, id: usize) {
    rt.site = id;
}

/// Added to the kind for `printError`.
pub(super) const ERROR: u32 = 4;

/// A failed write uses the same cleanup path as a panic.
pub(super) extern "C" fn print(rt: &mut Runtime, value: usize, kind: u32, last: usize) -> usize {
    let World { out, err, .. } = rt.world.as_mut().expect("only CLI code can print");
    // What was printed before stands first, whoever reads both.
    let (to, ready) = match kind & ERROR {
        0 => (out, Ok(())),
        _ => (err, out.flush()),
    };
    let result = ready.and_then(|()| match kind & !ERROR {
        INT => write!(to, "{}", value as i32),
        FLOAT => to.write_all(crate::float::text(f64::from_bits(value as u64)).as_bytes()),
        TEXT => to.write_all(rt.pool.get(value).as_bytes()),
        BOOL => to.write_all(if value == 0 { b"false" } else { b"true" }),
        _ => unreachable!(),
    });
    let separator = if last == 0 { b' ' } else { b'\n' };
    if let Err(error) = result.and_then(|()| to.write_all(&[separator])) {
        rt.error = Some(error);
        return 1;
    }
    #[cfg(test)]
    {
        rt.lines += last;
    }
    0
}
