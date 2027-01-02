//! Stands for the direct generator on systems that it can't generate code for.
use crate::package::Plan;
pub use crate::world::{Outcome, Refused, World};

/// Declines before execution on targets without a generator.
pub fn run(_: &Plan, _: World<'_>) -> Result<Outcome, Refused> {
    Err("this version has no direct generator for this system".into())
}

pub(crate) enum Entry {}

impl Entry {
    pub fn prepare(_: &crate::ir::Program, _: &str, _: bool) -> Option<Self> {
        None
    }
}
