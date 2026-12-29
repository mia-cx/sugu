//! Stand-in for the Ditherette engine behind a C ABI. Built as a static library for native and
//! linked Wasm, and as a separate Wasm module for JavaScript output. See ../native-interop.md.

use std::{ffi::c_void, panic::AssertUnwindSafe, slice};

const OK: u32 = 0;
const INVALID_IMAGE: u32 = 2;
const UNSUPPORTED_OPERATION: u32 = 5;
const RUNTIME: u32 = 13;
const CANCELLED: u32 = 14;

const INVERT: u32 = 0;
/// Panics halfway, to exercise the boundary.
const PANIC: u32 = 1;

/// Packed RGBA8, borrowed from the caller for one call.
#[repr(C)]
pub struct Pixels {
    data: *mut u8,
    len: usize,
    width: u32,
    height: u32,
}

/// Called between rows. A nonzero return cancels. It must not unwind or `longjmp`.
#[repr(C)]
pub struct Control {
    ctx: *mut c_void,
    poll: Option<unsafe extern "C" fn(ctx: *mut c_void, done: u32, total: u32) -> u32>,
}

/// Changes `pixels` in place and returns a status. After any failure the bytes are still
/// initialised, but their content is unspecified.
///
/// # Safety
/// `pixels` and `control` are valid for the call, and nothing else touches the bytes during it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dth_apply(pixels: *const Pixels, op: u32, control: *const Control) -> u32 {
    std::panic::catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller guarantees both pointers.
        let (pixels, control) = unsafe { (&*pixels, &*control) };
        apply(pixels, op, control).err().unwrap_or(OK)
    }))
    .unwrap_or(RUNTIME)
}

fn apply(pixels: &Pixels, op: u32, control: &Control) -> Result<(), u32> {
    let expected = u64::from(pixels.width) * u64::from(pixels.height) * 4;
    if pixels.data.is_null() || expected == 0 || pixels.len as u64 != expected {
        return Err(INVALID_IMAGE);
    }
    if !matches!(op, INVERT | PANIC) {
        return Err(UNSUPPORTED_OPERATION);
    }
    // SAFETY: non-null, and the caller lends exactly `len` bytes exclusively.
    let bytes = unsafe { slice::from_raw_parts_mut(pixels.data, pixels.len) };
    for (y, row) in bytes
        .chunks_exact_mut(pixels.width as usize * 4)
        .enumerate()
    {
        if let Some(poll) = control.poll {
            // SAFETY: the caller supplied `ctx` for this function.
            if unsafe { poll(control.ctx, y as u32, pixels.height) } != 0 {
                return Err(CANCELLED);
            }
        }
        if op == PANIC && y as u32 == pixels.height / 2 {
            panic!("engine bug");
        }
        for pixel in row.chunks_exact_mut(4) {
            for channel in &mut pixel[..3] {
                *channel = 255 - *channel;
            }
        }
    }
    Ok(())
}

/// Memory for a caller in another Wasm module, which cannot lend its own.
#[unsafe(no_mangle)]
pub extern "C" fn dth_alloc(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()).cast()
}

/// # Safety
/// `data` came from `dth_alloc(len)` and is freed once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dth_free(data: *mut u8, len: usize) {
    drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(data, len)) });
}
