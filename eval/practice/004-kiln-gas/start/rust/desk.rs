//! Carries out the commands of one evening.

use std::mem;

use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::firings::{Firing, Kind, State};
use crate::stock::Stock;

/// What follows the name of a firing in a command.
fn arguments<T: DeserializeOwned>(details: &[Value]) -> T {
    serde_json::from_value(details.into()).expect("arguments of the right types")
}

pub struct Desk {
    page: Vec<String>,
    stock: Stock,
    /// Each with its name, in the order they were lit.
    firings: Vec<(String, Firing)>,
}

impl Desk {
    pub fn new(shelves: u32, valves: u32, probes: u32) -> Self {
        Self {
            page: Vec::new(),
            stock: Stock::new(shelves, valves, probes),
            firings: Vec::new(),
        }
    }

    fn log(&mut self, row: &str) {
        self.page.push(row.to_string());
    }

    /// Carry out one command and return what was logged.
    pub fn perform(&mut self, command: &[Value]) -> Vec<String> {
        let text = |at: usize| command[at].as_str().expect("a word");
        match text(0) {
            kind @ ("bisque" | "glaze" | "tile") => self.start(kind, text(1), &command[2..]),
            "list" => self.list(),
            action => self.tend(action, text(1), &command[2..]),
        }
        mem::take(&mut self.page)
    }

    fn find(&self, name: &str) -> Option<usize> {
        self.firings.iter().position(|(own, _)| own == name)
    }

    fn start(&mut self, kind: &str, name: &str, settings: &[Value]) {
        if self.find(name).is_some() {
            self.log("busy");
            return;
        }
        let mut firing = match kind {
            "bisque" => {
                let (shelves, target) = arguments(settings);
                Firing::new(Kind::Bisque { shelves }, target)
            }
            "glaze" => {
                let (shelves, target, spread) = arguments(settings);
                Firing::new(Kind::Glaze { shelves, spread }, target)
            }
            _ => {
                let (target,) = arguments(settings);
                Firing::new(Kind::Tile, target)
            }
        };
        if firing.light(&mut self.stock, &mut self.page) {
            self.firings.push((name.to_string(), firing));
        }
    }

    fn tend(&mut self, action: &str, name: &str, details: &[Value]) {
        let Some(index) = self.find(name) else {
            self.log("not firing");
            return;
        };
        let (_, firing) = &mut self.firings[index];
        match action {
            "read" => {
                let (readings,): (Vec<i64>,) = arguments(details);
                firing.read(&readings, &mut self.stock, &mut self.page);
            }
            "swap" => {
                let (place,) = arguments(details);
                firing.swap(place, &mut self.stock, &mut self.page);
            }
            "stop" => firing.finish("stopped", &mut self.stock, &mut self.page),
            _ => {}
        }
        if firing.state == State::Out {
            self.firings.remove(index);
        }
    }

    fn list(&mut self) {
        for (name, firing) in &self.firings {
            let heat = firing.heat.map_or("-".to_string(), |heat| heat.to_string());
            let probes = firing.probes.join(" ");
            self.page
                .push(format!("{name} {} {heat} {probes}", firing.state));
        }
    }
}
