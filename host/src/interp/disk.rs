//! Reads and writes files in one folder and never leaves it. The same rules as `folder.c`.
use std::ffi::{CString, c_char, c_int};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

use super::files::{FileError, LARGEST_FILE, WriteError, WriteMode};

unsafe extern "C" {
    fn openat(folder: c_int, name: *const c_char, flags: c_int, ...) -> c_int;
    fn readlinkat(folder: c_int, name: *const c_char, to: *mut c_char, size: usize) -> isize;
    fn linkat(
        from: c_int,
        old: *const c_char,
        to: c_int,
        new: *const c_char,
        flags: c_int,
    ) -> c_int;
    fn renameat(from: c_int, old: *const c_char, to: c_int, new: *const c_char) -> c_int;
    fn unlinkat(folder: c_int, name: *const c_char, flags: c_int) -> c_int;
}

// A wrong number here would follow links without a word, so only checked ones count.
#[cfg(not(any(
    target_os = "macos",
    all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    )
)))]
compile_error!("check the numbers in this file for this target, then add it here");

#[cfg(target_os = "macos")]
mod flag {
    pub const NONBLOCK: i32 = 0x4;
    pub const NOFOLLOW: i32 = 0x100;
    pub const DIRECTORY: i32 = 0x10_0000;
    pub const CLOEXEC: i32 = 0x100_0000;
    pub const CREATE: i32 = 0x200;
    pub const EXCLUSIVE: i32 = 0x800;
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
    pub const CREATE: i32 = 0o100;
    pub const EXCLUSIVE: i32 = 0o200;
    pub const LOOP: i32 = 40;
}
const FOR_WRITING: i32 = 1; // O_WRONLY
const NOTHING: i32 = 2; // ENOENT
const TAKEN: i32 = 17; // EEXIST
const A_FOLDER: i32 = 21; // EISDIR
const NOT_A_LINK: i32 = 22; // EINVAL, from `readlinkat`
// Opening a socket gives one of these, depending on the system.
const NO_SUCH_DEVICE: i32 = 6; // ENXIO
const NOT_SUPPORTED: i32 = if cfg!(target_os = "macos") { 102 } else { 95 }; // EOPNOTSUPP
const NOT_A_FOLDER: i32 = 20; // ENOTDIR
const NAME_TOO_LONG: i32 = if cfg!(target_os = "macos") { 63 } else { 36 };

/// A folder that was opened once. Whoever moves or replaces it later changes nothing
/// about which folder this is.
pub struct Folder(OwnedFd);

impl Folder {
    /// The way to the folder may lead through links, because the caller chose it.
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        // Anything else fails at once, also a named pipe that nobody writes to.
        let flags = flag::DIRECTORY | flag::NONBLOCK;
        let folder = OpenOptions::new()
            .read(true)
            .custom_flags(flags)
            .open(path)?;
        Ok(Self(folder.into()))
    }

    /// The text of a file, by a name with parts between `/`.
    pub fn read(&self, name: &str) -> Result<String, FileError> {
        let (folder, last) = self.reach(name)?;
        let folder = folder.as_ref().unwrap_or(&self.0);
        let file =
            open(folder, &last, flag::NONBLOCK).map_err(|error| match error.raw_os_error() {
                Some(flag::LOOP) => FileError::Disallowed,
                Some(NOTHING | NAME_TOO_LONG) => FileError::Missing,
                Some(NO_SUCH_DEVICE | NOT_SUPPORTED) => FileError::NotAFile,
                _ => FileError::Failed,
            })?;
        read_file(file)
    }

    /// Gives a file this text. Whoever opens it sees all of the old text or all of the new
    /// one. The new text goes into a file of its own first, which then takes the name.
    pub fn write(&self, name: &str, text: &str, how: WriteMode) -> Result<(), WriteError> {
        let (folder, last) = self.reach(name).map_err(|error| match error {
            FileError::Disallowed => WriteError::Disallowed,
            FileError::Missing => WriteError::Missing,
            _ => WriteError::Failed,
        })?;
        let folder = folder.as_ref().unwrap_or(&self.0);
        if text.len() > LARGEST_FILE {
            return Err(WriteError::TooLarge);
        }
        let mode = match how {
            WriteMode::Create if exists(folder, &last) => return Err(WriteError::AlreadyExists),
            WriteMode::Create => None,
            WriteMode::Overwrite => replaceable(folder, &last)?,
        };
        let mut hidden = Hidden::new(folder, mode).map_err(|_| WriteError::Failed)?;
        let written = hidden.file.write_all(text.as_bytes());
        written.map_err(|_| WriteError::Failed)?;
        hidden.publish(&last, how)
    }

    /// The folder that the last part of a name lies in, or `None` for this one.
    fn reach(&self, name: &str) -> Result<(Option<OwnedFd>, CString), FileError> {
        let mut parts = name.split('/').peekable();
        let mut folder: Option<OwnedFd> = None;
        while let Some(part) = parts.next() {
            // `std::files` has checked the name. This is the last place that could notice.
            if matches!(part, "" | "." | "..") || part.len() > 255 {
                return Err(FileError::Disallowed);
            }
            let part = CString::new(part).map_err(|_| FileError::Disallowed)?;
            if parts.peek().is_none() {
                return Ok((folder, part));
            }
            folder = Some(enter(folder.as_ref().unwrap_or(&self.0), &part)?);
        }
        unreachable!("splitting gives at least one part")
    }
}

