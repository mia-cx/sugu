//! Decide which stamps can be reissued at the rain desk.

use std::collections::{HashMap, HashSet};
use std::io;

use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Action {
    Board,
    Finish,
    Credit,
}

#[derive(Deserialize)]
struct Day {
    stamps: Vec<(String, String)>,
    scans: Vec<(Action, String)>,
    closed: HashSet<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Unused,
    Aboard,
    Finished,
    Credited,
}

/// Return eligible serials in print order or the first rejected scan.
fn solve(day: &Day) -> Value {
    let mut states: HashMap<&str, State> = day
        .stamps
        .iter()
        .map(|(serial, _)| (serial.as_str(), State::Unused))
        .collect();
    for (index, (action, serial)) in day.scans.iter().enumerate() {
        let rejected = |reason| json!({"scan": index + 1, "reason": reason});
        let Some(state) = states.get_mut(serial.as_str()) else {
            return rejected("unknown");
        };
        *state = match (action, *state) {
            (_, State::Credited) => return rejected("credited"),
            (Action::Credit, _) => State::Credited,
            (Action::Board, State::Unused) => State::Aboard,
            (Action::Finish, State::Aboard) => State::Finished,
            _ => return rejected("order"),
        };
    }

    day.stamps
        .iter()
        .filter(|(serial, ride)| {
            day.closed.contains(ride) && states[serial.as_str()] == State::Unused
        })
        .map(|(serial, _)| serial.as_str())
        .collect()
}

fn main() {
    let day = serde_json::from_reader(io::stdin()).expect("a day as JSON");
    println!("{}", solve(&day));
}
