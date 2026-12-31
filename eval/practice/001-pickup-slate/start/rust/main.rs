mod pickups;

use std::io;

use serde::Deserialize;
use serde_json::{Value, json};

use pickups::{Line, locate, open_rows};

#[derive(Deserialize)]
struct Session {
    lines: Vec<Line>,
    actions: Vec<Vec<Value>>,
}

/// Track the two ends of the current selection.
struct Slate<'a> {
    lines: &'a [Line],
    anchor: Option<usize>,
    focus: Option<usize>,
}

impl<'a> Slate<'a> {
    fn new(lines: &'a [Line]) -> Self {
        Self {
            lines,
            anchor: None,
            focus: None,
        }
    }

    fn click(&mut self, number: i64) -> Result<Vec<usize>, &'a str> {
        let row = locate(self.lines, number)?;
        self.anchor = Some(row);
        self.focus = Some(row);
        Ok(vec![row])
    }

    fn extend(&mut self, number: i64) -> Result<Vec<usize>, &'a str> {
        let row = locate(self.lines, number)?;
        let anchor = *self.anchor.get_or_insert(row);
        self.focus = Some(row);
        Ok(open_rows(self.lines, anchor.min(row), anchor.max(row)).collect())
    }

    fn advance(&mut self) -> Result<Vec<usize>, &'a str> {
        let start = self.focus.map_or(1, |row| row + 1);
        match open_rows(self.lines, start, self.lines.len()).next() {
            Some(number) => self.click(number as i64),
            None => Err("end"),
        }
    }

    fn apply(&mut self, command: &[Value]) -> Result<Vec<usize>, &'a str> {
        let number = || command[1].as_i64().expect("a row number");
        match command[0].as_str() {
            Some("next") => self.advance(),
            Some("extend") => self.extend(number()),
            _ => self.click(number()),
        }
    }
}

/// Return one selection or error for each command on a fresh slate.
fn solve(session: &Session) -> Value {
    let mut slate = Slate::new(&session.lines);
    session
        .actions
        .iter()
        .map(|command| match slate.apply(command) {
            Ok(rows) => json!(rows),
            Err(reason) => json!(reason),
        })
        .collect()
}

fn main() {
    let session = serde_json::from_reader(io::stdin()).expect("a session as JSON");
    println!("{}", solve(&session));
}
