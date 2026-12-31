//! Rows on the screen, and which place in the message is where.

use crate::cells::Cell;

pub struct Layout<'a> {
    cells: &'a [Cell],
    /// The index of the first cell of each row.
    pub starts: Vec<usize>,
}

fn columns(cells: &[Cell]) -> usize {
    cells.iter().map(Cell::width).sum()
}

impl<'a> Layout<'a> {
    pub fn new(cells: &'a [Cell], width: usize) -> Self {
        let mut starts = vec![0];
        let mut used = 0;
        let mut after_space = None;
        for (index, cell) in cells.iter().enumerate() {
            if cell.is("\n") {
                starts.push(index + 1);
                used = 0;
                after_space = None;
                continue;
            }
            if cell.is(" ") {
                after_space = Some(index + 1);
            } else if used + cell.width() > width && index > starts[starts.len() - 1] {
                let mut start = after_space.unwrap_or(index);
                if columns(&cells[start..index]) + cell.width() > width {
                    if start < index {
                        starts.push(start);
                    }
                    start = index;
                }
                starts.push(start);
                used = columns(&cells[start..index]);
                after_space = None;
            }
            used += cell.width();
        }
        Self { cells, starts }
    }

    /// The last place that belongs to a row. The one after its last cell is in the next row.
    pub fn last_place(&self, row: usize) -> usize {
        match self.starts.get(row + 1) {
            Some(next) => next - 1,
            None => self.cells.len(),
        }
    }

    /// The row and column of a place in the message.
    pub fn locate(&self, place: usize) -> (usize, usize) {
        let row = self.starts.partition_point(|&start| start <= place) - 1;
        (row, columns(&self.cells[self.starts[row]..place]))
    }

    /// The place nearest to a column of a row.
    pub fn place_at(&self, row: i64, mut column: i64) -> usize {
        let row = row.clamp(0, self.starts.len() as i64 - 1) as usize;
        for place in self.starts[row]..self.last_place(row) {
            let size = self.cells[place].width() as i64;
            if 2 * column < size || column < 1 {
                return place;
            }
            column -= size;
        }
        self.last_place(row)
    }

    pub fn rows(&self) -> Vec<String> {
        let ends = self.starts[1..].iter().copied().chain([self.cells.len()]);
        self.starts
            .iter()
            .zip(ends)
            .map(|(&start, end)| {
                let row: String = self.cells[start..end].iter().map(Cell::to_string).collect();
                row.trim_end_matches('\n').to_string()
            })
            .collect()
    }
}
