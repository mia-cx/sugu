//! Replay the control desk's event list, including gaps between commands.

mod bays;
mod brushes;
mod yard;

use std::io;

use serde::Deserialize;
use serde_json::Value;

use yard::Yard;

type Event = Vec<Value>;

#[derive(Deserialize)]
struct Input {
    wash: u64,
    rinse: u64,
    brushes: u64,
    delay: u64,
    until: u64,
    events: Vec<Event>,
}

/// Keep the original order of external commands at each tick.
fn batches(events: &[Event]) -> impl Iterator<Item = (u64, &[Event])> {
    events
        .chunk_by(|a, b| a[0] == b[0])
        .map(|same_time| (same_time[0][0].as_u64().expect("a tick"), same_time))
}

/// Report the yard immediately after the final tick's dispatch.
fn solve(value: &Input) -> Value {
    let mut yard = Yard::new(value.wash, value.rinse, value.brushes, value.delay);
    let mut requests = batches(&value.events).peekable();
    loop {
        let request = requests.peek().map(|&(tick, _)| tick);
        let Some(tick) = yard.deadlines().chain(request).min() else {
            break;
        };
        if tick > value.until {
            break;
        }
        yard.tick = tick;
        yard.complete();
        if let Some((_, events)) = requests.next_if(|&(due, _)| due == tick) {
            for event in events {
                yard.handle(event);
            }
        }
        yard.dispatch();
    }

    yard.report()
}

fn main() {
    let input = serde_json::from_reader(io::stdin()).expect("a yard as JSON");
    println!("{}", solve(&input));
}
