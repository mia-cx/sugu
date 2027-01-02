//! A module summary describes all its functions. The caller chooses which
//! ones need code, and whether calls must check their stack usage.
use super::{Call, Code, Helper, Layout, Loan, Object, Reference, Result, Summary, load};
use crate::Span;
use crate::cache::{Cache, Digest, sha256};
use crate::direct::layout::Kind;
use crate::direct::stack::{Sizes, Stack};
use crate::gather::Gather;
use crate::ir::{self, Symbol};
use crate::package::Plan;
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::rc::Rc;

type Summaries = BTreeMap<Rc<str>, Summary>;

pub(super) fn reachable(plan: &Plan, cache: Option<&Cache>, stack: &mut Stack) -> Result<Sizes> {
    let mut modules = BTreeMap::new();
    stack.plan(plan.main(), |symbol| {
        let name = &symbol.module;
        let Some((cache, key)) = cache.zip(plan.identity(name)) else {
            return Ok(Summary::of(&load(plan, name)?.functions[&symbol.name]));
        };
        let functions = match modules.entry(name.clone()) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => entry.insert(module(plan, name, cache, key)?),
        };
        // The walk visits each function once, so it can leave an empty summary behind.
        functions
            .get_mut(&symbol.name)
            .map(std::mem::take)
            .ok_or("missing function summary")
    })
}

fn module(plan: &Plan, name: &str, cache: &Cache, key: &Digest) -> Result<Summaries> {
    if let Some(functions) = cache.load(key).and_then(|bytes| summaries(&bytes)) {
        return Ok(functions);
    }
    let functions = load(plan, name)?
        .functions
        .iter()
        .map(|(name, f)| (name.clone(), Summary::of(f)))
        .gather();
    cache.store(key, &encode(&functions));
    Ok(functions)
}

fn encode(functions: &Summaries) -> Vec<u8> {
    let mut bytes = Vec::new();
    for (name, f) in functions {
        text(&mut bytes, name);
        bytes.extend(f.size.to_le_bytes());
        bytes.extend(f.depth.to_le_bytes());
        bytes.extend(f.borrows.to_le_bytes());
        bytes.extend(f.callees.len().to_le_bytes());
        for symbol in &f.callees {
            text(&mut bytes, &symbol.module);
            text(&mut bytes, &symbol.name);
        }
    }
    bytes
}

fn summaries(bytes: &[u8]) -> Option<Summaries> {
    let mut input = Reader(bytes);
    let mut functions = BTreeMap::new();
    while !input.0.is_empty() {
        let name = input.text()?;
        let size = input.number()?;
        let depth = input.number()?;
        let borrows = input.number()?;
        let mut callees = Vec::new();
        for _ in 0..input.number()? {
            callees.push(input.symbol()?);
        }
        functions.insert(
            name,
            Summary {
                size,
                depth,
                borrows,
                callees,
            },
        );
    }
    Some(functions)
}

fn text(bytes: &mut Vec<u8>, value: &str) {
    bytes.extend(value.len().to_le_bytes());
    bytes.extend(value.as_bytes());
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn byte(&mut self) -> Option<u8> {
        self.0.split_off_first().copied()
    }

    fn word(&mut self) -> Option<u32> {
        let (bytes, rest) = self.0.split_first_chunk()?;
        self.0 = rest;
        Some(u32::from_le_bytes(*bytes))
    }

    fn number(&mut self) -> Option<usize> {
        let (bytes, rest) = self.0.split_first_chunk()?;
        self.0 = rest;
        Some(usize::from_le_bytes(*bytes))
    }

    fn text(&mut self) -> Option<Rc<str>> {
        let length = self.number()?;
        Some(
            std::str::from_utf8(self.0.split_off(..length)?)
                .ok()?
                .into(),
        )
    }

    fn symbol(&mut self) -> Option<Symbol> {
        Some(Symbol {
            module: self.text()?,
            name: self.text()?,
        })
    }
}

// Only these messages occur in the code itself. The runtime can replace
// one with a more specific reason when a helper fails.
const TRAPS: &[&str] = &[
    ir::PANIC_OVERFLOW,
    ir::PANIC_DIVIDE_BY_ZERO,
    ir::PANIC_FLOAT,
    ir::PANIC_ROOT,
    ir::PANIC_CALL_DEPTH,
    ir::PANIC_STACK,
    ir::PANIC_INDEX,
    ir::PANIC_KEY,
    ir::PANIC_MEMORY,
];

pub(super) struct Lookup<'a> {
    entry: Option<(&'a Cache, Digest)>,
    bytes: Option<Vec<u8>>,
}

// Each worker verifies its own objects. Only bytes and keys cross threads,
// so all names and layouts can still share ordinary reference counts.
pub(super) fn lookup<'a>(
    plan: &Plan,
    cache: Option<&'a Cache>,
    sizes: &Sizes,
    check: bool,
) -> Vec<Lookup<'a>> {
    let mut lookups = Vec::with_capacity(sizes.len());
    for (module, names) in sizes {
        let entry = cache.zip(plan.identity(module)).map(|(cache, identity)| {
            let mut list = Vec::new();
            for name in names.keys() {
                text(&mut list, name);
            }
            (cache, sha256(&[identity, &[u8::from(check)], &list]))
        });
        lookups.push(Lookup { entry, bytes: None });
    }
    let fill = |chunk: &mut [Lookup]| {
        for item in chunk {
            if let Some((cache, key)) = item.entry {
                item.bytes = cache.load(&key);
            }
        }
    };
    if cache.is_some() && lookups.len() >= 8 {
        let workers = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(8);
        let per_worker = lookups.len().div_ceil(workers);
        std::thread::scope(|scope| {
            let mut chunks = lookups.chunks_mut(per_worker);
            let first = chunks.next().unwrap();
            for chunk in chunks {
                scope.spawn(|| fill(chunk));
            }
            fill(first);
        });
    } else {
        fill(&mut lookups);
    }
    lookups
}

