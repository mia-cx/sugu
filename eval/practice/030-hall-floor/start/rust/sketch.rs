//! Draw the floor with one character per tile.

use crate::room::Size;

const WHOLE: char = '#';
const STRAIGHT: char = '+';

pub fn draw(columns: &[i64], rows: &[i64], tile: Size) -> Vec<String> {
    let character = |piece: Size| if piece == tile { WHOLE } else { STRAIGHT };
    rows.iter()
        .map(|&depth| {
            columns
                .iter()
                .map(|&width| character(Size { width, depth }))
                .collect()
        })
        .collect()
}
