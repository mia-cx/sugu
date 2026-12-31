//! Fleet dispatch. Events at one tick settle before any bay is filled.

use std::collections::HashSet;
use std::iter;

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::bays::{Bank, Vehicle};
use crate::brushes::Brushes;

/// What follows the action of an event.
fn arguments<T: DeserializeOwned>(event: &[Value]) -> T {
    serde_json::from_value(event[2..].into()).expect("arguments of the right types")
}

pub struct Yard {
    wash: Bank,
    rinse: Bank,
    brushes: Brushes,
    names: HashSet<String>,
    log: Vec<Vec<Value>>,
    pub tick: u64,
}

impl Yard {
    pub fn new(wash: u64, rinse: u64, brushes: u64, delay: u64) -> Self {
        Self {
            wash: Bank::new('W', wash),
            rinse: Bank::new('R', rinse),
            brushes: Brushes::new(brushes, delay),
            names: HashSet::new(),
            log: Vec::new(),
            tick: 0,
        }
    }

    fn bank(&mut self, stage: char) -> &mut Bank {
        if stage == 'W' {
            &mut self.wash
        } else {
            &mut self.rinse
        }
    }

    fn emit(&mut self, row: impl IntoIterator<Item = Value>) {
        self.log
            .push(iter::once(json!(self.tick)).chain(row).collect());
    }

    fn release(&mut self, vehicle: &Vehicle) {
        if let Some(brush) = vehicle.brush {
            self.emit([json!("cleaning"), json!(brush)]);
            self.brushes.receive(self.tick, vehicle);
        }
    }

    /// Settle equipment returns, departures and transfers in that order.
    pub fn complete(&mut self) {
        for number in self.brushes.release(self.tick) {
            self.emit([json!("clean"), json!(number)]);
        }
        for vehicle in self.rinse.finish(self.tick) {
            self.emit([json!("done"), json!(vehicle.name)]);
            self.release(&vehicle);
        }
        for vehicle in self.wash.finish(self.tick) {
            self.emit([json!("ready"), json!(vehicle.name)]);
            self.rinse.accept(vehicle);
        }
    }

    fn arrive(&mut self, name: String, wash: u64, rinse: u64) {
        if !self.names.insert(name.clone()) {
            self.emit([json!("duplicate"), json!(name)]);
            return;
        }
        self.emit([json!("queued"), json!(name)]);
        self.wash.accept(Vehicle {
            name,
            wash,
            rinse,
            brush: None,
        });
    }

    fn cancel(&mut self, name: &str) {
        if self.wash.remove_waiting(name) || self.rinse.remove_waiting(name) {
            self.emit([json!("cancel"), json!(name)]);
            return;
        }
        let vehicle = self.wash.interrupt(name);
        let Some(vehicle) = vehicle.or_else(|| self.rinse.interrupt(name)) else {
            self.emit([json!("absent"), json!(name)]);
            return;
        };
        self.emit([json!("cancel"), json!(name)]);
        self.release(&vehicle);
    }

    fn equipment(&mut self, action: &str, stage: char, bay: u64) {
        let bank = self.bank(stage);
        if !bank.numbers.contains(&bay) {
            self.emit([json!("invalid"), json!(stage), json!(bay)]);
            return;
        }
        let online = action == "up";
        if online != bank.down.contains(&bay) {
            self.emit([json!("unchanged"), json!(stage), json!(bay)]);
            return;
        }
        let vehicle = bank.set_online(bay, online);
        self.emit([json!(action), json!(stage), json!(bay)]);
        if let Some(vehicle) = vehicle {
            self.emit([json!("failed"), json!(vehicle.name)]);
            self.release(&vehicle);
        }
    }

    pub fn handle(&mut self, event: &[Value]) {
        match event[1].as_str().expect("an action") {
            "arrive" => {
                let (name, wash, rinse) = arguments(event);
                self.arrive(name, wash, rinse);
            }
            "cancel" => {
                let (name,): (String,) = arguments(event);
                self.cancel(&name);
            }
            action => {
                let (stage, bay) = arguments(event);
                self.equipment(action, stage, bay);
            }
        }
    }

    /// Give rinse bays their waiting vehicles before issuing new brushes.
    pub fn dispatch(&mut self) {
        let tick = self.tick;
        for stage in ['R', 'W'] {
            for bay in self.bank(stage).vacancies() {
                if self.bank(stage).line.is_empty() {
                    break;
                }
                if stage == 'W' && self.brushes.clean.is_empty() {
                    break;
                }
                let vehicle = if stage == 'W' {
                    let vehicle = self.wash.start(tick, bay);
                    self.brushes.issue(vehicle);
                    vehicle
                } else {
                    self.rinse.start(tick, bay)
                };
                let (name, brush) = (json!(vehicle.name), json!(vehicle.brush));
                self.emit([json!("start"), json!(stage), json!(bay), name, brush]);
            }
        }
    }

    /// Only live runs and cleaning cycles can wake an idle yard.
    pub fn deadlines(&self) -> impl Iterator<Item = u64> {
        let drying = self.brushes.drying.values().copied();
        drying
            .chain(self.rinse.next_due())
            .chain(self.wash.next_due())
    }

    pub fn report(&self) -> Value {
        let waiting = self.wash.line.iter().map(|vehicle| &vehicle.name);
        let transfer = self.rinse.line.iter();
        let transfer = transfer.map(|vehicle| (&vehicle.name, vehicle.brush));
        let running = [self.wash.occupied(), self.rinse.occupied()].concat();
        let down = [self.wash.unavailable(), self.rinse.unavailable()].concat();
        json!({
            "log": self.log,
            "waiting": waiting.collect::<Vec<_>>(),
            "transfer": transfer.collect::<Vec<_>>(),
            "running": running,
            "down": down,
            "clean": self.brushes.clean,
            "cleaning": self.brushes.schedule(),
        })
    }
}
