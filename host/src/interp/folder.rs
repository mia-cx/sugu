//! Reads files in one folder and never leaves it. The same rules as `folder.c`.
use std::ffi::{CString, c_char, c_int};
use std::fs::File;
use std::io::{self, Read};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::Path;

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

unsafe extern "C" {
    fn openat(folder: c_int, name: *const c_char, flags: c_int, ...) -> c_int;
    fn readlinkat(folder: c_int, name: *const c_char, to: *mut c_char, size: usize) -> isize;
}

#[cfg(target_os = "macos")]
mod flag {
    pub const NONBLOCK: i32 = 0x4;
    pub const NOFOLLOW: i32 = 0x100;
    pub const DIRECTORY: i32 = 0x10_0000;
    pub const CLOEXEC: i32 = 0x100_0000;
    pub const LOOP: i32 = 62;
}
#[cfg(not(target_os = "macos"))]
mod flag {
    pub const NONBLOCK: i32 = 0o4000;
    #[cfg(target_arch = "aarch64")]
    pub const NOFOLLOW: i32 = 0o100_000;
    #[cfg(not(target_arch = "aarch64"))]
    pub const NOFOLLOW: i32 = 0o400_000;
    #[cfg(target_arch = "aarch64")]
    pub const DIRECTORY: i32 = 0o40_000;
    #[cfg(not(target_arch = "aarch64"))]
    pub const DIRECTORY: i32 = 0o200_000;
    pub const CLOEXEC: i32 = 0o2_000_000;
    pub const LOOP: i32 = 40;
}
const NOTHING: i32 = 2; // ENOENT
const NO_SUCH_DEVICE: i32 = 6; // ENXIO, for a socket
const NOT_A_FOLDER: i32 = 20; // ENOTDIR
const NAME_TOO_LONG: i32 = if cfg!(target_os = "macos") { 63 } else { 36 };

/// A folder that was opened once. Whoever moves or replaces it later changes nothing
/// about which folder this is.
pub struct Folder(OwnedFd);

impl Folder {
    /// The way to the folder may lead through links, because the caller chose it.
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        let folder = File::open(path)?;
        if !folder.metadata()?.is_dir() {
            return Err(io::Error::from_raw_os_error(NOT_A_FOLDER));
        }
        Ok(Self(folder.into()))
    }

    /// The text of a file, by a name with parts between `/`.
    pub fn read(&self, name: &str) -> Result<String, FileError> {
        let mut parts = name.split('/').peekable();
        let mut folder: Option<OwnedFd> = None;
        while let Some(part) = parts.next() {
            // `std::files` has checked the name. This is the last place that could notice.
            if matches!(part, "" | "." | "..") {
                return Err(FileError::Disallowed);
            }
            let part = CString::new(part).map_err(|_| FileError::Disallowed)?;
            let from = folder.as_ref().unwrap_or(&self.0);
            if parts.peek().is_some() {
                folder = Some(enter(from, &part)?);
                continue;
            }
            return read_file(open(from, &part, flag::NONBLOCK).map_err(|error| {
                match error.raw_os_error() {
                    Some(flag::LOOP) => FileError::Disallowed,
                    Some(NOTHING | NAME_TOO_LONG) => FileError::Missing,
                    Some(NO_SUCH_DEVICE) => FileError::NotAFile,
                    _ => FileError::Failed,
                }
            })?);
        }
        unreachable!("splitting gives at least one part")
    }
}

/// Opens without following a link in the last place.
fn open(folder: &OwnedFd, name: &CString, flags: c_int) -> io::Result<OwnedFd> {
    let flags = flags | flag::NOFOLLOW | flag::CLOEXEC;
    loop {
        // SAFETY: the name ends with a zero byte and lives through the call.
        let opened = unsafe { openat(folder.as_raw_fd(), name.as_ptr(), flags) };
        if opened >= 0 {
            // SAFETY: the call above just gave this descriptor to us alone.
            return Ok(unsafe { OwnedFd::from_raw_fd(opened) });
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

fn enter(folder: &OwnedFd, name: &CString) -> Result<OwnedFd, FileError> {
    open(folder, name, flag::DIRECTORY).map_err(|error| match error.raw_os_error() {
        Some(flag::LOOP) => FileError::Disallowed,
        // Linux says this about a link as well.
        Some(NOT_A_FOLDER) => {
            let mut target = 0;
            // SAFETY: as above, and at most one byte is written.
            let link = unsafe { readlinkat(folder.as_raw_fd(), name.as_ptr(), &raw mut target, 1) };
            if link >= 0 {
                FileError::Disallowed
            } else {
                FileError::Missing
            }
        }
        Some(NOTHING | NAME_TOO_LONG) => FileError::Missing,
        _ => FileError::Failed,
    })
}

fn read_file(file: OwnedFd) -> Result<String, FileError> {
    let file = File::from(file);
    let about = file.metadata().map_err(|_| FileError::Failed)?;
    if !about.is_file() {
        return Err(FileError::NotAFile);
    }
    if about.len() > LARGEST_FILE as u64 {
        return Err(FileError::TooLarge);
    }
    let mut bytes = Vec::new();
    // It can grow in the meantime.
    let most = LARGEST_FILE as u64 + 1;
    file.take(most)
        .read_to_end(&mut bytes)
        .map_err(|_| FileError::Failed)?;
    if bytes.len() > LARGEST_FILE {
        return Err(FileError::TooLarge);
    }
    String::from_utf8(bytes).map_err(|_| FileError::NotText)
}

/// What a `provide` block gives a test, up to the end of the block.
pub(super) struct Provided {
    /// How many blocks were open when it began.
    pub blocks: usize,
    pub input: Option<input::Provided>,
    /// The map of files, from the start of all locals.
    pub files: Option<super::Place>,
}
