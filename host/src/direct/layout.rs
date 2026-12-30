//! A struct is a sequence of words, whether local or in a list. A list
//! itself takes one word. The interpreter sets the cost of each element.
use super::{FRAME_TOO_LARGE, MAX_FRAME, Result, Ty, UNSUPPORTED, WORD};
use std::collections::BTreeMap;
use sugu::interface::Fingerprint;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Word,
    Text,
    List,
}

pub(super) struct Layout {
    pub words: Vec<Kind>,
    pub offsets: Vec<usize>,
    pub bytes: usize,
}

#[derive(Default)]
pub(super) struct Layouts {
    pub entries: Vec<Layout>,
    structs: BTreeMap<Fingerprint, usize>,
}

impl Layouts {
    pub fn new() -> Self {
        let mut layouts = Self::default();
        for (ty, kind) in [
            (Ty::Int, Kind::Word),
            (Ty::String, Kind::Text),
            (Ty::Array(Ty::Int.into()), Kind::List),
        ] {
            layouts.entries.push(Layout {
                words: vec![kind],
                offsets: vec![],
                bytes: sugu::interp::memory(&ty),
            });
        }
        layouts
    }

    pub fn check(&mut self, ty: &Ty) -> Result<()> {
        match ty {
            Ty::Int | Ty::Bool | Ty::String => Ok(()),
            Ty::Array(item) => self.check(item),
            Ty::Named(def) if !def.members.fields().is_empty() => {
                if self.structs.contains_key(&def.fingerprint) {
                    return Ok(());
                }
                let mut words = Vec::new();
                let mut offsets = Vec::new();
                for (_, field) in def.members.fields() {
                    self.check(field)?;
                    offsets.push(words.len());
                    words.extend_from_slice(&self.get(field).words);
                    if words.len() > MAX_FRAME / WORD {
                        return Err(FRAME_TOO_LARGE);
                    }
                }
                self.structs.insert(def.fingerprint, self.entries.len());
                self.entries.push(Layout {
                    words,
                    offsets,
                    bytes: sugu::interp::memory(ty),
                });
                Ok(())
            }
            _ => Err(UNSUPPORTED),
        }
    }

    pub fn id(&self, ty: &Ty) -> usize {
        match ty {
            Ty::Int | Ty::Bool => Kind::Word as usize,
            Ty::String => Kind::Text as usize,
            Ty::Array(_) => Kind::List as usize,
            Ty::Named(def) => self.structs[&def.fingerprint],
            _ => unreachable!("checked layout"),
        }
    }

    pub fn get(&self, ty: &Ty) -> &Layout {
        &self.entries[self.id(ty)]
    }
}
