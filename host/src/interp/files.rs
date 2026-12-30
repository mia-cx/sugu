//! What reading a file can give, on every target. `disk.rs` reads in a real folder.
use super::input;

/// A file may have this many bytes.
pub const LARGEST_FILE: usize = 64 << 20;

/// Why a file couldn't be read. `std::files` knows these numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileError {
    /// The name isn't allowed, or leads through a symbolic link.
    Disallowed = 1,
    /// Nothing has this name.
    Missing = 2,
    /// It is a folder, or something else that isn't a regular file.
    NotAFile = 3,
    /// It has more than 67,108,864 bytes.
    TooLarge = 4,
    /// It isn't valid UTF-8.
    NotText = 5,
    /// Anything else, such as a file that this user can't open.
    Failed = 6,
}

/// What a `provide` block gives a test, up to the end of the block.
pub(super) struct Provided {
    /// How many blocks were open when it began.
    pub blocks: usize,
    pub input: Option<input::Provided>,
    /// The map of files, from the start of all locals.
    pub files: Option<super::Place>,
}
