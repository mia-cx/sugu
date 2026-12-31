//! A brush stays with one vehicle until it leaves the line.

use std::collections::{BTreeMap, BTreeSet};

use crate::bays::Vehicle;

pub struct Brushes {
    delay: u64,
    pub drying: BTreeMap<u64, u64>,
    pub clean: BTreeSet<u64>,
}

impl Brushes {
    pub fn new(size: u64, delay: u64) -> Self {
        Self {
            delay,
            drying: BTreeMap::new(),
            clean: (1..=size).collect(),
        }
    }

    /// Assign the lowest clean brush when a wash starts.
    pub fn issue(&mut self, vehicle: &mut Vehicle) {
        vehicle.brush = self.clean.pop_first();
    }

    /// Queue a used brush for cleaning, including after a partial run.
    pub fn receive(&mut self, tick: u64, vehicle: &Vehicle) {
        if let Some(brush) = vehicle.brush {
            self.drying.insert(brush, tick + self.delay);
        }
    }

    /// Return brushes due now, in brush order.
    pub fn release(&mut self, tick: u64) -> Vec<u64> {
        let ready: Vec<u64> = self
            .drying
            .extract_if(.., |_, due| *due == tick)
            .map(|(number, _)| number)
            .collect();
        self.clean.extend(&ready);
        ready
    }

    pub fn schedule(&self) -> Vec<(u64, u64)> {
        self.drying
            .iter()
            .map(|(&number, &due)| (number, due))
            .collect()
    }
}
