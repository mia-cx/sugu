//! Plan moves against the cards as they stand at the start of a command.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::{Value, json};

/// The entire packing slip stays out of the register.
pub struct Rejected(pub &'static str);

/// Name, capacity and objects.
pub type Crate = (String, usize, Vec<String>);
/// Source, destination and objects.
pub type Move = (String, String, Vec<String>);

#[derive(Clone)]
pub struct Card {
    capacity: usize,
    contents: Vec<String>,
    pub seal: Option<String>,
}

impl Card {
    fn display(&self, name: &str) -> Value {
        json!([name, self.contents, self.seal])
    }

    fn holds(&self, item: &str) -> bool {
        self.contents.iter().any(|held| held == item)
    }
}

#[derive(PartialEq, Eq, Hash)]
pub enum Resource<'a> {
    Crate(&'a str),
    Seal(&'a str),
}

pub struct Change {
    pub before: HashMap<String, Card>,
    pub after: HashMap<String, Card>,
}

impl Change {
    /// The change of a single card.
    fn of(name: &str, before: &Card, after: Card) -> Self {
        Self {
            before: HashMap::from([(name.to_string(), before.clone())]),
            after: HashMap::from([(name.to_string(), after)]),
        }
    }

    /// Serial numbers can pass between crates. Track both ends of a change.
    pub fn resources(&self) -> HashSet<Resource<'_>> {
        let crates = self.before.keys().map(|name| Resource::Crate(name));
        let seals = self
            .before
            .values()
            .chain(self.after.values())
            .filter_map(|card| card.seal.as_deref().map(Resource::Seal));
        crates.chain(seals).collect()
    }

    /// Return the new crate only if the object moved.
    pub fn destination(&self, item: &str) -> Option<&str> {
        self.after
            .iter()
            .find(|(name, card)| card.holds(item) && !self.before[*name].holds(item))
            .map(|(name, _)| name.as_str())
    }
}

pub struct Register {
    pub cards: BTreeMap<String, Card>,
    pub origin: HashMap<String, String>,
}

impl Register {
    pub fn new(crates: Vec<Crate>) -> Self {
        let mut cards = BTreeMap::new();
        let mut origin = HashMap::new();
        for (name, capacity, contents) in crates {
            for item in &contents {
                origin.insert(item.clone(), name.clone());
            }
            let card = Card {
                capacity,
                contents,
                seal: None,
            };
            cards.insert(name, card);
        }
        Self { cards, origin }
    }

    pub fn display(&self) -> Vec<Value> {
        self.cards
            .iter()
            .map(|(name, card)| card.display(name))
            .collect()
    }

    fn lookup(&self, name: &str) -> Result<&Card, Rejected> {
        self.cards.get(name).ok_or(Rejected("crate"))
    }

    pub fn fasten(&self, name: &str, serial: String) -> Result<Change, Rejected> {
        let card = self.lookup(name)?;
        if card.seal.is_some() {
            return Err(Rejected("sealed"));
        }
        if card.contents.is_empty() {
            return Err(Rejected("empty"));
        }
        if self
            .cards
            .values()
            .any(|other| other.seal.as_ref() == Some(&serial))
        {
            return Err(Rejected("used"));
        }
        let sealed = Card {
            seal: Some(serial),
            ..card.clone()
        };
        Ok(Change::of(name, card, sealed))
    }

    pub fn open(&self, name: &str, serial: &str) -> Result<Change, Rejected> {
        let card = self.lookup(name)?;
        if card.seal.as_deref() != Some(serial) {
            return Err(Rejected("seal"));
        }
        let opened = Card {
            seal: None,
            ..card.clone()
        };
        Ok(Change::of(name, card, opened))
    }

    /// Validate all rows against the same snapshot, then check final loads.
    pub fn pack(&self, moves: &[Move]) -> Result<Change, Rejected> {
        let mut touched = HashMap::new();
        let mut incoming: HashMap<&str, Vec<String>> = HashMap::new();
        let mut moved = HashSet::new();
        for (source, target, items) in moves {
            let start = self.lookup(source)?;
            let end = self.lookup(target)?;
            if source == target {
                return Err(Rejected("same"));
            }
            if start.seal.is_some() || end.seal.is_some() {
                return Err(Rejected("sealed"));
            }
            touched.insert(source.clone(), start.clone());
            touched.insert(target.clone(), end.clone());
            for item in items {
                if moved.contains(item) {
                    return Err(Rejected("twice"));
                }
                if !start.holds(item) {
                    return Err(Rejected("object"));
                }
                moved.insert(item);
                incoming.entry(target).or_default().push(item.clone());
            }
        }

        let mut after = HashMap::new();
        for (name, card) in &touched {
            let kept = card.contents.iter().filter(|item| !moved.contains(item));
            let mut contents: Vec<String> = kept.cloned().collect();
            contents.extend(incoming.remove(name.as_str()).unwrap_or_default());
            if contents.len() > card.capacity {
                return Err(Rejected("full"));
            }
            let packed = Card {
                contents,
                ..card.clone()
            };
            after.insert(name.clone(), packed);
        }
        Ok(Change {
            before: touched,
            after,
        })
    }
}
