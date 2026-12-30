//! Stands for the direct generator on systems that it can't generate code for.
use crate::world::{Outcome, Refused, World};
use sugu::ir::Program;

pub fn run<'a>(_: &'a Program, _: World<'a>) -> Result<Outcome, Refused> {
    Err("this version has no direct generator for this system".into())
}
