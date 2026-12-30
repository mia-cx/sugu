//! What starting a program can give, on every target. `processes.rs` starts real ones.

/// Both outputs together may have this many bytes.
pub const LARGEST_OUTPUT: usize = 16 << 20;

/// All arguments together may have this many bytes, with one more for each. Neither Linux nor
/// macOS starts a program with as many, so nobody has to copy them to find out.
pub const MOST_ARGUMENTS: usize = 8 << 20;

/// Why a program didn't run to its end. `std::process` knows these numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunError {
    /// Nobody allowed a program with this name.
    NotAllowed = 1,
    /// An argument contains a NUL character.
    BadArgument = 2,
    /// Both outputs together went past 16,777,216 bytes.
    TooLarge = 3,
    /// The system couldn't start it.
    Failed = 4,
}

/// What a program did that ran to its end.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ran {
    /// 0 to 255, or the number of the signal that ended it with a minus.
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
}
