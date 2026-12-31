//! A seating plan, and the edits that people make to it on a phone.

use std::collections::BTreeMap;
use std::mem;

use serde::de::DeserializeOwned;
use serde_json::Value;

/// An edit that can't be made.
pub struct Problem(&'static str);

/// What follows the name of an edit.
fn arguments<T: DeserializeOwned>(edit: &[Value]) -> T {
    serde_json::from_value(edit[1..].into()).expect("arguments of the right types")
}

#[derive(Clone)]
pub struct Plan {
    /// The number of seats by name.
    pub tables: BTreeMap<String, usize>,
    /// The table by name, or `None` without a seat.
    pub guests: BTreeMap<String, Option<String>>,
}

impl Plan {
    pub fn at(&self, table: &str) -> Vec<String> {
        self.guests
            .iter()
            .filter(|(_, place)| place.as_deref() == Some(table))
            .map(|(guest, _)| guest.clone())
            .collect()
    }

    fn need_guest(&self, guest: &str) -> Result<(), Problem> {
        if !self.guests.contains_key(guest) {
            return Err(Problem("no such guest"));
        }
        Ok(())
    }

    fn need_table(&self, table: &str) -> Result<(), Problem> {
        if !self.tables.contains_key(table) {
            return Err(Problem("no such table"));
        }
        Ok(())
    }

    fn invite(&mut self, guest: String) -> Result<(), Problem> {
        if self.guests.contains_key(&guest) {
            return Err(Problem("already invited"));
        }
        self.guests.insert(guest, None);
        Ok(())
    }

    fn cancel(&mut self, guest: &str) -> Result<(), Problem> {
        self.need_guest(guest)?;
        self.guests.remove(guest);
        Ok(())
    }

    fn seat(&mut self, guest: String, table: String) -> Result<(), Problem> {
        self.need_guest(&guest)?;
        self.need_table(&table)?;
        let crowd = self.at(&table);
        let others = crowd.iter().filter(|&other| *other != guest).count();
        if others >= self.tables[&table] {
            return Err(Problem("table full"));
        }
        self.guests.insert(guest, Some(table));
        Ok(())
    }

    fn unseat(&mut self, guest: String) -> Result<(), Problem> {
        self.need_guest(&guest)?;
        self.guests.insert(guest, None);
        Ok(())
    }

    fn swap(&mut self, one: String, other: String) -> Result<(), Problem> {
        self.need_guest(&one)?;
        self.need_guest(&other)?;
        let (from, to) = (self.guests[&one].clone(), self.guests[&other].clone());
        self.guests.insert(one, to);
        self.guests.insert(other, from);
        Ok(())
    }

    fn table(&mut self, name: String, seats: usize) -> Result<(), Problem> {
        if self.at(&name).len() > seats {
            return Err(Problem("too small"));
        }
        self.tables.insert(name, seats);
        Ok(())
    }

    fn remove(&mut self, table: &str) -> Result<(), Problem> {
        self.need_table(table)?;
        for guest in self.at(table) {
            self.guests.insert(guest, None);
        }
        self.tables.remove(table);
        Ok(())
    }
}

/// One person's copy of the plan.
pub struct Phone {
    pub plan: Plan,
    earlier: Vec<Plan>,
}

impl Phone {
    pub fn new(plan: Plan) -> Self {
        Self {
            plan,
            earlier: Vec::new(),
        }
    }

    /// Make all edits that are possible. Return the others with their number and problem.
    pub fn make(&mut self, edits: &[Vec<Value>]) -> Vec<(usize, &'static str)> {
        let mut problems = Vec::new();
        for (index, edit) in edits.iter().enumerate() {
            if let Err(Problem(problem)) = self.edit(edit) {
                problems.push((index + 1, problem));
            }
        }
        problems
    }

    fn edit(&mut self, edit: &[Value]) -> Result<(), Problem> {
        let action = edit[0].as_str().expect("the name of an edit");
        if action == "undo" {
            self.plan = self.earlier.pop().ok_or(Problem("nothing to undo"))?;
            return Ok(());
        }
        let mut changed = self.plan.clone();
        match action {
            "invite" => {
                let (guest,) = arguments(edit);
                changed.invite(guest)?;
            }
            "cancel" => {
                let (guest,): (String,) = arguments(edit);
                changed.cancel(&guest)?;
            }
            "seat" => {
                let (guest, table) = arguments(edit);
                changed.seat(guest, table)?;
            }
            "unseat" => {
                let (guest,) = arguments(edit);
                changed.unseat(guest)?;
            }
            "swap" => {
                let (one, other) = arguments(edit);
                changed.swap(one, other)?;
            }
            "table" => {
                let (name, seats) = arguments(edit);
                changed.table(name, seats)?;
            }
            "remove" => {
                let (table,): (String,) = arguments(edit);
                changed.remove(&table)?;
            }
            _ => panic!("unknown edit"),
        }
        self.earlier.push(mem::replace(&mut self.plan, changed));
        Ok(())
    }
}
