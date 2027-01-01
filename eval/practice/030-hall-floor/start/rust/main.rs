//! Plan the tiles and the skirting for the floor of a hall.

mod room;
mod sketch;
mod skirting;
mod tiles;

use std::io;

use serde::Deserialize;
use serde_json::{Value, json};

use room::{Door, Size, problems};
use sketch::draw;
use skirting::{count_sticks, wall_runs};
use tiles::{count_pieces, strips};

#[derive(Deserialize)]
struct Job {
    room: Size,
    tile: Size,
    /// Where the first tile lines are, from the west and the north wall.
    start: (i64, i64),
    doors: Vec<Door>,
    spare: i64,
    #[serde(rename = "box")]
    tiles_per_box: i64,
    bag: i64,
    stick: i64,
}

/// Return how many packs of this size hold the amount.
fn divide_up(amount: i64, size: i64) -> i64 {
    (amount + size - 1) / size
}

/// Return the plan, or the problems that stand in its way.
fn solve(job: &Job) -> Value {
    let &Job { room, tile, .. } = job;
    let found = problems(room, &job.doors);
    if !found.is_empty() {
        return json!({"problems": found});
    }

    let columns = strips(room.width, tile.width, job.start.0);
    let rows = strips(room.depth, tile.depth, job.start.1);
    let skirting = wall_runs(room, &job.doors);
    let pieces = (columns.len() * rows.len()) as i64;
    let tiles = divide_up(pieces * (100 + job.spare), 100);
    json!({
        "pieces": count_pieces(&columns, &rows, tile),
        "order": {
            "tiles": tiles,
            "boxes": divide_up(tiles, job.tiles_per_box),
            "bags": divide_up(room.width * room.depth, job.bag),
            "sticks": count_sticks(skirting.values().flatten(), job.stick),
        },
        "skirting": skirting,
        "sketch": draw(&columns, &rows, tile),
    })
}

fn main() {
    let job = serde_json::from_reader(io::stdin()).expect("a job as JSON");
    println!("{}", solve(&job));
}
