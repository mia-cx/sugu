//! The active slips keep their original command numbers.

use std::collections::BTreeMap;

use crate::cards::{Change, Register};

pub struct Journal {
    pub register: Register,
    active: BTreeMap<usize, Change>,
}

impl Journal {
    pub fn new(register: Register) -> Self {
        Self {
            register,
            active: BTreeMap::new(),
        }
    }

    /// Apply one successful slip.
    pub fn record(&mut self, number: usize, change: Change) -> &'static str {
        self.register.cards.extend(change.after.clone());
        self.active.insert(number, change);
        "ok"
    }

    /// A card's route includes only transfers still on the books.
    pub fn route(&self, item: &str) -> Vec<(usize, &str)> {
        let Some(origin) = self.register.origin.get(item) else {
            return Vec::new();
        };
        let mut visits = vec![(0, origin.as_str())];
        for (&number, change) in &self.active {
            if let Some(destination) = change.destination(item) {
                visits.push((number, destination));
            }
        }
        visits
    }

    /// Show each surviving use and release of this particular seal.
    pub fn seal_log(&self, serial: &str) -> Vec<(usize, &'static str, &str)> {
        let mut events = Vec::new();
        for (&number, change) in &self.active {
            for (name, card) in &change.before {
                if card.seal.as_deref() == Some(serial) {
                    events.push((number, "open", name.as_str()));
                }
                if change.after[name].seal.as_deref() == Some(serial) {
                    events.push((number, "seal", name.as_str()));
                }
            }
        }
        events
    }

    /// Find the active slips that must be taken back with this one.
    fn affected(&self, number: usize) -> Vec<usize> {
        let resources = self.active[&number].resources();
        let mut result = vec![number];
        for (&later, change) in self.active.range(number + 1..) {
            if !resources.is_disjoint(&change.resources()) {
                result.push(later);
            }
        }
        result
    }

    /// Roll back newest first so an earlier card wins on overlap.
    pub fn undo(&mut self, number: usize) -> Result<Vec<usize>, &'static str> {
        if !self.active.contains_key(&number) {
            return Err("inactive");
        }
        let affected = self.affected(number);
        for key in affected.iter().rev() {
            if let Some(change) = self.active.remove(key) {
                self.register.cards.extend(change.before);
            }
        }
        Ok(affected)
    }
}
