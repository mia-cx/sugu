//! Reads and writes files in one folder and never leaves it. The same rules as `folder.c`.
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::fs::{File, Metadata, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, BorrowedFd, FromRawFd, IntoRawFd, OwnedFd};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt, fchown};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

use super::files::{Entry, EntryKind, FileError, LARGEST_FILE, ListError, WriteError, WriteMode};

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
    fn close(file: c_int) -> c_int;
    // The plain names stand for an older layout there.
    #[cfg_attr(
        all(target_os = "macos", target_arch = "x86_64"),
        link_name = "fdopendir$INODE64"
    )]
    fn fdopendir(folder: c_int) -> *mut c_void;
    #[cfg_attr(
        all(target_os = "macos", target_arch = "x86_64"),
        link_name = "readdir$INODE64"
    )]
    fn readdir(listing: *mut c_void) -> *const Dirent;
    fn closedir(listing: *mut c_void) -> c_int;
    #[cfg_attr(target_os = "macos", link_name = "__error")]
    #[cfg_attr(not(target_os = "macos"), link_name = "__errno_location")]
    fn errno() -> *mut c_int;
}

/// Only the parts that count. The name goes on until its zero byte.
#[repr(C)]
struct Dirent {
    _numbers: [u64; 2],
    _length: u16,
    #[cfg(target_os = "macos")]
    _name_length: u16,
    kind: u8,
    name: [c_char; 0],
}

const UNKNOWN: u8 = 0; // DT_UNKNOWN, the same as the others on Linux and macOS
const DIRECTORY: u8 = 4;
const REGULAR: u8 = 8;
const LINK: u8 = 10;

// A wrong number here would follow links without a word, so only checked ones count.
// `processes.rs` has a few numbers of its own.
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
pub struct Folder {
    folder: OwnedFd,
    /// The numbers of this folder and of those that it lies in, if the way there is open.
    above: Option<Vec<Number>>,
    /// Whether it belongs to a build.
    workspace: bool,
}

/// The disk and the number on it, by which the system knows a folder under any name.
type Number = (u64, u64);

fn number(about: &Metadata) -> Number {
    (about.dev(), about.ino())
}

