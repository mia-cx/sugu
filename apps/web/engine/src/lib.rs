//! Runs the Sugu interpreter in a web page. `public/engine.js` is the only
//! caller.

use std::cell::RefCell;
use sugu::{CompileError, Runtime, Script, Value};

/// Steps one call may take before it is stopped, so a slip in the editor ends
/// with a message.
const FUEL_PER_CALL: u64 = 20_000;

#[derive(Default)]
struct State {
    runtime: Runtime,
    script: Option<Script>,
    results: Vec<i32>,
    error: String,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

/// Room for `len` bytes of source, which [`compile`] takes back.
#[unsafe(no_mangle)]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()).cast()
}

/// Whether the source compiles. If not, the error text says why.
///
/// # Safety
/// `source` comes from [`alloc`] with the same `len` and isn't used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn compile(source: *mut u8, len: usize) -> bool {
    let source = unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(source, len)) };
    let source = String::from_utf8_lossy(&source);
    STATE.with_borrow_mut(|state| match state.runtime.compile(&source) {
        Ok(script) => {
            state.script = Some(script);
            true
        }
        Err(error) => {
            state.error = match error {
                CompileError::Source(found) => found
                    .iter()
                    .map(|one| format!("{}:{}: {}", one.span.line, one.span.col, one.message))
                    .collect::<Vec<_>>()
                    .join("\n"),
                other => format!("{other:?}"),
            };
            false
        }
    })
}

/// Calls the function `name` once for each list of `width` numbers in `args`,
/// which holds `len` bytes. False when a call fails, with the reason in the
/// error text.
///
/// # Safety
/// `name` and `args` come from [`alloc`] with the same lengths and aren't used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn call(
    name: *mut u8,
    name_len: usize,
    args: *mut u8,
    len: usize,
    width: usize,
) -> bool {
    let take = |at, len| unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(at, len)) };
    let (name, args) = (take(name, name_len), take(args, len));
    let name = String::from_utf8_lossy(&name);
    let numbers: Vec<Value> = args
        .chunks_exact(4)
        .map(|n| i32::from_le_bytes([n[0], n[1], n[2], n[3]]).into())
        .collect();
    STATE.with_borrow_mut(|state| {
        let Some(script) = &state.script else {
            state.error = "nothing has compiled yet".into();
            return false;
        };
        state.runtime.set_fuel(FUEL_PER_CALL);
        state.results.clear();
        for args in numbers.chunks_exact(width) {
            let result = state.runtime.call(script, &name, args);
            // The page has nowhere to show what a script prints.
            state.runtime.take_output();
            state.runtime.take_errors();
            match result {
                Ok(Some(Value::Int(n))) => state.results.push(n),
                Ok(_) => {
                    state.error = format!("`{name}` must return an Int");
                    return false;
                }
                Err(error) => {
                    state.error = error.to_string();
                    return false;
                }
            }
        }
        true
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn results() -> *const i32 {
    STATE.with_borrow(|state| state.results.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn error() -> *const u8 {
    STATE.with_borrow(|state| state.error.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn error_len() -> usize {
    STATE.with_borrow(|state| state.error.len())
}
