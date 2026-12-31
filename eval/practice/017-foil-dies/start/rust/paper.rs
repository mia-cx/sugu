//! A flat sheet with printable front and back faces.

use std::collections::HashMap;

pub type Position = (i32, i32);

#[derive(Default)]
pub struct Surface {
    pub stamp: Option<usize>,
    pub marks: Vec<String>,
}

#[derive(Default)]
pub struct Layer {
    pub top: Surface,
    pub bottom: Surface,
}

pub struct Sheet {
    pub width: i32,
    pub height: i32,
    pub cells: HashMap<Position, Layer>,
}

impl Sheet {
    pub fn new(width: i32, height: i32) -> Self {
        let cells = (0..height)
            .flat_map(|y| (0..width).map(move |x| ((x, y), Layer::default())))
            .collect();
        Self {
            width,
            height,
            cells,
        }
    }

    /// Look directly through holes. Off-sheet positions are empty too.
    pub fn exposed(&self, side: char, position: Position) -> Option<&Surface> {
        let cell = self.cells.get(&position)?;
        Some(if side == 'T' { &cell.top } else { &cell.bottom })
    }

    pub fn exposed_mut(&mut self, side: char, position: Position) -> Option<&mut Surface> {
        let cell = self.cells.get_mut(&position)?;
        Some(if side == 'T' {
            &mut cell.top
        } else {
            &mut cell.bottom
        })
    }

    /// Cut holes in the sheet.
    pub fn punch(&mut self, positions: &[Position]) {
        for position in positions {
            self.cells.remove(position);
        }
    }
}
