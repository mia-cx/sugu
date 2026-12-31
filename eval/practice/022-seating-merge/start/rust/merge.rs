//! Put the plans of two phones together again.

use std::collections::{BTreeMap, BTreeSet};

use crate::plan::Plan;

/// Table or guest, and its name.
pub type Conflict = (&'static str, String);
/// A guest and the table that they lost.
pub type Unseated = (String, String);

/// Take what either side changed. Where both changed it differently, the old value stays.
fn merge_values<T: Clone + PartialEq>(
    kind: &'static str,
    base: &BTreeMap<String, T>,
    one: &BTreeMap<String, T>,
    other: &BTreeMap<String, T>,
    conflicts: &mut Vec<Conflict>,
) -> BTreeMap<String, T> {
    let names: BTreeSet<&String> = base.keys().chain(one.keys()).chain(other.keys()).collect();
    let mut merged = BTreeMap::new();
    for name in names {
        let (old, left, right) = (base.get(name), one.get(name), other.get(name));
        let value = if left == right || right == old {
            left
        } else if left == old {
            right
        } else {
            conflicts.push((kind, name.clone()));
            old
        };
        if let Some(value) = value {
            merged.insert(name.clone(), value.clone());
        }
    }
    merged
}

/// Return the merged plan, the conflicts, and who lost their seat.
pub fn merge(base: &Plan, one: &Plan, other: &Plan) -> (Plan, Vec<Conflict>, Vec<Unseated>) {
    let mut conflicts = Vec::new();
    let mut unseated = Vec::new();
    let mut plan = Plan {
        tables: merge_values(
            "table",
            &base.tables,
            &one.tables,
            &other.tables,
            &mut conflicts,
        ),
        guests: merge_values(
            "guest",
            &base.guests,
            &one.guests,
            &other.guests,
            &mut conflicts,
        ),
    };
    for (guest, place) in &mut plan.guests {
        if let Some(table) = place.take_if(|table| !plan.tables.contains_key(table)) {
            unseated.push((guest.clone(), table));
        }
    }
    for (table, &seats) in &plan.tables {
        let mut crowd = plan.at(table);
        // Newcomers go first, and of those the last by name.
        crowd.sort_by_cached_key(|guest| {
            let before = base.guests.get(guest).and_then(Option::as_ref);
            (before != Some(table), guest.clone())
        });
        for guest in crowd.into_iter().skip(seats) {
            unseated.push((guest.clone(), table.clone()));
            plan.guests.insert(guest, None);
        }
    }
    unseated.sort();
    (plan, conflicts, unseated)
}
