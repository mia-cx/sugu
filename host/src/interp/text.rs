//! Text from a literal or host already has storage. A computed result has
//! one buffer charged to the current call until the last reference dies.
use std::cell::Cell;
use std::fmt::{self, Write};
use std::ops::Deref;
use std::rc::Rc;

use super::{Slots, Trap, Value, int, panic, read, spend};
use crate::diag::Span;
use crate::float;
use crate::ir::{
    Operand, PANIC_BOUNDARY, PANIC_DIGITS, PANIC_INDEX, PANIC_MEMORY, PANIC_SLICE, TextOp,
};

#[derive(Clone)]
pub enum Text {
    Empty,
    Shared(Rc<str>),
    Computed(Rc<Buffer>),
}

pub struct Buffer {
    data: String,
    remaining: Rc<Cell<usize>>,
}

// Account for the reference counts, the buffer descriptor and allocator
// overhead. These dominate the cost of a list of short strings.
pub(super) const BUFFER_OVERHEAD: usize = 96;

/// The length of the text in a value that crosses to or from the host. There is at most one.
pub fn longest_text(value: &Value) -> usize {
    match value {
        Value::Str(text) => text.len(),
        Value::Variant {
            value: Some(value), ..
        } => longest_text(value),
        _ => 0,
    }
}

/// What the text that leaves with `value` still takes of the memory.
pub(super) fn charged(value: &Value) -> usize {
    match value {
        Value::Str(text @ Text::Computed(_)) => text.len() + BUFFER_OVERHEAD,
        Value::Variant {
            value: Some(value), ..
        } => charged(value),
        _ => 0,
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        self.remaining
            .set(self.remaining.get() + self.data.len() + BUFFER_OVERHEAD);
    }
}

impl Deref for Text {
    type Target = str;

    fn deref(&self) -> &str {
        match self {
            Self::Empty => "",
            Self::Shared(s) => s,
            Self::Computed(s) => &s.data,
        }
    }
}

impl PartialEq for Text {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl Eq for Text {}

impl fmt::Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self)
    }
}

impl From<String> for Text {
    fn from(s: String) -> Self {
        Self::Shared(s.into())
    }
}

impl From<&str> for Text {
    fn from(s: &str) -> Self {
        Self::Shared(s.into())
    }
}

pub(super) fn charge(fuel: &mut Option<u64>, bytes: usize) -> Result<(), Trap> {
    spend(fuel, bytes.div_ceil(64) as u64)
}

fn text(value: &Value) -> &str {
    let Value::Str(s) = value else {
        unreachable!("validated text")
    };
    s
}

