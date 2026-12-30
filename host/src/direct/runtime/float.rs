//! Decimal conversions use the interpreter's parser and spelling.
use super::{Runtime, number};
use crate::float;
use crate::ir::{FloatOp, PANIC_DIGITS};
use std::mem::MaybeUninit;

pub extern "C" fn remainder(a: u64, b: u64) -> u64 {
    (f64::from_bits(a) % f64::from_bits(b)).to_bits()
}

pub extern "C" fn whole(_: &Runtime, bits: u64, op: u32, dst: &mut MaybeUninit<usize>) -> usize {
    let value = f64::from_bits(bits);
    let n = match op {
        op if op == FloatOp::Round as u32 => value.round(),
        op if op == FloatOp::Floor as u32 => value.floor(),
        op if op == FloatOp::Ceil as u32 => value.ceil(),
        _ => unreachable!(),
    };
    if n < f64::from(i32::MIN) || n > f64::from(i32::MAX) {
        return 0;
    }
    dst.write(n as i32 as u32 as usize);
    1
}

pub extern "C" fn from_float(rt: &mut Runtime, bits: u64) -> usize {
    number(rt, float::text(f64::from_bits(bits)))
}

pub extern "C" fn fixed(rt: &mut Runtime, bits: u64, digits: usize) -> usize {
    if digits > float::MOST_DIGITS as usize {
        rt.message = Some(PANIC_DIGITS);
        return 0;
    }
    number(rt, float::fixed(f64::from_bits(bits), digits))
}

// Result<Float, Int> has a tag and a single word shared by both payloads.
pub extern "C" fn read_float(rt: &Runtime, text: usize, dst: &mut MaybeUninit<[usize; 2]>) {
    dst.write(match float::read(rt.pool.get(text)) {
        Ok(value) => [0, value.to_bits() as usize],
        Err(error) => [1, error as usize],
    });
}
