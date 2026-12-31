//! Physical bays and the two queues leading into them.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ops::RangeInclusive;

pub struct Vehicle {
    pub name: String,
    pub wash: u64,
    pub rinse: u64,
    pub brush: Option<u64>,
}

impl Vehicle {
    fn duration(&self, stage: char) -> u64 {
        if stage == 'W' { self.wash } else { self.rinse }
    }
}

struct Run {
    vehicle: Vehicle,
    ends: u64,
}

/// A numbered bank of identical bays, with some bays out of service.
pub struct Bank {
    stage: char,
    pub numbers: RangeInclusive<u64>,
    pub down: BTreeSet<u64>,
    running: BTreeMap<u64, Run>,
    pub line: VecDeque<Vehicle>,
}

impl Bank {
    pub fn new(stage: char, capacity: u64) -> Self {
        Self {
            stage,
            numbers: 1..=capacity,
            down: BTreeSet::new(),
            running: BTreeMap::new(),
            line: VecDeque::new(),
        }
    }

    pub fn next_due(&self) -> impl Iterator<Item = u64> {
        self.running.values().map(|run| run.ends)
    }

    /// Return working, unoccupied bays in dispatch order.
    pub fn vacancies(&self) -> Vec<u64> {
        self.numbers
            .clone()
            .filter(|n| !self.down.contains(n) && !self.running.contains_key(n))
            .collect()
    }

    /// Detach this tick's completed vehicles in bay order.
    pub fn finish(&mut self, tick: u64) -> Vec<Vehicle> {
        self.running
            .extract_if(.., |_, run| run.ends == tick)
            .map(|(_, run)| run.vehicle)
            .collect()
    }

    pub fn accept(&mut self, vehicle: Vehicle) {
        self.line.push_back(vehicle);
    }

    /// Move the front of the queue into an available bay.
    pub fn start(&mut self, tick: u64, bay: u64) -> &mut Vehicle {
        let vehicle = self.line.pop_front().expect("a vehicle in the queue");
        let ends = tick + vehicle.duration(self.stage);
        let run = self.running.entry(bay).insert_entry(Run { vehicle, ends });
        &mut run.into_mut().vehicle
    }

    /// Return whether a queue entry was withdrawn.
    pub fn remove_waiting(&mut self, name: &str) -> bool {
        let index = self.line.iter().position(|vehicle| vehicle.name == name);
        index.and_then(|index| self.line.remove(index)).is_some()
    }

    /// Pull a running vehicle out of its bay.
    pub fn interrupt(&mut self, name: &str) -> Option<Vehicle> {
        let (&n, _) = self
            .running
            .iter()
            .find(|(_, run)| run.vehicle.name == name)?;
        self.running.remove(&n).map(|run| run.vehicle)
    }

    /// A failure ends the current run. A repair only restores capacity.
    pub fn set_online(&mut self, bay: u64, online: bool) -> Option<Vehicle> {
        if online {
            self.down.remove(&bay);
            return None;
        }
        self.down.insert(bay);
        self.running.remove(&bay).map(|run| run.vehicle)
    }

    pub fn occupied(&self) -> Vec<(char, u64, &str, Option<u64>, u64)> {
        self.running
            .iter()
            .map(|(&bay, Run { vehicle, ends })| {
                (self.stage, bay, vehicle.name.as_str(), vehicle.brush, *ends)
            })
            .collect()
    }

    pub fn unavailable(&self) -> Vec<(char, u64)> {
        self.down.iter().map(|&n| (self.stage, n)).collect()
    }
}