impl Folder {
    /// The way to the folder may lead through links, because the caller chose it.
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        // Anything else fails at once, also a named pipe that nobody writes to.
        let flags = flag::DIRECTORY | flag::NONBLOCK;
        let folder = OpenOptions::new()
            .read(true)
            .custom_flags(flags)
            .open(&path)?;
        let this = number(&folder.metadata()?);
        let path = path.as_ref().canonicalize();
        let workspace = path.as_ref().is_ok_and(|path| {
            let mut parts = path.iter().filter_map(|part| part.to_str());
            parts.any(crate::cache::is_workspace)
        });
        let above = path.and_then(|path| {
            let above = path.ancestors().map(|path| Ok(number(&path.metadata()?)));
            above.chain([Ok(this)]).collect::<io::Result<_>>()
        });
        // Only writing needs to know what lies above.
        let above = above.ok();
        Ok(Self {
            folder: folder.into(),
            above,
            workspace,
        })
    }

    /// The text of a file, by a name with parts between `/`.
    pub fn read(&self, name: &str) -> Result<String, FileError> {
        let (folder, last) = self.reach(name, None)?;
        let folder = folder.as_ref().unwrap_or(&self.folder);
        let file =
            open(folder, &last, flag::NONBLOCK).map_err(|error| match error.raw_os_error() {
                Some(flag::LOOP) => FileError::Disallowed,
                Some(NOTHING | NAME_TOO_LONG) => FileError::Missing,
                Some(NO_SUCH_DEVICE | NOT_SUPPORTED) => FileError::NotAFile,
                _ => FileError::Failed,
            })?;
        read_file(file)
    }

    /// What lies directly in a folder, by a name as for [`Folder::read`], or `"."` for this
    /// one. In no particular order.
    pub fn list(&self, name: &str) -> Result<Vec<Entry>, ListError> {
        let opened = if name == "." {
            let here = CString::new(".").expect("it has no zero byte");
            open(&self.folder, &here, flag::DIRECTORY).map_err(|_| ListError::Failed)
        } else {
            let wrong = |error| match error {
                FileError::Disallowed => ListError::Disallowed,
                FileError::Missing => ListError::Missing,
                _ => ListError::Failed,
            };
            let (above, last) = self.reach(name, None).map_err(wrong)?;
            let above = above.as_ref().unwrap_or(&self.folder);
            enter(above, &last).map_err(|error| match wrong(error) {
                ListError::Missing if exists(above, &last) => ListError::NotAFolder,
                error => error,
            })
        };
        list_open(opened?)
    }

    /// Gives a file this text. Whoever opens it sees all of the old text or all of the new
    /// one. The new text goes into a file of its own first, which then takes the name.
    pub fn write(&self, name: &str, text: &str, how: WriteMode) -> Result<(), WriteError> {
        if text.len() > LARGEST_FILE {
            return Err(WriteError::TooLarge);
        }
        let mut passed = self.above.clone().ok_or(WriteError::Failed)?;
        // Without a safe cache, a build links what lies in such a folder.
        if self.workspace || name.split('/').any(crate::cache::is_workspace) {
            return Err(WriteError::Disallowed);
        }
        let reached = self.reach(name, Some(&mut passed));
        let (folder, last) = reached.map_err(|error| match error {
            FileError::Disallowed => WriteError::Disallowed,
            FileError::Missing => WriteError::Missing,
            _ => WriteError::Failed,
        })?;
        // Sugu links and runs what lies in its own cache. Asked only now, because another
        // Sugu may have made the cache while we were on the way.
        let cache = crate::cache::folders();
        if passed.iter().any(|folder| cache.contains(folder)) {
            return Err(WriteError::Disallowed);
        }
        let folder = folder.as_ref().unwrap_or(&self.folder);
        let old = match how {
            WriteMode::Create if exists(folder, &last) => return Err(WriteError::AlreadyExists),
            WriteMode::Create => None,
            WriteMode::Overwrite => replaceable(folder, &last)?,
        };
        let (hidden, mut file) =
            Hidden::new(folder, &last, old.as_ref()).map_err(|_| WriteError::Failed)?;
        let written = file.write_all(text.as_bytes());
        // Some disks notice only now that they are full.
        // SAFETY: the file has just given up this descriptor, so nobody else closes it.
        let closed = unsafe { close(file.into_raw_fd()) };
        if written.is_err() || closed != 0 {
            return Err(WriteError::Failed);
        }
        hidden.publish(&last, how)
    }

    /// The folder that the last part of a name lies in, or `None` for this one. Adds the
    /// numbers of the folders on the way to `passed`.
    fn reach(
        &self,
        name: &str,
        mut passed: Option<&mut Vec<Number>>,
    ) -> Result<(Option<OwnedFd>, CString), FileError> {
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
            let next = File::from(enter(folder.as_ref().unwrap_or(&self.folder), &part)?);
            if let Some(passed) = &mut passed {
                let about = next.metadata().map_err(|_| FileError::Failed)?;
                passed.push(number(&about));
            }
            folder = Some(next.into());
        }
        unreachable!("splitting gives at least one part")
    }
}

/// Closes the folder with the listing.
struct Listing(*mut c_void);

impl Drop for Listing {
    fn drop(&mut self) {
        // SAFETY: the system gave this listing to us alone.
        unsafe { closedir(self.0) };
    }
}

fn list_open(folder: OwnedFd) -> Result<Vec<Entry>, ListError> {
    // SAFETY: the descriptor is an open folder.
    let listing = unsafe { fdopendir(folder.as_raw_fd()) };
    if listing.is_null() {
        return Err(ListError::Failed);
    }
    let listing = Listing(listing);
    // From here on, it belongs to the listing.
    // SAFETY: it stays open until the listing goes, which is after its last use.
    let folder = unsafe { BorrowedFd::borrow_raw(folder.into_raw_fd()) };
    let mut entries = Vec::new();
    loop {
        // SAFETY: each thread has its own number, and the listing is open. An entry stays
        // valid until the next call, and its name ends with a zero byte.
        let (name, kind) = unsafe {
            *errno() = 0;
            let entry = readdir(listing.0);
            if entry.is_null() {
                return match *errno() {
                    0 => Ok(entries),
                    _ => Err(ListError::Failed),
                };
            }
            let name = CStr::from_ptr((&raw const (*entry).name).cast());
            (name, (&raw const (*entry).kind).read())
        };
        if matches!(name.to_bytes(), b"." | b"..") {
            continue;
        }
        let text = name.to_str().ok().filter(|name| name.len() <= 255);
        let text = text.ok_or(ListError::BadName)?.to_string();
        let kind = match kind {
            DIRECTORY => EntryKind::Folder,
            REGULAR => EntryKind::File,
            LINK => EntryKind::Link,
            UNKNOWN => ask(folder, &name.into())?,
            _ => EntryKind::Other,
        };
        entries.push(Entry { name: text, kind });
    }
}

