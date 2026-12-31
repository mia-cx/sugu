//! The three kinds of firing. Each takes its own equipment and judges its own readings.

use std::fmt;
use std::mem;

use crate::stock::{Missing, Stock};

const COOL: i64 = 100;

#[derive(Clone, Copy)]
pub enum Kind {
    Bisque {
        shelves: usize,
    },
    /// Has a probe at the top and one at the bottom, and mustn't burn unevenly.
    Glaze {
        shelves: usize,
        spread: i64,
    },
    /// A quick test. The tile is pulled out as soon as it's hot enough.
    Tile,
}

#[derive(Clone, Copy, PartialEq)]
pub enum State {
    Burning,
    Cooling,
    Out,
}

impl fmt::Display for State {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            State::Burning => "burning",
            State::Cooling => "cooling",
            State::Out => "out",
        })
    }
}

pub struct Firing {
    kind: Kind,
    target: i64,
    /// In the order they were taken.
    items: Vec<String>,
    pub probes: Vec<String>,
    pub state: State,
    pub heat: Option<i64>,
}

impl Firing {
    pub fn new(kind: Kind, target: i64) -> Self {
        Self {
            kind,
            target,
            items: Vec::new(),
            probes: Vec::new(),
            state: State::Burning,
            heat: None,
        }
    }

    /// Take everything that's needed, or put it all back. Tell whether it worked.
    pub fn light(&mut self, stock: &mut Stock, log: &mut Vec<String>) -> bool {
        if self.collect(stock, log).is_err() {
            self.give(self.items.clone(), stock, log);
            return false;
        }
        log.push("lit".to_string());
        true
    }

    fn collect(&mut self, stock: &mut Stock, log: &mut Vec<String>) -> Result<(), Missing> {
        match self.kind {
            Kind::Bisque { shelves } => {
                self.take("shelf", shelves, stock, log)?;
                self.take("valve", 1, stock, log)?;
                self.take_probe(stock, log)
            }
            Kind::Glaze { shelves, .. } => {
                self.take("shelf", shelves, stock, log)?;
                self.take("valve", 2, stock, log)?;
                self.take_probe(stock, log)?;
                self.take_probe(stock, log)
            }
            Kind::Tile => {
                self.take_probe(stock, log)?;
                self.take("valve", 1, stock, log)
            }
        }
    }

    fn take(
        &mut self,
        kind: &str,
        count: usize,
        stock: &mut Stock,
        log: &mut Vec<String>,
    ) -> Result<(), Missing> {
        for _ in 0..count {
            self.items.push(stock.borrow(kind, log)?);
        }
        Ok(())
    }

    fn take_probe(&mut self, stock: &mut Stock, log: &mut Vec<String>) -> Result<(), Missing> {
        self.take("probe", 1, stock, log)?;
        self.probes.extend(self.items.last().cloned());
        Ok(())
    }

    fn give(&mut self, items: Vec<String>, stock: &mut Stock, log: &mut Vec<String>) {
        for item in items.iter().rev() {
            self.items.retain(|own| own != item);
            stock.give(item, log);
        }
    }

    pub fn swap(&mut self, place: i64, stock: &mut Stock, log: &mut Vec<String>) {
        if place < 1 || place > self.probes.len() as i64 {
            log.push("no place".to_string());
            return;
        }
        let Ok(new) = stock.borrow("probe", log) else {
            return;
        };
        self.items.push(new.clone());
        let old = mem::replace(&mut self.probes[place as usize - 1], new);
        self.give(vec![old], stock, log);
    }

    fn close_valves(&mut self, stock: &mut Stock, log: &mut Vec<String>) {
        let valves = self.items.iter().filter(|item| item.starts_with('V'));
        self.give(valves.cloned().collect(), stock, log);
    }

    pub fn finish(&mut self, reason: &str, stock: &mut Stock, log: &mut Vec<String>) {
        log.push(reason.to_string());
        self.state = State::Out;
        self.give(self.items.clone(), stock, log);
    }

    pub fn read(&mut self, readings: &[i64], stock: &mut Stock, log: &mut Vec<String>) {
        match self.kind {
            Kind::Glaze { spread, .. } => {
                self.read_both(readings[0], readings[1], spread, stock, log);
            }
            _ => self.read_one(readings[0], stock, log),
        }
    }

    fn read_one(&mut self, heat: i64, stock: &mut Stock, log: &mut Vec<String>) {
        self.heat = Some(heat);
        log.push(format!("heat {heat}"));
        if self.state == State::Burning && heat >= self.target {
            self.reached(stock, log);
        } else if self.state == State::Cooling && heat <= COOL {
            self.finish("done", stock, log);
        }
    }

    fn read_both(
        &mut self,
        top: i64,
        bottom: i64,
        spread: i64,
        stock: &mut Stock,
        log: &mut Vec<String>,
    ) {
        let heat = (top + bottom) / 2;
        if self.state == State::Burning && (top - bottom).abs() > spread {
            self.heat = Some(heat);
            log.push(format!("heat {heat}"));
            self.finish("uneven", stock, log);
            return;
        }
        self.read_one(heat, stock, log);
    }

    fn reached(&mut self, stock: &mut Stock, log: &mut Vec<String>) {
        if let Kind::Tile = self.kind {
            self.finish("done", stock, log);
            return;
        }
        log.push("hot".to_string());
        self.state = State::Cooling;
        self.close_valves(stock, log);
    }
}
