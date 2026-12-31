//! Price an observing run on a single night, with 18:00 as minute zero.

use crate::Session;

const DAY: i32 = 24 * 60;
const DUSK: i32 = 18 * 60;
pub const NIGHT: i32 = 12 * 60;
const BLOCK: i32 = 15;

/// Translate a wall time to a minute on the desk's overnight scale.
pub fn minute(clock: &str) -> i32 {
    let (hour, mins) = clock.split_once(':').expect("a time as HH:MM");
    let number = |digits: &str| digits.parse::<i32>().expect("a time in digits");
    (number(hour) * 60 + number(mins) - DUSK).rem_euclid(DAY)
}

pub struct Tariff {
    minimum: i32,
    rate: i32,
}

impl Tariff {
    pub fn new(session: &Session) -> Self {
        Self {
            minimum: session.minimum,
            rate: session.rate,
        }
    }

    /// One minimum per booking and a flat rate for each started block.
    pub fn charge(&self, start: i32, end: i32) -> i32 {
        if start == end {
            return 0;
        }
        let blocks = (end - start + BLOCK - 1) / BLOCK;
        self.minimum.max(blocks * self.rate)
    }
}
