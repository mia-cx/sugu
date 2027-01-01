//! Divide the floor into tiles and sort the pieces for the saw.

use std::collections::BTreeMap;
use std::iter;

use serde::Serialize;

use crate::room::Size;

#[derive(Serialize)]
pub struct Pieces {
    whole: usize,
    /// Width, depth and count.
    straight: Vec<(i64, i64, usize)>,
}

/// Return the widths of the columns, or the depths of the rows, from wall to wall.
pub fn strips(length: i64, tile: i64, start: i64) -> Vec<i64> {
    let first = if start > 0 { start } else { tile };
    let lines: Vec<i64> = iter::once(0)
        .chain((first..length).step_by(tile as usize))
        .chain([length])
        .collect();
    lines.windows(2).map(|pair| pair[1] - pair[0]).collect()
}

fn tally(strips: &[i64]) -> BTreeMap<i64, usize> {
    let mut counts = BTreeMap::new();
    for &strip in strips {
        *counts.entry(strip).or_default() += 1;
    }
    counts
}

/// Every row has the same columns, so equal strips can be multiplied.
pub fn count_pieces(columns: &[i64], rows: &[i64], tile: Size) -> Pieces {
    let depths = tally(rows);
    let mut sizes = BTreeMap::new();
    for (width, across) in tally(columns) {
        for (&depth, down) in &depths {
            sizes.insert(Size { width, depth }, across * down);
        }
    }
    Pieces {
        whole: sizes.remove(&tile).unwrap_or(0),
        straight: sizes
            .into_iter()
            .map(|(size, count)| (size.width, size.depth, count))
            .collect(),
    }
}
