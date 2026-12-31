//! Replay an evening in the pottery studio.

mod desk;
mod firings;
mod stock;

use std::io;

use serde::Deserialize;
use serde_json::{Value, json};

use desk::Desk;

#[derive(Deserialize)]
struct Evening {
    shelves: u32,
    valves: u32,
    probes: u32,
    commands: Vec<Vec<Value>>,
}

fn solve(evening: &Evening) -> Vec<Vec<String>> {
    let mut desk = Desk::new(evening.shelves, evening.valves, evening.probes);
    evening
        .commands
        .iter()
        .map(|command| desk.perform(command))
        .collect()
}

fn main() {
    let evening = serde_json::from_reader(io::stdin()).expect("an evening as JSON");
    println!("{}", json!(solve(&evening)));
}
