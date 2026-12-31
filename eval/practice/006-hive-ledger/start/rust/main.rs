//! Answer a list of commands to the hive ledger.

mod ledger;

use std::collections::BTreeMap;
use std::io;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use ledger::{Ledger, Problem};

#[derive(Deserialize)]
struct Request {
    hives: BTreeMap<String, Vec<i64>>,
    room: usize,
    commands: Vec<Vec<Value>>,
}

/// What follows the name of a command.
fn arguments<T: DeserializeOwned>(command: &[Value]) -> T {
    serde_json::from_value(command[1..].into()).expect("arguments of the right types")
}

fn perform(ledger: &mut Ledger, command: &[Value]) -> Result<Value, Problem> {
    match command[0].as_str() {
        Some("add") => {
            let (hive, place): (String, i64) = arguments(command);
            return Ok(json!(ledger.add(&hive, place)?));
        }
        Some("move") => {
            let (frame, hive, place): (i64, String, i64) = arguments(command);
            ledger.move_frame(frame, &hive, place)?;
        }
        Some("melt") => {
            let (frame,) = arguments(command);
            ledger.melt(frame)?;
        }
        Some("open") => ledger.open(),
        Some("close") => ledger.close()?,
        Some("abandon") => ledger.abandon()?,
        Some("undo") => ledger.undo()?,
        Some("redo") => ledger.redo()?,
        Some("show") => return Ok(json!(ledger.show())),
        _ => panic!("unknown command"),
    }
    Ok(json!("ok"))
}

fn answer(ledger: &mut Ledger, command: &[Value]) -> Value {
    perform(ledger, command).unwrap_or_else(|Problem(problem)| json!({"problem": problem}))
}

fn solve(request: Request) -> Value {
    let mut ledger = Ledger::new(request.hives, request.room);
    request
        .commands
        .iter()
        .map(|command| answer(&mut ledger, command))
        .collect()
}

fn main() {
    let request = serde_json::from_reader(io::stdin()).expect("a request as JSON");
    println!("{}", solve(request));
}
