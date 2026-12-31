//! Process crate cards in desk order. Failed commands leave no slip.

mod cards;
mod history;

use std::io;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use cards::{Change, Crate, Move, Register, Rejected};
use history::Journal;

#[derive(Deserialize)]
struct Input {
    crates: Vec<Crate>,
    commands: Vec<Vec<Value>>,
}

/// What follows the name of a command.
fn arguments<T: DeserializeOwned>(command: &[Value]) -> T {
    serde_json::from_value(command[1..].into()).expect("arguments of the right types")
}

struct Desk {
    journal: Journal,
}

impl Desk {
    fn new(crates: Vec<Crate>) -> Self {
        Self {
            journal: Journal::new(Register::new(crates)),
        }
    }

    /// Build a change without touching the displayed cards.
    fn prepare(&self, command: &[Value]) -> Result<Change, Rejected> {
        let register = &self.journal.register;
        match command[0].as_str() {
            Some("seal") => {
                let (name, serial): (String, String) = arguments(command);
                register.fasten(&name, serial)
            }
            Some("open") => {
                let (name, serial): (String, String) = arguments(command);
                register.open(&name, &serial)
            }
            _ => {
                let (moves,): (Vec<Move>,) = arguments(command);
                register.pack(&moves)
            }
        }
    }

    fn process(&mut self, number: usize, command: &[Value]) -> Value {
        match command[0].as_str() {
            Some("cards") => json!(self.journal.register.display()),
            Some("route") => {
                let (item,): (String,) = arguments(command);
                json!(self.journal.route(&item))
            }
            Some("seal-log") => {
                let (serial,): (String,) = arguments(command);
                json!(self.journal.seal_log(&serial))
            }
            Some("undo") => {
                let (undone,) = arguments(command);
                match self.journal.undo(undone) {
                    Ok(affected) => json!(affected),
                    Err(reason) => json!(reason),
                }
            }
            _ => match self.prepare(command) {
                Ok(change) => json!(self.journal.record(number, change)),
                Err(Rejected(reason)) => json!(reason),
            },
        }
    }
}

/// Return one reply for each instruction on a fresh register.
fn solve(input: Input) -> Value {
    let mut desk = Desk::new(input.crates);
    input
        .commands
        .iter()
        .enumerate()
        .map(|(index, command)| desk.process(index + 1, command))
        .collect()
}

fn main() {
    let input = serde_json::from_reader(io::stdin()).expect("a register as JSON");
    println!("{}", solve(input));
}
