//! Run a job from a flat proof through the last press operation.

mod paper;
mod report;

use std::io;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use paper::{Position, Sheet};
use report::{Mark, Press, Ticket};

#[derive(Deserialize)]
struct Input {
    size: (i32, i32),
    marks: Vec<Mark>,
    commands: Vec<Vec<Value>>,
}

/// Stop the job and identify the first rejected instruction.
struct Invalid(&'static str);

/// Grid positions touched by a die, before clipping.
fn cells(left: i32, top: i32, mask: &[String]) -> Vec<Position> {
    let mut positions = Vec::new();
    for (y, row) in (top..).zip(mask) {
        for (x, symbol) in (left..).zip(row.chars()) {
            if symbol == '#' {
                positions.push((x, y));
            }
        }
    }
    positions
}

fn check_die(mask: &[String]) -> Result<(), Invalid> {
    let width = mask.first().map_or(0, String::len);
    if width == 0 || mask.iter().any(|row| row.len() != width) {
        return Err(Invalid("shape"));
    }
    if mask
        .iter()
        .any(|row| row.contains(|symbol| !".#".contains(symbol)))
    {
        return Err(Invalid("symbol"));
    }
    Ok(())
}

/// What follows the name of a command.
fn arguments<T: DeserializeOwned>(command: &[Value]) -> T {
    serde_json::from_value(command[1..].into()).expect("arguments of the right types")
}

struct Job {
    press: Press,
    proofs: Vec<Ticket>,
}

impl Job {
    fn new((width, height): (i32, i32)) -> Self {
        Self {
            press: Press::new(Sheet::new(width, height)),
            proofs: Vec::new(),
        }
    }

    fn register(&mut self, marks: &[Mark]) -> Result<(), Value> {
        for (index, (name, side, x, y)) in marks.iter().enumerate() {
            self.press
                .register(name, *side, (*x, *y))
                .map_err(|error| json!({"mark": index + 1, "error": error}))?;
        }
        Ok(())
    }

    fn execute(&mut self, number: usize, command: &[Value]) -> Result<(), Invalid> {
        match command[0].as_str() {
            Some("proof") => self.proofs.push(self.press.proof()),
            Some("stamp") => {
                let (colour, side, x, y, mask): (char, char, i32, i32, Vec<String>) =
                    arguments(command);
                check_die(&mask)?;
                self.press.stamp(number, colour, side, &cells(x, y, &mask));
            }
            Some("punch") => {
                let (x, y, mask): (i32, i32, Vec<String>) = arguments(command);
                check_die(&mask)?;
                self.press.sheet.punch(&cells(x, y, &mask));
            }
            Some("fold") => return Err(Invalid("fold")),
            _ => {}
        }
        Ok(())
    }

    fn run(mut self, commands: &[Vec<Value>]) -> Value {
        for (index, command) in commands.iter().enumerate() {
            if let Err(Invalid(error)) = self.execute(index + 1, command) {
                return json!({"command": index + 1, "error": error});
            }
        }
        json!({"proofs": self.proofs, "final": self.press.proof()})
    }
}

/// Return all requested proofs and the last state, or just the first error.
fn solve(value: Input) -> Value {
    let mut job = Job::new(value.size);
    if let Err(error) = job.register(&value.marks) {
        return error;
    }
    job.run(&value.commands)
}

fn main() {
    let input = serde_json::from_reader(io::stdin()).expect("a job as JSON");
    println!("{}", solve(input));
}