/// Whether anything has this name, also a link that leads nowhere.
fn exists(folder: &OwnedFd, name: &CString) -> bool {
    let mut target = 0;
    // SAFETY: the name ends with a zero byte, and at most one byte is written.
    let link = unsafe { readlinkat(folder.as_raw_fd(), name.as_ptr(), &raw mut target, 1) };
    link >= 0 || io::Error::last_os_error().raw_os_error() == Some(NOT_A_LINK)
}

/// The permissions of a file that may be replaced, or `None` if there is none. It is opened
/// as if to write into it, because a rename alone would also replace one that is read-only.
fn replaceable(folder: &OwnedFd, name: &CString) -> Result<Option<u32>, WriteError> {
    let old = match open(folder, name, FOR_WRITING | flag::NONBLOCK) {
        Ok(old) => File::from(old),
        Err(error) => {
            return match error.raw_os_error() {
                Some(NOTHING) => Ok(None),
                Some(flag::LOOP) => Err(WriteError::Disallowed),
                Some(A_FOLDER | NO_SUCH_DEVICE | NOT_SUPPORTED) => Err(WriteError::NotAFile),
                _ => Err(WriteError::Failed),
            };
        }
    };
    let about = old.metadata().map_err(|_| WriteError::Failed)?;
    if !about.is_file() {
        return Err(WriteError::NotAFile);
    }
    Ok(Some(about.permissions().mode() & 0o777))
}

/// A new file beside the wanted one, which is removed unless it takes its name.
struct Hidden<'f> {
    folder: &'f OwnedFd,
    name: CString,
    file: File,
    renamed: bool,
}

impl<'f> Hidden<'f> {
    fn new(folder: &'f OwnedFd, mode: Option<u32>) -> io::Result<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        // Nobody else can read it before it has the permissions of the old file.
        let first: u32 = if mode.is_some() { 0o600 } else { 0o666 };
        let flags = FOR_WRITING | flag::CREATE | flag::EXCLUSIVE | flag::NOFOLLOW | flag::CLOEXEC;
        loop {
            let next = NEXT.fetch_add(1, Ordering::Relaxed);
            let name = format!(".sugu-{}-{next}", std::process::id());
            let name = CString::new(name).expect("no zero byte");
            // SAFETY: the name ends with a zero byte and lives through the call.
            let opened = unsafe { openat(folder.as_raw_fd(), name.as_ptr(), flags, first) };
            if opened < 0 {
                let error = io::Error::last_os_error();
                // Left behind by a program that was stopped by force.
                let again = error.raw_os_error() == Some(TAKEN);
                if again || error.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(error);
            }
            // SAFETY: the call above just gave this descriptor to us alone.
            let file = File::from(unsafe { OwnedFd::from_raw_fd(opened) });
            let hidden = Self {
                folder,
                name,
                file,
                renamed: false,
            };
            if let Some(mode) = mode {
                let mode = std::fs::Permissions::from_mode(mode);
                hidden.file.set_permissions(mode)?;
            }
            return Ok(hidden);
        }
    }

    /// Takes the name in one step.
    fn publish(mut self, name: &CString, how: WriteMode) -> Result<(), WriteError> {
        let folder = self.folder.as_raw_fd();
        // SAFETY: both names end with a zero byte and live through the calls.
        let done = unsafe {
            match how {
                WriteMode::Create => linkat(folder, self.name.as_ptr(), folder, name.as_ptr(), 0),
                WriteMode::Overwrite => renameat(folder, self.name.as_ptr(), folder, name.as_ptr()),
            }
        };
        if done == 0 {
            self.renamed = how == WriteMode::Overwrite;
            return Ok(());
        }
        Err(match io::Error::last_os_error().raw_os_error() {
            Some(TAKEN) if how == WriteMode::Create => WriteError::AlreadyExists,
            Some(A_FOLDER) => WriteError::NotAFile,
            _ => WriteError::Failed,
        })
    }
}

impl Drop for Hidden<'_> {
    fn drop(&mut self) {
        if !self.renamed {
            // SAFETY: the name ends with a zero byte and lives through the call.
            unsafe { unlinkat(self.folder.as_raw_fd(), self.name.as_ptr(), 0) };
        }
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
