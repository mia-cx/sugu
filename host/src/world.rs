//! What the command line hands to the direct generator, and what comes back.
use std::io::Write;
use std::rc::Rc;
use sugu::interp::{Input, ReadFile, Trap, WriteFile};

/// What the command line lets a program use.
// Nobody reads it on a system without the generator.
#[allow(dead_code)]
pub struct World<'a> {
    pub arguments: &'a [Rc<str>],
    pub input: &'a mut Input,
    pub files: Option<&'a mut ReadFile<'a>>,
    pub writer: Option<&'a mut WriteFile<'a>>,
    pub out: &'a mut dyn Write,
    pub err: &'a mut dyn Write,
}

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
    #[cfg_attr(not(feature = "direct"), expect(unused))]
    pub releases: Vec<(String, usize)>,
}
