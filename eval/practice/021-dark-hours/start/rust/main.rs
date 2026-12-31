//! The desk has one booking per request and can quote alternatives.

mod pricing;

use std::io;

use serde::Deserialize;
use serde_json::{Value, json};

use pricing::{NIGHT, Tariff, minute};

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Action {
    Quote,
    Book,
    Extend,
    Return,
}

#[derive(Deserialize)]
struct Session {
    start: String,
    rate: i32,
    minimum: i32,
    commands: Vec<(Action, String)>,
}

struct Booking {
    start: i32,
    end: Option<i32>,
    tariff: Tariff,
    paid: i32,
    closed: bool,
}

impl Booking {
    fn new(start: i32, tariff: Tariff) -> Self {
        Self {
            start,
            end: None,
            tariff,
            paid: 0,
            closed: false,
        }
    }

    fn quote(&self, end: i32) -> i32 {
        self.tariff.charge(self.start, end)
    }

    fn reserve(&mut self, end: i32) -> Result<i32, &'static str> {
        if self.end.is_some() {
            return Err("booked");
        }
        self.end = Some(end);
        self.paid = self.tariff.charge(self.start, end);
        Ok(self.paid)
    }

    fn extend(&mut self, booked: i32, end: i32) -> Result<i32, &'static str> {
        if end <= booked {
            return Err("short");
        }
        let total = self.tariff.charge(self.start, end);
        let extra = total - self.paid;
        self.end = Some(end);
        self.paid = total;
        Ok(extra)
    }

    fn release(&mut self, booked: i32, end: i32) -> Result<i32, &'static str> {
        if end > booked {
            return Err("late");
        }
        let final_price = self.tariff.charge(self.start, end);
        self.closed = true;
        Ok(self.paid - final_price)
    }

    fn run(&mut self, action: Action, clock: &str) -> Result<i32, &'static str> {
        let end = minute(clock);
        if end > NIGHT || end < self.start {
            return Err("time");
        }
        if action == Action::Quote {
            return Ok(self.quote(end));
        }
        if self.closed {
            return Err("closed");
        }
        if action == Action::Book {
            return self.reserve(end);
        }
        let booked = self.end.ok_or("unbooked")?;
        if action == Action::Extend {
            return self.extend(booked, end);
        }
        self.release(booked, end)
    }
}

/// Return one price, additional charge, refund or rejection per request.
fn solve(session: &Session) -> Value {
    let mut booking = Booking::new(minute(&session.start), Tariff::new(session));
    session
        .commands
        .iter()
        .map(|(action, clock)| match booking.run(*action, clock) {
            Ok(amount) => json!(amount),
            Err(reason) => json!(reason),
        })
        .collect()
}

fn main() {
    let session = serde_json::from_reader(io::stdin()).expect("a session as JSON");
    println!("{}", solve(&session));
}