pub(super) fn evaluate(
    op: &TextOp,
    locals: Slots,
    origin: Span,
    at: Span,
    fuel: &mut Option<u64>,
    remaining: &Rc<Cell<usize>>,
) -> Result<Value, Trap> {
    let string = |v| match v {
        Operand::Str(id) => locals.strings[id].as_ref(),
        Operand::Local(id) => text(locals.get(id)),
        _ => unreachable!("validated text"),
    };
    let number = |v| int(&read(locals, v));
    let decimal = |v| match read(locals, v) {
        Value::Float(n) => n.get(),
        _ => unreachable!("the validator checks operand types"),
    };
    let allocate = |len: usize, fuel: &mut Option<u64>| {
        if len > longest(remaining) {
            return Err(panic(PANIC_MEMORY, at));
        }
        charge(fuel, len)?;
        let mut result = String::new();
        result
            .try_reserve_exact(len)
            .map_err(|_| panic(PANIC_MEMORY, at))?;
        Ok(result)
    };
    let data = match *op {
        TextOp::Len(s) => return Ok(Value::Int(string(s).len() as i32)),
        TextOp::ByteAt(s, index) => {
            let byte = string(s)
                .as_bytes()
                .get(number(index) as usize)
                .ok_or_else(|| panic(PANIC_INDEX, at))?;
            return Ok(Value::Int(i32::from(*byte)));
        }
        TextOp::Equal(a, b, equal) => {
            let (a, b) = (string(a), string(b));
            if a.len() == b.len() {
                charge(fuel, a.len())?;
            }
            return Ok(Value::Bool((a == b) == equal));
        }
        TextOp::Less(a, b, less) => {
            let (a, b) = (string(a), string(b));
            charge(fuel, a.len().min(b.len()))?;
            return Ok(Value::Bool((a.as_bytes() < b.as_bytes()) == less));
        }
        TextOp::Slice(s, start, end) => {
            let (s, a, b) = (string(s), number(start) as usize, number(end) as usize);
            if a > b || b > s.len() {
                return Err(panic(PANIC_SLICE, at));
            }
            let slice = s.get(a..b).ok_or_else(|| panic(PANIC_BOUNDARY, at))?;
            let mut out = allocate(slice.len(), fuel)?;
            out.push_str(slice);
            out
        }
        TextOp::Concat(a, b) => {
            let (a, b) = (string(a), string(b));
            let mut out = allocate(a.len() + b.len(), fuel)?;
            out.push_str(a);
            out.push_str(b);
            out
        }
        TextOp::Join(ref place, sep) => {
            let Value::Array(parts) = locals.project(place, origin)? else {
                unreachable!()
            };
            let sep = string(sep);
            let items = &parts.items;
            spend(fuel, items.len() as u64)?;
            let separators = sep.len().checked_mul(items.len().saturating_sub(1));
            let len = items
                .iter()
                .try_fold(
                    separators.ok_or_else(|| panic(PANIC_MEMORY, at))?,
                    |len, item| len.checked_add(text(item).len()),
                )
                .ok_or_else(|| panic(PANIC_MEMORY, at))?;
            let mut out = allocate(len, fuel)?;
            for (i, item) in items.iter().enumerate() {
                if i != 0 {
                    out.push_str(sep);
                }
                out.push_str(text(item));
            }
            out
        }
        TextOp::Encode(n) => {
            let character = encode(number(n));
            let mut out = allocate(character.len_utf8(), fuel)?;
            out.push(character);
            out
        }
        TextOp::FromInt(n) => {
            let n = number(n);
            let digits = n.unsigned_abs().checked_ilog10().unwrap_or(0) as usize + 1;
            let mut out = allocate(digits + usize::from(n < 0), fuel)?;
            write!(out, "{n}").unwrap();
            out
        }
        TextOp::FromFloat(n) => {
            let spelled = float::text(decimal(n));
            let mut out = allocate(spelled.len(), fuel)?;
            out.push_str(&spelled);
            out
        }
        TextOp::Fixed(n, digits) => {
            let digits = number(digits);
            if !(0..=float::MOST_DIGITS).contains(&digits) {
                return Err(panic(PANIC_DIGITS, at));
            }
            let spelled = float::fixed(decimal(n), digits as usize);
            let mut out = allocate(spelled.len(), fuel)?;
            out.push_str(&spelled);
            out
        }
    };
    Ok(Value::Str(owned(data, remaining)))
}

/// Text that counts toward the memory limit until its last copy is gone. The caller
/// has checked that it fits.
fn owned(data: String, remaining: &Rc<Cell<usize>>) -> Text {
    if data.is_empty() {
        return Text::Empty;
    }
    remaining.set(remaining.get() - data.len() - BUFFER_OVERHEAD);
    Text::Computed(Rc::new(Buffer {
        data,
        remaining: remaining.clone(),
    }))
}

/// Text that came from outside.
pub(super) fn received(
    data: String,
    span: Span,
    fuel: &mut Option<u64>,
    remaining: &Rc<Cell<usize>>,
) -> Result<Text, Trap> {
    if data.len() > longest(remaining) {
        return Err(panic(PANIC_MEMORY, span));
    }
    charge(fuel, data.len())?;
    Ok(owned(data, remaining))
}

/// The character with this number, or `�` for a number without one.
pub fn encode(number: i32) -> char {
    let character = u32::try_from(number).ok().and_then(char::from_u32);
    character.unwrap_or(char::REPLACEMENT_CHARACTER)
}

/// How long a new text may be now.
pub(super) fn longest(remaining: &Cell<usize>) -> usize {
    let free = remaining.get().saturating_sub(BUFFER_OVERHEAD);
    free.min(i32::MAX as usize)
}
