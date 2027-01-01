//! The only transition from compiler data to executable instructions.
use super::Runtime;
use std::ffi::c_void;
use std::{io, ptr};

const READ: i32 = 1;
const WRITE: i32 = 2;
const EXEC: i32 = 4;
const PRIVATE: i32 = 2;

unsafe extern "C" {
    fn mmap(
        addr: *mut c_void,
        len: usize,
        prot: i32,
        flags: i32,
        fd: i32,
        offset: i64,
    ) -> *mut c_void;
    fn munmap(addr: *mut c_void, len: usize) -> i32;
    #[cfg(target_os = "linux")]
    fn mprotect(addr: *mut c_void, len: usize, prot: i32) -> i32;
    #[cfg(target_os = "macos")]
    fn pthread_jit_write_protect_np(enabled: i32);
    #[cfg(target_os = "macos")]
    fn sys_icache_invalidate(addr: *mut c_void, len: usize);
}

pub(super) struct Mapping(*mut c_void, usize);

impl Drop for Mapping {
    fn drop(&mut self) {
        // SAFETY: we own this mapping and no call can outlive it.
        unsafe { munmap(self.0, self.1) };
    }
}

/// Publish a complete image once. The caller keeps it for as many calls as needed.
pub(super) fn map(code: &[u8]) -> io::Result<Mapping> {
    #[cfg(target_os = "linux")]
    let (access, flags) = (READ | WRITE, PRIVATE | 0x20); // MAP_ANONYMOUS
    #[cfg(target_os = "macos")]
    let (access, flags) = (READ | WRITE | EXEC, PRIVATE | 0x1000 | 0x800); // MAP_ANON, MAP_JIT

    // SAFETY: anonymous allocation, no fixed address or backing file.
    let address = unsafe { mmap(ptr::null_mut(), code.len(), access, flags, -1, 0) };
    if address as isize == -1 {
        return Err(io::Error::last_os_error());
    }
    let mapping = Mapping(address, code.len());
    // SAFETY: copy exactly the allocated length. On Apple silicon MAP_JIT
    // uses per-thread write protection. Nothing may unwind while it is off.
    unsafe {
        #[cfg(target_os = "macos")]
        pthread_jit_write_protect_np(0);
        ptr::copy_nonoverlapping(code.as_ptr(), address.cast(), code.len());
        #[cfg(target_os = "macos")]
        {
            pthread_jit_write_protect_np(1);
            sys_icache_invalidate(address, code.len());
        }
        #[cfg(target_os = "linux")]
        if mprotect(address, code.len(), READ | EXEC) != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(mapping)
}

impl Mapping {
    pub(super) fn address(&self) -> usize { self.0 as usize }
    /// The caller must supply a linked entry in this mapping with the generated ABI,
    /// its own runtime, a frame limit that fits the caller's stack, a zeroed result
    /// slot and one word per parameter. Unused trailing words are ignored.
    pub(super) unsafe fn call(
        &self,
        start: usize,
        runtime: &mut Runtime,
        frames: usize,
        result: &mut usize,
        [a, b, c, d]: [usize; 4],
    ) -> usize {
        type Entry = unsafe extern "C" fn(
            &mut Runtime,
            usize,
            &mut usize,
            usize,
            usize,
            usize,
            usize,
        ) -> usize;
        // SAFETY: the caller checked the signature and offset. The mapping remains
        // executable and the runtime exclusively borrowed for the whole call.
        unsafe {
            let entry: Entry = std::mem::transmute(self.0.byte_add(start));
            entry(runtime, frames, result, a, b, c, d)
        }
    }
}
