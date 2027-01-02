//! An opt-in entry for a trusted script. Only the image and its trap sites
//! survive a call. No CLI cache, input, host callbacks or other services.
use super::{Layouts, Runtime, Site, link, memory, runtime};
use crate::embed::CallError;
use crate::interp::{self, Incoming, Value};
use crate::ir::{Callee, Mode, Module, PANIC_MEMORY, Program, Rvalue, Stmt, Symbol, Ty};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::atomic::AtomicBool;

// Trap numbers start at one and there are fewer traps than bytes of code.
pub(super) const OUT_OF_FUEL: u32 = u32::MAX;
pub(super) const CANCELLED: u32 = u32::MAX - 1;

// Even the largest generated frame, including the saved FP and return
// address, takes at most 4 KiB. Reserve at most 64 KiB of the caller's stack.
const MAX_FRAMES: usize = 16;
const MAX_ARGS: usize = 4;

pub(crate) struct Entry {
    pub name: Rc<str>,
    pub cancellable: bool,
    code: memory::Mapping,
    start: usize,
    traps: Vec<Site>,
}

fn integers(ty: &Ty) -> bool {
    matches!(ty, Ty::Array(item) if **item == Ty::Int)
}

/// Only statements with no variable fuel cost. The caller pays separately for each item
/// that crosses the boundary. Copies, shifts and text need their own charges.
pub(super) fn supported(stmt: &Stmt) -> bool {
    matches!(
        stmt,
        Stmt::CheckBorrow(_)
            | Stmt::Swap { .. }
            | Stmt::Push { .. }
            | Stmt::Drop(_)
            | Stmt::SetField { .. }
            | Stmt::Replace { .. }
            | Stmt::If { .. }
            | Stmt::Loop(_)
            | Stmt::Break
            | Stmt::Continue
            | Stmt::Return(_)
            | Stmt::Call {
                callee: Callee::Fn(_),
                ..
            }
            | Stmt::Assign {
                value: Rvalue::Use(_)
                    | Rvalue::Field(_)
                    | Rvalue::EmptyArray(..)
                    | Rvalue::Len(_)
                    | Rvalue::Neg { .. }
                    | Rvalue::Not(_)
                    | Rvalue::Binary { .. }
                    | Rvalue::Call {
                        callee: Callee::Fn(_),
                        ..
                    },
                ..
            }
    )
}

/// Memoise the longest path below each function. A cycle exhausts the allowance
/// before it can enter the table. Unrelated functions stay interpreted.
fn depth(
    file: &Module,
    name: &Rc<str>,
    left: usize,
    seen: &mut BTreeMap<Rc<str>, usize>,
) -> Option<usize> {
    if let Some(&known) = seen.get(name) {
        return (known <= left).then_some(known);
    }
    let left = left.checked_sub(1)?;
    let f = &file.functions[name];
    let simple = |ty: &Ty| matches!(ty, Ty::Int | Ty::Bool) || integers(ty);
    if !f.needs.is_empty()
        || f.param_modes.len() > interp::COPIED as usize
        || f.param_modes.iter().any(|mode| *mode != Mode::Value)
        || !f.locals.iter().all(|l| simple(&l.ty))
        || f.ret.as_ref().is_some_and(|ty| !simple(ty))
        || interp::call_memory(f) > interp::STACK / MAX_FRAMES
    {
        return None;
    }
    let mut frames = 1;
    for callee in &f.callees {
        if !callee.module.is_empty() {
            return None;
        }
        frames = frames.max(1 + depth(file, &callee.name, left, seen)?);
    }
    seen.insert(name.clone(), frames);
    Some(frames)
}

impl Entry {
    /// Decline before the interpreter links the same checked functions.
    pub fn prepare(program: &Program, name: &str, cancellable: bool) -> Option<Self> {
        let file = &program.modules[""];
        let (name, f) = file.functions.get_key_value(name)?;
        let mut params = f.locals.iter().take(f.param_modes.len());
        if f.param_modes.len() > MAX_ARGS
            || !integers(f.ret.as_ref()?)
            || !params.all(|p| p.ty == Ty::Int || integers(&p.ty))
        {
            return None;
        }
        let mut names = BTreeMap::new();
        depth(file, name, MAX_FRAMES, &mut names)?;
        let symbol = Symbol {
            module: "".into(),
            name: name.clone(),
        };
        let image = link::embedded(&symbol, file, names, cancellable).ok()?;
        let code = memory::map(&image.bytes).ok()?;
        Some(Self {
            name: name.clone(),
            cancellable,
            code,
            start: image.start,
            traps: image.traps,
        })
    }

    /// The caller has checked the script, parameter and result types and lengths.
    pub fn call(
        &self,
        f: &crate::ir::Function,
        args: Vec<Incoming>,
        fuel: u64,
        heap_limit: usize,
        stop: Option<&AtomicBool>,
        transfer: bool,
    ) -> Result<(Vec<i32>, u64), CallError> {
        let mut rt = Runtime::new(None, heap_limit);
        rt.layouts = Layouts::new().entries;
        rt.fuel = fuel;
        if let Some(flag) = stop {
            rt.stop = flag;
        }
        let mut words = [0; MAX_ARGS];
        assert_eq!(args.len(), f.param_modes.len());
        for ((slot, arg), param) in words.iter_mut().zip(args).zip(&f.locals) {
            *slot = match arg {
                Incoming::Value(Value::Int(n)) if param.ty == Ty::Int => n as u32 as usize,
                Incoming::Integers(items) if integers(&param.ty) => {
                    rt.fuel = rt
                        .fuel
                        .checked_sub(items.len() as u64)
                        .ok_or(CallError::OutOfFuel)?;
                    rt.import(items).ok_or_else(|| CallError::Panic {
                        message: PANIC_MEMORY,
                        span: f.origin,
                        module: String::new(),
                    })?
                }
                _ => unreachable!("checked integer or integer list"),
            };
        }
        let mut result = 0;
        // SAFETY: prepare only accepts a bounded chain of linked functions.
        // Each parameter gets one checked word or a fresh owned list handle.
        // The entry takes the handles and returns one owned list on success.
        // The current flag stays alive for the entire call, including cleanup.
        let status = unsafe {
            self.code
                .call(self.start, &mut rt, MAX_FRAMES, &mut result, words)
        };
        if status != 0 {
            debug_assert!(rt.all_released(heap_limit));
            if status == CANCELLED as usize {
                return Err(CallError::Cancelled);
            }
            if status == OUT_OF_FUEL as usize {
                return Err(CallError::OutOfFuel);
            }
            let (module, span, message) = rt.trap(&self.traps, status);
            return Err(CallError::Panic {
                message,
                span,
                module: module.to_string(),
            });
        }
        // A job still has to call its completion with the fuel left after export.
        let left = rt
            .fuel
            .checked_sub(runtime::length(&rt, result) as u64)
            .ok_or(CallError::OutOfFuel)?;
        let items = rt
            .export(result, transfer)
            .ok_or_else(|| CallError::Panic {
                message: PANIC_MEMORY,
                span: f.origin,
                module: String::new(),
            })?;
        debug_assert!(rt.all_released(heap_limit));
        Ok((items, left))
    }
}
