//! The walls of a room and what can be wrong with its doors.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// How far something goes from west to east and from north to south.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
pub struct Size {
    pub width: i64,
    pub depth: i64,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Wall {
    North,
    East,
    South,
    West,
}

impl Wall {
    pub const ALL: [Wall; 4] = [Wall::North, Wall::East, Wall::South, Wall::West];

    pub fn length(self, room: Size) -> i64 {
        match self {
            Wall::North | Wall::South => room.width,
            Wall::East | Wall::West => room.depth,
        }
    }
}

#[derive(Deserialize)]
pub struct Door {
    pub wall: Wall,
    pub from: i64,
    pub to: i64,
}

/// List the doors that don't fit their wall, numbered from 1.
pub fn problems(room: Size, doors: &[Door]) -> Vec<Value> {
    (1..)
        .zip(doors)
        .filter(|(_, door)| door.to > door.wall.length(room))
        .map(|(number, _): (usize, _)| json!(["door", number]))
        .collect()
}
