//! Plan stencilled walls.

use std::collections::HashMap;
use std::io;

use serde::Deserialize;
use serde_json::{Value, json};

/// A row and a column.
type Place = (isize, isize);

type Sheet = Vec<Vec<char>>;

#[derive(Deserialize)]
struct Stencil {
    sheet: Vec<String>,
    pin: Place,
}

#[derive(Deserialize)]
struct Stamp {
    stencil: String,
    at: Place,
    back: bool,
    turns: usize,
    paint: char,
}

#[derive(Deserialize)]
struct Plan {
    wall: Vec<String>,
    stencils: HashMap<String, Stencil>,
    stamps: Vec<Stamp>,
}

fn grid(rows: &[String]) -> Vec<Vec<char>> {
    rows.iter().map(|row| row.chars().collect()).collect()
}

fn turn_back(mut sheet: Sheet, (row, column): Place) -> (Sheet, Place) {
    let width = sheet[0].len() as isize;
    for line in &mut sheet {
        line.reverse();
    }
    (sheet, (row, width - 1 - column))
}

/// Turn clockwise. The bottom row becomes the left column.
fn turn(mut sheet: Sheet, (mut row, mut column): Place, turns: usize) -> (Sheet, Place) {
    let height = sheet.len() as isize;
    for _ in 0..turns {
        sheet = (0..sheet[0].len())
            .map(|at| sheet.iter().rev().map(|line| line[at]).collect())
            .collect();
        (row, column) = (column, height - 1 - row);
    }
    (sheet, (row, column))
}

/// The wall squares that this stamp paints, counted from 0.
fn holes(stencil: &Stencil, stamp: &Stamp) -> Vec<Place> {
    let mut sheet = grid(&stencil.sheet);
    let mut pin = (stencil.pin.0 - 1, stencil.pin.1 - 1);
    if stamp.back {
        (sheet, pin) = turn_back(sheet, pin);
    }
    (sheet, pin) = turn(sheet, pin, stamp.turns);
    let (top, left) = (stamp.at.0 - 1 - pin.0, stamp.at.1 - 1 - pin.1);
    let mut squares = Vec::new();
    for (row, line) in (top..).zip(&sheet) {
        for (column, &spot) in (left..).zip(line) {
            if spot == '#' {
                squares.push((row, column));
            }
        }
    }
    squares
}

fn solve(plan: &Plan) -> Value {
    let mut wall = grid(&plan.wall);
    let (height, width) = (wall.len() as isize, wall[0].len() as isize);
    let mut refused = Vec::new();
    for (number, stamp) in (1..).zip(&plan.stamps) {
        let squares = holes(&plan.stencils[&stamp.stencil], stamp);
        if squares
            .iter()
            .any(|(r, c)| !(0..height).contains(r) || !(0..width).contains(c))
        {
            refused.push(number);
            continue;
        }
        for (row, column) in squares {
            wall[row as usize][column as usize] = stamp.paint;
        }
    }
    let wall: Vec<String> = wall.iter().map(String::from_iter).collect();
    json!({"wall": wall, "refused": refused})
}

fn main() {
    let plan = serde_json::from_reader(io::stdin()).expect("a plan as JSON");
    println!("{}", solve(&plan));
}