/// Some disks don't tell the kind while listing. Asks without opening the file, which it
/// might not allow.
#[cfg(not(target_os = "macos"))]
fn ask(folder: BorrowedFd, name: &CString) -> Result<EntryKind, ListError> {
    const ONLY_THE_PLACE: c_int = 0o10_000_000; // O_PATH
    let place = open(&folder, name, ONLY_THE_PLACE).map_err(|_| ListError::Failed)?;
    let about = File::from(place).metadata();
    Ok(kind_of(about.map_err(|_| ListError::Failed)?.mode()))
}

#[cfg(target_os = "macos")]
fn ask(folder: BorrowedFd, name: &CString) -> Result<EntryKind, ListError> {
    unsafe extern "C" {
        #[cfg_attr(target_arch = "x86_64", link_name = "fstatat$INODE64")]
        fn fstatat(
            folder: c_int,
            name: *const c_char,
            about: *mut [u16; 128],
            flags: c_int,
        ) -> c_int;
    }
    const NOT_THROUGH_LINKS: c_int = 0x20; // AT_SYMLINK_NOFOLLOW
    // The system fills 144 bytes. The mode follows a number of four bytes.
    let mut about = [0; 128];
    // SAFETY: the name ends with a zero byte, and there is more room than needed.
    let failed = unsafe {
        fstatat(
            folder.as_raw_fd(),
            name.as_ptr(),
            &raw mut about,
            NOT_THROUGH_LINKS,
        )
    };
    match failed {
        0 => Ok(kind_of(about[2].into())),
        _ => Err(ListError::Failed),
    }
}

/// By the bits of a mode that say what something is, the same on Linux and macOS.
fn kind_of(mode: u32) -> EntryKind {
    match mode & 0o170_000 {
        0o100_000 => EntryKind::File,
        0o040_000 => EntryKind::Folder,
        0o120_000 => EntryKind::Link,
        _ => EntryKind::Other,
    }
}

/// Whether anything has this name, also a link that leads nowhere.
fn exists(folder: &OwnedFd, name: &CString) -> bool {
    let mut target = 0;
    // SAFETY: the name ends with a zero byte, and at most one byte is written.
    let link = unsafe { readlinkat(folder.as_raw_fd(), name.as_ptr(), &raw mut target, 1) };
    link >= 0 || io::Error::last_os_error().raw_os_error() == Some(NOT_A_LINK)
}

/// The file that may be replaced, or `None` if there is none. It is opened as if to write
/// into it, because a rename alone would also replace one that is read-only.
fn replaceable(folder: &OwnedFd, name: &CString) -> Result<Option<File>, WriteError> {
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
    Ok(Some(old))
}

/// Gives the new file the owner, group, access list and mode of the old one. If one of them
/// can't be kept, the write fails, because somebody else might be able to read the text.
fn keep(old: &File, new: &File) -> io::Result<()> {
    let (was, is) = (old.metadata()?, new.metadata()?);
    if (was.uid(), was.gid()) != (is.uid(), is.gid()) {
        fchown(new, Some(was.uid()), Some(was.gid()))?;
    }
    // New text must not run as somebody else.
    if was.mode() & 0o7000 != 0 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    access::copy(old, new)?;
    new.set_permissions(std::fs::Permissions::from_mode(was.mode() & 0o777))
}

/// Access lists, which some disks don't have.
#[cfg(target_os = "macos")]
mod access {
    use super::{AsRawFd, File, NOT_SUPPORTED, NOTHING, c_int, io};
    use std::ffi::c_void;

    unsafe extern "C" {
        fn acl_get_fd(file: c_int) -> *mut c_void;
        fn acl_init(entries: c_int) -> *mut c_void;
        fn acl_set_fd(file: c_int, list: *mut c_void) -> c_int;
        fn acl_free(list: *mut c_void) -> c_int;
    }

    struct List(*mut c_void);

    impl Drop for List {
        fn drop(&mut self) {
            // SAFETY: the system gave this list to us alone.
            unsafe { acl_free(self.0) };
        }
    }

    fn list(file: &File) -> io::Result<Option<List>> {
        // SAFETY: the descriptor is open.
        let list = unsafe { acl_get_fd(file.as_raw_fd()) };
        if !list.is_null() {
            return Ok(Some(List(list)));
        }
        let error = io::Error::last_os_error();
        match error.raw_os_error() {
            Some(NOTHING | NOT_SUPPORTED | 45) => Ok(None), // 45 is ENOTSUP
            _ => Err(error),
        }
    }

