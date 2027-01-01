//! Answer questions about a prop sheet and change it.

mod fields;
mod sheet;

use std::io;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use sheet::{Entry, read, write};

#[derive(Deserialize)]
struct Request {
    file: String,
    commands: Vec<Vec<Value>>,
}

/// What follows the name of a command.
fn details<T: DeserializeOwned>(command: &[Value]) -> T {
    serde_json::from_value(command[1..].into()).expect("details of the right types")
}

struct Sheet {
    entries: Vec<Entry>,
}

impl Sheet {
    /// Return the position of a field.
    fn locate(&self, prop: u32, name: &str) -> Option<usize> {
        self.entries
            .iter()
            .position(|entry| entry.prop == Some(prop) && entry.name.as_deref() == Some(name))
    }

    fn show(&self, prop: u32, name: &str) -> Vec<String> {
        self.locate(prop, name)
            .map(|position| self.entries[position].parts.clone())
            .unwrap_or_default()
    }

    /// Return the props with this exact part, in the order of the sheet.
    fn find(&self, text: &str) -> Vec<u32> {
        let mut found: Vec<u32> = self
            .entries
            .iter()
            .filter(|entry| entry.parts.iter().any(|part| part == text))
            .filter_map(|entry| entry.prop)
            .collect();
        // The fields of a prop stand together.
        found.dedup();
        found
    }

    fn set(&mut self, prop: u32, name: String, parts: Vec<String>) -> &'static str {
        let Some(last) = self
            .entries
            .iter()
            .rposition(|entry| entry.prop == Some(prop))
        else {
            return "no prop";
        };
        let place = match self.locate(prop, &name) {
            Some(position) => position..position + 1,
            None => last + 1..last + 1,
        };
        let new = (!parts.is_empty()).then(|| Entry::field(prop, name, parts));
        self.entries.splice(place, new);
        "ok"
    }

    fn add(&mut self, prop: u32, name: String, part: String) -> &'static str {
        let mut parts = self.show(prop, &name);
        parts.push(part);
        self.set(prop, name, parts)
    }

    /// Carry out one command and return its answer.
    fn answer(&mut self, command: &[Value]) -> Value {
        match command[0].as_str() {
            Some("show") => {
                let (prop, name): (_, String) = details(command);
                json!(self.show(prop, &name))
            }
            Some("find") => {
                let (text,): (String,) = details(command);
                json!(self.find(&text))
            }
            Some("set") => {
                let (prop, name, parts) = details(command);
                json!(self.set(prop, name, parts))
            }
            Some("add") => {
                let (prop, name, part) = details(command);
                json!(self.add(prop, name, part))
            }
            _ => panic!("unknown command"),
        }
    }
}

/// Return the answer to every command and the sheet at the end.
fn solve(request: &Request) -> Value {
    let mut sheet = Sheet {
        entries: read(&request.file),
    };
    let answers: Vec<Value> = request
        .commands
        .iter()
        .map(|command| sheet.answer(command))
        .collect();
    json!({"answers": answers, "file": write(&sheet.entries)})
}

fn main() {
    let request = serde_json::from_reader(io::stdin()).expect("a request as JSON");
    println!("{}", solve(&request));
}
