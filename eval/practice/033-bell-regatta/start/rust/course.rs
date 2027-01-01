//! Movement and prizes for a straight river course.

use std::collections::{HashMap, HashSet};

/// A bell's square, and the coins that each crew gets for it in seat order.
pub type Award = (i64, Vec<i64>);

pub struct Course {
    /// The push by square.
    pub currents: HashMap<i64, i64>,
    /// The square and purse of every bell that hasn't rung.
    pub bells: Vec<(i64, i64)>,
}

impl Course {
    /// Apply one current at the end of the stroke, even if it runs upstream.
    fn landing(&self, start: i64, stroke: i64, bonus: i64) -> i64 {
        if stroke == 0 {
            return start;
        }
        let square = start + stroke + bonus;
        (square + self.currents.get(&square).unwrap_or(&0)).max(0)
    }

    /// Move crews in seat order.
    pub fn advance(&self, positions: &[i64], strokes: &[i64]) -> Vec<i64> {
        let mut landings = positions.to_vec();
        for (seat, &stroke) in strokes.iter().enumerate() {
            let rowing: HashSet<i64> = landings
                .iter()
                .zip(strokes)
                .filter(|&(_, &card)| card > 0)
                .map(|(&position, _)| position)
                .collect();
            let start = landings[seat];
            landings[seat] = self.landing(start, stroke, wake(start, &rowing));
        }
        landings
    }

    /// Split each purse separately, beginning at the marker each time.
    pub fn awards(&self, landings: &[i64], marker: usize) -> Vec<Award> {
        let front = landings.iter().copied().max().unwrap_or(0);
        let leaders = clockwise_leaders(landings, front, marker);
        // Only bells reached for the first time are still on the course.
        self.bells
            .iter()
            .take_while(|&&(square, _)| square <= front)
            .map(|&(square, purse)| (square, split(purse, &leaders, landings.len())))
            .collect()
    }

    /// Bells are listed upriver in increasing square order.
    pub fn remove(&mut self, awards: &[Award]) {
        self.bells.drain(..awards.len());
    }
}

/// The water one square behind a moving boat carries the next crew.
fn wake(start: i64, rowing: &HashSet<i64>) -> i64 {
    i64::from(rowing.contains(&(start + 1)))
}

/// List the crews at the front in priority order for odd coins.
fn clockwise_leaders(positions: &[i64], front: i64, marker: usize) -> Vec<usize> {
    (0..positions.len())
        .map(|distance| (marker + distance) % positions.len())
        .filter(|&seat| positions[seat] == front)
        .collect()
}

/// Return one share per crew in fixed seat order.
fn split(purse: i64, leaders: &[usize], crews: usize) -> Vec<i64> {
    let count = leaders.len() as i64;
    let mut shares = vec![0; crews];
    for (place, &seat) in (0..).zip(leaders) {
        shares[seat] = purse / count + i64::from(place < purse % count);
    }
    shares
}
