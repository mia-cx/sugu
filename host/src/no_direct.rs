//! Stands for the direct generator on systems that it can't generate code for.
use crate::world::{Outcome, Refused, World};
use sugu::package::Plan;

pub fn run(_: &Plan, _: World<'_>) -> Result<Outcome, Refused> {
    Err("this version has no direct generator for this system".into())
}
