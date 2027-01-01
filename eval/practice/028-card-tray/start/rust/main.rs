//! Keep a volunteer's place in a tray of index cards.

use std::io;

use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Action {
    Down,
    Up,
    First,
    Last,
    Click,
    Tick,
    Read,
}

/// What to do, and the card for a click.
#[derive(Deserialize)]
struct Key(Action, #[serde(default)] usize);

#[derive(Deserialize)]
struct Session {
    cards: usize,
    done: Vec<usize>,
    keys: Vec<Key>,
}

struct Tray {
    cards: usize,
    /// Position 0 is unused.
    ticked: Vec<bool>,
    focus: usize,
}

impl Tray {
    fn new(cards: usize, done: &[usize]) -> Self {
        let mut ticked = vec![false; cards + 1];
        for &card in done {
            ticked[card] = true;
        }
        Self {
            cards,
            ticked,
            focus: 1,
        }
    }

    /// Carry out one command. Return the number if it reads one out.
    fn press(&mut self, key: &Key) -> Option<usize> {
        let &Key(ref action, card) = key;
        match action {
            Action::Down => self.focus = (self.focus + 1).min(self.cards),
            Action::Up => self.focus = (self.focus - 1).max(1),
            Action::First => self.focus = 1,
            Action::Last => self.focus = self.cards,
            Action::Click => self.focus = card,
            Action::Tick => self.ticked[self.focus] = !self.ticked[self.focus],
            Action::Read => return Some(self.focus),
        }
        None
    }
}

/// Return what was read out and how many cards are ticked at the end.
fn solve(session: &Session) -> Value {
    let mut tray = Tray::new(session.cards, &session.done);
    let read: Vec<usize> = session
        .keys
        .iter()
        .filter_map(|key| tray.press(key))
        .collect();
    let done = tray.ticked.iter().filter(|&&ticked| ticked).count();
    json!({"read": read, "done": done})
}

fn main() {
    let session = serde_json::from_reader(io::stdin().lock()).expect("a session as JSON");
    println!("{}", solve(&session));
}
