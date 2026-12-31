//! Replay what somebody does in the message field.

mod cells;
mod field;
mod layout;
mod markup;

use std::io;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use field::Field;

const KEEPS_COLUMN: [&str; 4] = ["up", "down", "look", "copy"];

#[derive(Deserialize)]
struct Session {
    columns: usize,
    text: String,
    actions: Vec<Vec<Value>>,
}

/// One detail of an action, after its name.
fn detail<T: DeserializeOwned>(action: &[Value], at: usize) -> T {
    serde_json::from_value(action[at].clone()).expect("a detail of the right type")
}

fn perform(field: &mut Field, name: &str, action: &[Value]) -> Option<Value> {
    match name {
        "type" => field.type_text(&detail::<String>(action, 1)),
        "paste" => field.paste(&detail::<String>(action, 1)),
        "mention" => field.mention(detail(action, 1), detail(action, 2)),
        "back" => field.back(),
        "delete" => field.delete(),
        "left" => field.left(detail(action, 1)),
        "right" => field.right(detail(action, 1)),
        "home" => field.home(detail(action, 1)),
        "end" => field.end(detail(action, 1)),
        "up" => field.up(detail(action, 1)),
        "down" => field.down(detail(action, 1)),
        "click" => field.click(detail(action, 1), detail(action, 2), detail(action, 3)),
        "all" => field.all(),
        "copy" => return Some(json!(field.copy())),
        "cut" => return Some(json!(field.cut())),
        "send" => return Some(json!(field.send())),
        "look" => return Some(json!(field.look())),
        _ => panic!("no action is called {name}"),
    }
    None
}

fn solve(session: Session) -> Vec<Value> {
    let mut field = Field::new(session.columns, &session.text);
    let mut seen = Vec::new();
    for action in &session.actions {
        let name = action[0].as_str().expect("the name of an action");
        if !KEEPS_COLUMN.contains(&name) {
            field.goal = None;
        }
        seen.extend(perform(&mut field, name, action));
    }
    seen
}

fn main() {
    let session = serde_json::from_reader(io::stdin()).expect("a session as JSON");
    println!("{}", json!(solve(session)));
}
