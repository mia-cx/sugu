//! What the command line hands to the direct generator, and what comes back.
use crate::interp::Trap;
pub use crate::interp::World;
use std::rc::Rc;

/// Why a program didn't start. Nothing of it ran, so something else can still run it.
#[derive(Debug)]
pub struct Refused(pub String);

impl From<&str> for Refused {
    fn from(reason: &str) -> Self {
        Self(reason.into())
    }
}

/// How a program that started has ended. It must never run a second time.
pub struct Outcome {
    pub result: Result<u8, (Rc<str>, Trap)>,
    /// Text, lists or maps were still alive at the end. That is a mistake of the
    /// generator, which only `sugu direct` reports.
    pub leaked: bool,
    #[cfg(test)]
    #[cfg_attr(not(generator), expect(unused))]
    pub releases: Vec<(String, usize)>,
}
