//! Skirting board: the runs along the walls and the sticks to cut them from.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use crate::room::{Door, Size, Wall};

/// Return the lengths that are left of a wall between its gaps.
fn without(length: i64, mut gaps: Vec<(i64, i64)>) -> Vec<i64> {
    gaps.sort();
    let mut runs = Vec::new();
    let mut position = 0;
    for (from, to) in gaps {
        if from > position {
            runs.push(from - position);
        }
        position = position.max(to);
    }
    if length > position {
        runs.push(length - position);
    }
    runs
}

/// Return the runs along each wall, which a door interrupts.
pub fn wall_runs(room: Size, doors: &[Door]) -> BTreeMap<Wall, Vec<i64>> {
    Wall::ALL
        .into_iter()
        .map(|wall| {
            let gaps = doors
                .iter()
                .filter(|door| door.wall == wall)
                .map(|door| (door.from, door.to))
                .collect();
            (wall, without(wall.length(room), gaps))
        })
        .collect()
}

/// Cut full sticks first, then fit the rests, longest first, into the first stick with room.
pub fn count_sticks<'a>(runs: impl IntoIterator<Item = &'a i64>, stick: i64) -> i64 {
    let mut full = 0;
    let mut rests = Vec::new();
    for run in runs {
        full += run / stick;
        if run % stick > 0 {
            rests.push(run % stick);
        }
    }
    rests.sort_by_key(|&rest| Reverse(rest));

    let mut spare: Vec<i64> = Vec::new();
    for rest in rests {
        match spare.iter_mut().find(|left| **left >= rest) {
            Some(left) => *left -= rest,
            None => spare.push(stick - rest),
        }
    }
    full + spare.len() as i64
}
