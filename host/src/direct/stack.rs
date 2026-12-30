//! Count the same bytes as the interpreter even though native frames are
//! smaller. A forwarded reference still carries its path from the owner.
use super::{MAX_PARAMS, Runtime};
use std::collections::BTreeMap;
use std::rc::Rc;
use sugu::interp::{STACK, call_memory};
use sugu::ir::{Argument, MAX_CALL_DEPTH, Mode, Program, Step, Symbol};

#[derive(Default)]
struct Frame {
    used: usize,
    // The language permits 32 nested fields and subscripts in a type.
    paths: [u8; MAX_PARAMS],
}

// A reborrow adds its own steps to the path passed into the caller.
// Only parameters can carry a path. Every other local starts at zero.
pub(super) struct Loan {
    parameter: u8,
    root: u8,
    steps: u8,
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

#[derive(Default)]
pub(super) struct Stack<'p> {
    sizes: BTreeMap<(&'p Rc<str>, &'p Rc<str>), usize>,
    sites: Vec<(usize, Box<[Loan]>)>,
    frames: Vec<Frame>,
}

impl<'p> Stack<'p> {
    pub fn plan(
        &mut self,
        program: &'p Program,
        entry: &'p Symbol,
    ) -> BTreeMap<&'p Rc<str>, Vec<&'p Rc<str>>> {
        let mut pending = vec![entry];
        let mut largest = 0;
        let mut deepest = 0;
        let mut most_borrows = 0;
        while let Some(symbol) = pending.pop() {
            let key = (&symbol.module, &symbol.name);
            if self.sizes.contains_key(&key) {
                continue;
            }
            let f = &program.modules[&symbol.module].functions[&symbol.name];
            let size = call_memory(f);
            self.sizes.insert(key, size);
            largest = largest.max(size);
            for local in &f.locals {
                deepest = deepest.max(local.ty.depth());
            }
            let loans = f.param_modes.iter().filter(|&&m| m != Mode::Value);
            most_borrows = most_borrows.max(loans.count());
            pending.extend(&f.callees);
        }
        // Even a reborrow can't be deeper than the type of its owner.
        // Small programs only need the ordinary depth check.
        if largest + deepest * most_borrows * size_of::<Step>() > STACK / MAX_CALL_DEPTH as usize {
            self.frames.push(Frame {
                used: self.sizes[&(&entry.module, &entry.name)],
                ..Frame::default()
            });
        }
        // The same set of functions gives the same object, whatever order
        // the calls in another module happen to reach them in.
        let mut modules = BTreeMap::<_, Vec<_>>::new();
        for &(module, name) in self.sizes.keys() {
            modules.entry(module).or_default().push(name);
        }
        modules
    }

    pub fn needs_check(&self) -> bool {
        !self.frames.is_empty()
    }

    pub fn site(&mut self, target: &Symbol, loans: Box<[Loan]>) -> u32 {
        let id = self.sites.len();
        self.sites
            .push((self.sizes[&(&target.module, &target.name)], loans));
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
