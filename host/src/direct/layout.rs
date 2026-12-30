//! Each word has a fixed kind, even when a value changes case. This lets
//! copies and cleanup ignore the tag both in locals and in list elements.
use super::{FRAME_TOO_LARGE, MAX_FRAME, Result, Ty, UNSUPPORTED, WORD};
use crate::interface::Fingerprint;
use crate::ir::MapTypes;
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Word,
    Text,
    List,
    Map,
}

pub(super) struct Layout {
    pub words: Vec<Kind>,
    /// One offset per field or case. A case without a payload uses zero.
    pub offsets: Vec<usize>,
    pub bytes: usize,
}

#[derive(Default)]
pub(super) struct Layouts {
    pub entries: Vec<Layout>,
    named: BTreeMap<Fingerprint, usize>,
    variants: BTreeMap<[Option<usize>; 2], usize>,
}

impl Layouts {
    pub fn new() -> Self {
        let mut layouts = Self::default();
        for (ty, kind) in [
            (Ty::Int, Kind::Word),
            (Ty::String, Kind::Text),
            (Ty::Array(Ty::Int.into()), Kind::List),
            (
                Ty::Map(
                    MapTypes {
                        key: Ty::Int,
                        value: Ty::Int,
                    }
                    .into(),
                ),
                Kind::Map,
            ),
        ] {
            layouts.entries.push(Layout {
                words: vec![kind],
                offsets: vec![],
                bytes: crate::interp::memory(&ty),
            });
        }
        layouts
    }

    pub fn check(&mut self, ty: &Ty) -> Result<()> {
        match ty {
            Ty::Int | Ty::Float | Ty::Bool | Ty::String => Ok(()),
            Ty::Array(item) => self.check(item),
            Ty::Map(types) => self.check(&types.value),
            Ty::Named(def) if !def.is_foreign() => {
                if self.named.contains_key(&def.fingerprint) {
                    return Ok(());
                }
                for member in def.members.contents() {
                    self.check(member)?;
                }
                let id = self.aggregate(ty)?;
                self.named.insert(def.fingerprint, id);
                Ok(())
            }
            Ty::Variant(types) => {
                for payload in types.payloads() {
                    self.check(payload)?;
                }
                let key = self.variant_key(ty);
                if !self.variants.contains_key(&key) {
                    let id = self.aggregate(ty)?;
                    self.variants.insert(key, id);
                }
                Ok(())
            }
            _ => Err(UNSUPPORTED),
        }
    }

    fn variant_key(&self, ty: &Ty) -> [Option<usize>; 2] {
        [0, 1].map(|i| ty.case(i).1.map(|payload| self.id(payload)))
    }

    fn aggregate(&mut self, ty: &Ty) -> Result<usize> {
        let mut words = Vec::new();
        let mut offsets = Vec::new();
        if let Ty::Named(def) = ty
            && ty.case_count() == 0
        {
            for (_, field) in def.members.fields() {
                offsets.push(words.len());
                words.extend_from_slice(&self.get(field).words);
                if words.len() > MAX_FRAME / WORD {
                    return Err(FRAME_TOO_LARGE);
                }
            }
        } else {
            words.push(Kind::Word); // tag
            for i in 0..ty.case_count() {
                let Some(payload) = ty.case(i).1 else {
                    offsets.push(0);
                    continue;
                };
                // A borrowed payload must be contiguous. Share the first
                // compatible range, extending it past the end if necessary.
                let kinds = &self.get(payload).words;
                let mut start = 1;
                while !words[start..].iter().zip(kinds).all(|(a, b)| a == b) {
                    start += 1;
                }
                if start + kinds.len() > MAX_FRAME / WORD {
                    return Err(FRAME_TOO_LARGE);
                }
                offsets.push(start);
                words.extend(kinds.iter().skip(words.len() - start));
            }
        }
        let id = self.entries.len();
        self.entries.push(Layout {
            words,
            offsets,
            bytes: crate::interp::memory(ty),
        });
        Ok(id)
    }

    pub fn id(&self, ty: &Ty) -> usize {
        match ty {
            Ty::Int | Ty::Float | Ty::Bool => Kind::Word as usize,
            Ty::String => Kind::Text as usize,
            Ty::Array(_) => Kind::List as usize,
            Ty::Map(_) => Kind::Map as usize,
            Ty::Named(def) if !def.is_foreign() => self.named[&def.fingerprint],
            Ty::Variant(_) => self.variants[&self.variant_key(ty)],
            _ => unreachable!("checked layout"),
        }
    }

    pub fn get(&self, ty: &Ty) -> &Layout {
        &self.entries[self.id(ty)]
    }
}