impl Lookup<'_> {
    pub(super) fn object(
        self,
        plan: &Plan,
        module: &str,
        names: &BTreeMap<Rc<str>, usize>,
        check: bool,
        remaining: usize,
    ) -> Result<Object> {
        if let Some(bytes) = self.bytes
            && let Some(object) = decode(&bytes, names, check, remaining)
        {
            return Ok(object);
        }
        let object = Object::generate(load(plan, module)?, names, check, remaining, None)?;
        if let Some((cache, key)) = self.entry
            && let Some(bytes) = save(&object)
        {
            cache.store(&key, &bytes);
        }
        Ok(object)
    }
}

// Function names are already in the key, in definition order. Layout
// offsets are needed only while generating code. Keep the runtime fields.
fn save(object: &Object) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(object.code.bytes.len());
    out.extend(object.code.bytes.len().to_le_bytes());
    out.extend(&object.code.bytes);
    for (_, start) in &object.definitions {
        out.extend((*start as u32).to_le_bytes());
    }
    out.extend(object.strings.len().to_le_bytes());
    for s in &object.strings {
        text(&mut out, s);
    }
    out.extend(object.layouts.len().to_le_bytes());
    for layout in &object.layouts {
        out.extend(layout.bytes.to_le_bytes());
        out.extend(layout.words.len().to_le_bytes());
        out.extend(layout.words.iter().map(|&kind| kind as u8));
    }
    out.extend(object.calls.len().to_le_bytes());
    for call in &object.calls {
        out.extend((call.at as u32).to_le_bytes());
        text(&mut out, &call.target.module);
        text(&mut out, &call.target.name);
        if let Some((at, loans)) = &call.check {
            out.extend((*at as u32).to_le_bytes());
            out.push(loans.len() as u8);
            for loan in loans {
                out.extend([loan.parameter, loan.root, loan.steps]);
            }
        }
    }
    for (at, reference) in &object.code.references {
        out.extend((*at as u32).to_le_bytes());
        match reference {
            Reference::Host(helper) => out.extend([0, *helper as u8]),
            Reference::Literal(id) => {
                out.push(1);
                out.extend(id.to_le_bytes());
            }
            Reference::Layout(id) => {
                out.push(2);
                out.extend(id.to_le_bytes());
            }
            Reference::Trap(span, reason) => {
                let id = TRAPS.iter().position(|msg| msg == reason)?;
                out.push(3 + id as u8);
                out.extend(span.line.to_le_bytes());
                out.extend(span.col.to_le_bytes());
            }
        }
    }
    Some(out)
}

fn decode(
    bytes: &[u8],
    names: &BTreeMap<Rc<str>, usize>,
    check_stack: bool,
    remaining: usize,
) -> Option<Object> {
    let mut input = Reader(bytes);
    let length = input.number()?;
    if length > remaining {
        return None;
    }
    let mut code = Code {
        bytes: input.0.split_off(..length)?.to_vec(),
        references: Vec::new(),
    };
    let mut definitions = Vec::new();
    for name in names.keys() {
        let start = input.word()? as usize;
        if start >= length {
            return None;
        }
        definitions.push((name.clone(), start));
    }
    let mut strings = Vec::new();
    for _ in 0..input.number()? {
        strings.push(input.text()?);
    }
    let mut layouts = Vec::new();
    for _ in 0..input.number()? {
        let bytes = input.number()?;
        let count = input.number()?;
        let kinds = [Kind::Word, Kind::Text, Kind::List, Kind::Map];
        let words = input
            .0
            .split_off(..count)?
            .iter()
            .map(|&id| kinds.get(id as usize).copied())
            .collect::<Option<_>>()?;
        layouts.push(Layout {
            bytes,
            words,
            offsets: Vec::new(),
        });
    }
    let mut calls = Vec::new();
    for _ in 0..input.number()? {
        let at = input.word()? as usize;
        code.bytes.get(at..at + 4)?;
        let target = input.symbol()?;
        let check = if check_stack {
            let place = input.word()? as usize;
            let mut loans = Vec::new();
            for _ in 0..input.byte()? {
                loans.push(Loan {
                    parameter: input.byte()?,
                    root: input.byte()?,
                    steps: input.byte()?,
                });
            }
            Some((place, loans.into_boxed_slice()))
        } else {
            None
        };
        calls.push(Call { at, target, check });
    }
    while !input.0.is_empty() {
        let at = input.word()? as usize;
        let reference = match input.byte()? {
            0 => Reference::Host(Helper::from_id(input.byte()?)?),
            1 => Reference::Literal(input.number()?),
            2 => Reference::Layout(input.number()?),
            tag => Reference::Trap(
                Span {
                    line: input.word()?,
                    col: input.word()?,
                },
                TRAPS.get((tag - 3) as usize)?,
            ),
        };
        code.references.push((at, reference));
    }
    Some(Object {
        code,
        definitions,
        calls,
        check_stack,
        layouts,
        strings,
    })
}
