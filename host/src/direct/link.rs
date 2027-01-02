//! A module has its own numbering until it joins the program. Only calls
//! between Sugu functions need to wait for the last module.
mod store;
use super::arch::LOOP_ALIGNMENT;
use super::stack::{Loan, Sizes, Summary};
use super::{Code, Fuel, Helper, Layout, Layouts, MAX_CODE, Result, Runtime, Site, UNSUPPORTED};
use crate::Span;
use crate::cache::Cache;
use crate::ir::{Module, Symbol};
use crate::package::Plan;
use std::collections::BTreeMap;
use std::rc::Rc;

const CACHE_LIMIT: u64 = 256 << 20;

fn load<'p>(plan: &'p Plan, name: &str) -> Result<&'p Module> {
    plan.module(name).map_err(|_| "cannot lower checked module")
}

pub(super) enum Reference {
    Literal(usize),
    Layout(usize),
    Trap(Span, &'static str),
    Host(Helper),
}

impl Code {
    pub(super) fn reference(&mut self, reference: Reference) {
        let host = matches!(reference, Reference::Host(_));
        self.references.push((self.bytes.len(), reference));
        if host {
            self.call_host(0);
        } else {
            self.constant(0);
        }
    }

    pub(super) fn host(&mut self, helper: Helper) {
        self.reference(Reference::Host(helper));
    }

    // Both encoders use a fixed width for each kind of instruction.
    fn replace(&mut self, at: usize, patch: &mut Code) {
        self.bytes[at..at + patch.bytes.len()].copy_from_slice(&patch.bytes);
        patch.bytes.clear();
    }
}

pub(super) struct Call {
    pub at: usize,
    pub target: Symbol,
    pub check: Option<(usize, Box<[Loan]>)>,
}

#[derive(Default)]
pub(super) struct Object {
    pub code: Code,
    pub check_stack: bool,
    pub calls: Vec<Call>,
    definitions: Vec<(Rc<str>, usize)>,
    layouts: Vec<Layout>,
    strings: Vec<Rc<str>>,
}

impl Object {
    fn generate(
        file: &Module,
        names: &BTreeMap<Rc<str>, usize>,
        check_stack: bool,
        remaining: usize,
        entry: Option<(&str, bool)>,
    ) -> Result<Self> {
        let mut object = Self {
            check_stack,
            strings: file.strings.clone(),
            ..Self::default()
        };
        let mut layouts = Layouts::new();
        for name in names.keys() {
            let (fuel, cancellable) = match entry {
                None => (Fuel::Unmetered, false),
                Some((root, stop)) if root == name.as_ref() => (Fuel::Entry, stop),
                Some((_, stop)) => (Fuel::Shared, stop),
            };
            let start = object.function(&file.functions[name], &mut layouts, fuel, cancellable)?;
            if object.code.bytes.len() > remaining {
                return Err("direct generator code limit exceeded");
            }
            object.definitions.push((name.clone(), start));
        }
        object.layouts = layouts.entries;
        Ok(object)
    }
}

pub(super) struct Image {
    pub bytes: Vec<u8>,
    pub start: usize,
    pub traps: Vec<Site>,
}

pub(super) fn build<'p>(plan: &'p Plan, runtime: &mut Runtime<'p>) -> Result<Image> {
    let cache = plan
        .identity(&plan.main().module)
        .and_then(|_| Cache::open("code-1", CACHE_LIMIT));
    let result = link(plan, runtime, cache.as_ref());
    // Even a refused program can have added summaries and whole modules.
    if let Some(cache) = cache {
        cache.trim();
    }
    result
}

fn link<'p>(plan: &'p Plan, runtime: &mut Runtime<'p>, cache: Option<&Cache>) -> Result<Image> {
    let sizes = store::reachable(plan, cache, &mut runtime.stack)?;
    let check = runtime.stack.needs_check();
    let mut lookups = store::lookup(plan, cache, &sizes, check).into_iter();
    assemble(plan.main(), runtime, &sizes, |module, names, remaining| {
        lookups
            .next()
            .unwrap()
            .object(plan, module, names, check, remaining)
    })
}

/// Embedded entries have only primitive layouts and local calls. Their code is
/// always metered and never reads or populates the CLI cache.
pub(super) fn embedded(
    entry: &Symbol,
    file: &Module,
    names: BTreeMap<Rc<str>, usize>,
    cancellable: bool,
) -> Result<Image> {
    let functions = BTreeMap::from([(entry.module.clone(), names)]);
    assemble(
        entry,
        &mut Runtime::new(None, 0),
        &functions,
        |_, names, remaining| {
            Object::generate(
                file,
                names,
                false,
                remaining,
                Some((&entry.name, cancellable)),
            )
        },
    )
}

fn assemble(
    entry: &Symbol,
    runtime: &mut Runtime,
    sizes: &Sizes,
    mut load: impl FnMut(&str, &BTreeMap<Rc<str>, usize>, usize) -> Result<Object>,
) -> Result<Image> {
    let mut code = Code::default();
    let mut patch = Code::default();
    let mut targets = BTreeMap::new();
    let mut calls = Vec::new();
    let mut traps = Vec::new();
    runtime.layouts = Layouts::new().entries;
    // The runtime uses the same fixed indices for primitive kinds everywhere.
    let fixed = runtime.layouts.len();
    for (module, names) in sizes {
        let base = code.bytes.len().next_multiple_of(LOOP_ALIGNMENT);
        code.bytes.resize(base, 0);
        let object = load(module, names, MAX_CODE.saturating_sub(base))?;
        let first = runtime.literals(object.strings);
        let extra = runtime.layouts.len() - fixed;
        runtime
            .layouts
            .extend(object.layouts.into_iter().skip(fixed));
        code.bytes.extend(object.code.bytes);
        for (name, start) in object.definitions {
            targets.insert((module.clone(), name), base + start);
        }
        for (at, reference) in object.code.references {
            match reference {
                Reference::Host(helper) => patch.call_host(helper.address()),
                Reference::Literal(id) => {
                    patch.constant((first + id).try_into().map_err(|_| UNSUPPORTED)?)
                }
                Reference::Layout(id) => {
                    patch.constant(if id < fixed { id } else { extra + id } as u32)
                }
                Reference::Trap(span, message) => {
                    traps.push((module.clone(), span, message));
                    patch.constant(traps.len() as u32);
                }
            }
            code.replace(base + at, &mut patch);
        }
        for call in object.calls {
            if let Some((at, loans)) = call.check {
                let size = sizes[&call.target.module][&call.target.name];
                patch.constant(runtime.stack.site(size, loans));
                code.replace(base + at, &mut patch);
            }
            calls.push((base + call.at, call.target));
        }
    }
    for (at, symbol) in calls {
        code.patch_to(at, targets[&(symbol.module, symbol.name)]);
    }
    Ok(Image {
        bytes: code.bytes,
        start: targets[&(entry.module.clone(), entry.name.clone())],
        traps,
    })
}
