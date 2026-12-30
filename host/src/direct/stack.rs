//! Count the same bytes as the interpreter even though native frames are
//! smaller. A forwarded reference still carries its path from the owner.
use super::{MAX_PARAMS, Result, Runtime};
use crate::interp::{STACK, call_memory};
use crate::ir::{Argument, Function, MAX_CALL_DEPTH, Mode, Step, Symbol};
use std::collections::BTreeMap;
use std::rc::Rc;

#[derive(Default)]
struct Frame {
    used: usize,
    // The language permits 32 nested fields and subscripts in a type.
    paths: [u8; MAX_PARAMS],
}

// A reborrow adds its own steps to the path passed into the caller.
// Only parameters can carry a path. Every other local starts at zero.
pub(super) struct Loan {
    pub parameter: u8,
    pub root: u8,
    pub steps: u8,
}

pub(super) fn loans(args: &[Argument]) -> Box<[Loan]> {
    args.iter()
        .enumerate()
        .filter_map(|(i, arg)| match arg {
            Argument::Value(_) => None,
            Argument::Borrow { place, .. } => Some(Loan {
                parameter: i as u8,
                root: place.root.min(MAX_PARAMS) as u8,
                steps: place.path.len() as u8,
            }),
        })
        .collect()
}

/// All the linker needs from a function before it knows which code to load.
pub(super) struct Summary {
    pub size: usize,
    pub depth: usize,
    pub borrows: usize,
    pub callees: Vec<Symbol>,
}

impl Summary {
    pub fn of(f: &Function) -> Self {
        Self {
            size: call_memory(f),
            depth: f.locals.iter().map(|l| l.ty.depth()).max().unwrap_or(0),
            borrows: f.param_modes.iter().filter(|&&m| m != Mode::Value).count(),
            callees: f.callees.clone(),
        }
    }
}

// Sorting by name keeps each module independent of the order in which
// another module calls its functions.
pub(super) type Sizes = BTreeMap<Rc<str>, BTreeMap<Rc<str>, usize>>;

#[derive(Default)]
pub(super) struct Stack {
    sites: Vec<(usize, Box<[Loan]>)>,
    frames: Vec<Frame>,
}

impl Stack {
    pub fn plan(
        &mut self,
        entry: &Symbol,
        mut summary: impl FnMut(&Symbol) -> Result<Summary>,
    ) -> Result<Sizes> {
        let mut sizes = Sizes::new();
        let mut pending = vec![entry.clone()];
        let mut largest = 0;
        let mut deepest = 0;
        let mut most_borrows = 0;
        while let Some(symbol) = pending.pop() {
            let functions = sizes.entry(symbol.module.clone()).or_default();
            if functions.contains_key(&symbol.name) {
                continue;
            }
            let f = summary(&symbol)?;
            functions.insert(symbol.name, f.size);
            largest = largest.max(f.size);
            deepest = deepest.max(f.depth);
            most_borrows = most_borrows.max(f.borrows);
            pending.extend(f.callees);
        }
        // Even a reborrow can't be deeper than the type of its owner.
        // Small programs only need the ordinary depth check.
        if largest + deepest * most_borrows * size_of::<Step>() > STACK / MAX_CALL_DEPTH as usize {
            self.frames.push(Frame {
                used: sizes[&entry.module][&entry.name],
                ..Frame::default()
            });
        }
        Ok(sizes)
    }

    pub fn needs_check(&self) -> bool {
        !self.frames.is_empty()
    }

    pub fn site(&mut self, size: usize, loans: Box<[Loan]>) -> u32 {
        let id = self.sites.len();
        self.sites.push((size, loans));
        id as u32
    }
}

// The remaining depth indexes the caller, so returning needs no helper.
// Return the depth unchanged on success and zero on failure.
pub(super) extern "C" fn enter(rt: &mut Runtime, site: usize, depth: usize) -> usize {
    let stack = &mut rt.stack;
    let (size, loans) = &stack.sites[site];
    let next = MAX_CALL_DEPTH as usize - depth;
    let caller = &stack.frames[next - 1];
    let mut frame = Frame {
        used: caller.used + size,
        ..Frame::default()
    };
    for loan in loans {
        let inherited = caller.paths.get(loan.root as usize).copied().unwrap_or(0);
        let depth = inherited + loan.steps;
        frame.paths[loan.parameter as usize] = depth;
        frame.used += usize::from(depth) * size_of::<Step>();
    }
    if frame.used > STACK {
        return 0;
    }
    stack.frames.truncate(next);
    stack.frames.push(frame);
    depth
}