    pub fn copy(old: &File, new: &File) -> io::Result<()> {
        let wanted = match list(old)? {
            Some(list) => list,
            // A new file can get a list from its folder.
            None if list(new)?.is_none() => return Ok(()),
            // SAFETY: this only makes an empty list.
            None => List(unsafe { acl_init(1) }),
        };
        // SAFETY: the descriptor is open, and the list lives through the call.
        if wanted.0.is_null() || unsafe { acl_set_fd(new.as_raw_fd(), wanted.0) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}
#[cfg(not(target_os = "macos"))]
mod access {
    use super::{AsRawFd, File, NOT_SUPPORTED, c_char, c_int, io};
    use std::ffi::c_void;

    const LIST: *const c_char = c"system.posix_acl_access".as_ptr();
    const NONE: i32 = 61; // ENODATA
    /// Room for 511 entries. A longer list is an error.
    const ROOM: usize = 4096;

    unsafe extern "C" {
        fn fgetxattr(file: c_int, name: *const c_char, to: *mut c_void, size: usize) -> isize;
        fn fsetxattr(
            file: c_int,
            name: *const c_char,
            from: *const c_void,
            size: usize,
            flags: c_int,
        ) -> c_int;
        fn fremovexattr(file: c_int, name: *const c_char) -> c_int;
    }

    pub fn copy(old: &File, new: &File) -> io::Result<()> {
        let mut list = [0_u8; ROOM];
        // SAFETY: the name ends with a zero byte, and at most `ROOM` bytes are written.
        let size = unsafe { fgetxattr(old.as_raw_fd(), LIST, list.as_mut_ptr().cast(), ROOM) };
        let absent = |error: &io::Error| matches!(error.raw_os_error(), Some(NONE | NOT_SUPPORTED));
        let error = io::Error::last_os_error();
        let done = if size >= 0 {
            // SAFETY: the call above wrote this many bytes.
            unsafe {
                fsetxattr(
                    new.as_raw_fd(),
                    LIST,
                    list.as_ptr().cast(),
                    size as usize,
                    0,
                )
            }
        } else if absent(&error) {
            // A new file can get a list from its folder.
            // SAFETY: the name ends with a zero byte.
            unsafe { fremovexattr(new.as_raw_fd(), LIST) }
        } else {
            return Err(error);
        };
        let error = io::Error::last_os_error();
        match done == 0 || size < 0 && absent(&error) {
            true => Ok(()),
            false => Err(error),
        }
    }
}

/// A new file beside the wanted one, which is removed unless it takes its name.
struct Hidden<'f> {
    folder: &'f OwnedFd,
    name: CString,
    renamed: bool,
}

impl<'f> Hidden<'f> {
    fn new(folder: &'f OwnedFd, wanted: &CString, old: Option<&File>) -> io::Result<(Self, File)> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        // Nobody else can read it before it has the permissions of the old file.
        let first: u32 = if old.is_some() { 0o600 } else { 0o666 };
        let flags = FOR_WRITING | flag::CREATE | flag::EXCLUSIVE | flag::NOFOLLOW | flag::CLOEXEC;
        loop {
            let next = NEXT.fetch_add(1, Ordering::Relaxed);
            let name = format!(".sugu-{}-{next}", std::process::id());
            let name = CString::new(name).expect("no zero byte");
            // Some disks don't tell capital letters apart.
            if name.as_bytes().eq_ignore_ascii_case(wanted.as_bytes()) {
                continue;
            }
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
                renamed: false,
            };
            if let Some(old) = old {
                keep(old, &file)?;
            }
            return Ok((hidden, file));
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
fn open(folder: &impl AsRawFd, name: &CString, flags: c_int) -> io::Result<OwnedFd> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asking_gives_the_same_kind_as_the_list() {
        let dir = std::env::temp_dir().join(format!("sugu-kinds-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("folder")).unwrap();
        // Nobody may open this one, but its kind is no secret.
        std::fs::write(dir.join("file"), "").unwrap();
        std::fs::set_permissions(dir.join("file"), PermissionsExt::from_mode(0o000)).unwrap();
        std::os::unix::fs::symlink("nowhere", dir.join("link")).unwrap();
        let _socket = std::os::unix::net::UnixListener::bind(dir.join("socket")).unwrap();
        let folder = Folder::open(&dir).unwrap();
        let entries = folder.list(".").unwrap();
        assert_eq!(entries.len(), 4);
        for Entry { name, kind } in entries {
            let name = CString::new(name).unwrap();
            let folder = std::os::fd::AsFd::as_fd(&folder.folder);
            assert_eq!(ask(folder, &name), Ok(kind), "{name:?}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
