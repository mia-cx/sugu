//! Merge a seating plan that two people changed at the same time.

mod merge;
mod plan;

use std::collections::BTreeMap;
use std::io;

use serde::Deserialize;
use serde_json::{Value, json};

use merge::merge;
use plan::{Phone, Plan};

#[derive(Deserialize)]
struct Evening {
    tables: BTreeMap<String, usize>,
    guests: BTreeMap<String, Option<String>>,
    phones: [Vec<Vec<Value>>; 2],
}

fn solve(evening: Evening) -> Value {
    let base = Plan {
        tables: evening.tables,
        guests: evening.guests,
    };
    let mut phones = [Phone::new(base.clone()), Phone::new(base.clone())];
    let problems: Vec<_> = phones
        .iter_mut()
        .zip(&evening.phones)
        .map(|(phone, edits)| phone.make(edits))
        .collect();
    let [one, other] = &phones;
    let (plan, conflicts, unseated) = merge(&base, &one.plan, &other.plan);
    json!({
        "problems": problems,
        "tables": plan.tables,
        "guests": plan.guests,
        "conflicts": conflicts,
        "unseated": unseated,
    })
}

fn main() {
    let evening = serde_json::from_reader(io::stdin()).expect("an evening as JSON");
    println!("{}", solve(evening));
}
