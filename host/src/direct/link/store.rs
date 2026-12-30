//! A module summary describes all its functions. The caller chooses which
//! ones need code, and whether calls must check their stack usage.
use super::{Result, Summary, load};
use crate::direct::stack::{Sizes, Stack};
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::rc::Rc;
use sugu::cache::{Cache, Digest};
use sugu::ir::Symbol;
use sugu::package::Plan;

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
        // The walk visits each function once.
        functions
            .remove(&symbol.name)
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
        .collect();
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
