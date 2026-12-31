//! The studio's equipment: numbered shelves, valves and probes.

use std::collections::{BTreeSet, HashMap};

/// Something that was needed couldn't be had.
pub struct Missing;

pub struct Stock {
    free: HashMap<&'static str, BTreeSet<u32>>,
}

fn letter(kind: &str) -> &'static str {
    match kind {
        "shelf" => "S",
        "valve" => "V",
        "probe" => "P",
        _ => panic!("no equipment is called {kind}"),
    }
}

impl Stock {
    pub fn new(shelves: u32, valves: u32, probes: u32) -> Self {
        Self {
            free: HashMap::from([
                ("S", (1..=shelves).collect()),
                ("V", (1..=valves).collect()),
                ("P", (1..=probes).collect()),
            ]),
        }
    }

    /// Take the free item with the lowest number and return its name.
    pub fn borrow(&mut self, kind: &str, log: &mut Vec<String>) -> Result<String, Missing> {
        let letter = letter(kind);
        let Some(number) = self.free_items(letter).pop_first() else {
            log.push(format!("no {kind}"));
            return Err(Missing);
        };
        log.push(format!("take {letter}{number}"));
        Ok(format!("{letter}{number}"))
    }

    pub fn give(&mut self, item: &str, log: &mut Vec<String>) {
        let (letter, number) = item.split_at(1);
        let number = number.parse().expect("the number of an item");
        self.free_items(letter).insert(number);
        log.push(format!("give {item}"));
    }

    fn free_items(&mut self, letter: &str) -> &mut BTreeSet<u32> {
        self.free.get_mut(letter).expect("the letter of an item")
    }
}
