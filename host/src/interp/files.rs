//! What reading and writing a file can give, on every target. `disk.rs` does it in a real
//! folder.
use super::input;

use super::text::Text;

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

/// Whether a file with this name and text is too large. A list of a folder has no such limit.
pub fn too_large(name: &str, text: &str) -> bool {
    text.len() > LARGEST_FILE && !name.ends_with('/')
}

/// Why a folder couldn't be listed. `std::files` knows these numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListError {
    /// The name isn't allowed, or leads through a symbolic link.
    Disallowed = 1,
    /// Nothing has this name.
    Missing = 2,
    /// It is a file, or something else.
    NotAFolder = 3,
    /// Something in it has a name that isn't valid UTF-8 or has more than 255 bytes.
    BadName = 5,
    /// Anything else, such as a folder that this user can't look into.
    Failed = 6,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Folder,
    /// A symbolic link, which nothing follows.
    Link,
    /// Anything else, such as a named pipe.
    Other,
}

/// Something in a folder, by the last part of its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub kind: EntryKind,
}

/// Whether `std::files` would let this name through.
pub(super) fn allowed(name: &str) -> bool {
    let part = |part: &str| !matches!(part, "" | "." | "..") && part.len() <= 255;
    !name.contains('\0') && name.split('/').all(part)
}

/// Answers a read for a name with a `/` at the end, which asks for a folder. Each entry
/// becomes a letter for its kind, its name and a `/`, in the order of the names.
pub fn listing(entries: Result<Vec<Entry>, ListError>) -> Result<String, FileError> {
    let mut entries = entries.map_err(|error| match error {
        ListError::Disallowed => FileError::Disallowed,
        ListError::Missing => FileError::Missing,
        ListError::NotAFolder => FileError::NotAFile,
        ListError::BadName => FileError::NotText,
        ListError::Failed => FileError::Failed,
    })?;
    crate::gather::sort_by(&mut entries, &|a, b| a.name.cmp(&b.name));
    let mut text = String::new();
    for Entry { name, kind } in entries {
        // A host can give anything.
        if !allowed(&name) || name.contains('/') {
            return Err(FileError::NotText);
        }
        text.push(match kind {
            EntryKind::File => 'F',
            EntryKind::Folder => 'D',
            EntryKind::Link => 'L',
            EntryKind::Other => 'O',
        });
        text.push_str(&name);
        text.push('/');
    }
    Ok(text)
}

/// Why a file couldn't be written. `std::files` knows these numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteError {
    /// The name isn't allowed, or leads through a symbolic link.
    Disallowed = 1,
    /// A folder in the name doesn't exist.
    Missing = 2,
    /// It is a folder, or something else that isn't a regular file.
    NotAFile = 3,
    /// The text has more than 67,108,864 bytes.
    TooLarge = 4,
    /// Anything else, such as a full disk or a file that this user can't change.
    Failed = 6,
    /// Something has this name.
    AlreadyExists = 7,
}

/// What to do with a file that is there already.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteMode {
    /// Leave it alone and give [`WriteError::AlreadyExists`].
    Create,
    /// Put the new text in its place.
    Overwrite,
}

/// The programs that a test expects to start, from its list of `process::Call`.
pub(super) struct Expected {
    /// An own copy, because an early way out of the block releases the list first. It shares
    /// the texts.
    pub calls: Vec<ExpectedCall>,
    /// How many of them have started.
    pub started: usize,
    /// Where the block stands, for those that never did.
    pub span: super::Span,
}

pub(super) struct ExpectedCall {
    pub name: Text,
    pub args: Vec<Text>,
    /// The status and both outputs.
    pub result: Result<(i32, [Text; 2]), super::RunError>,
}

/// What a `provide` block gives a test, up to the end of the block.
pub(super) struct Provided {
    /// How many blocks were open when it began.
    pub blocks: usize,
    pub input: Option<input::Provided>,
    /// The maps of files to read and to write, from the start of all locals.
    pub files: Option<super::Place>,
    pub written: Option<super::Place>,
    pub calls: Option<Expected>,
}
