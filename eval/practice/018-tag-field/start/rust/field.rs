//! The message field: what the keys and the mouse do.

use serde::Serialize;

use crate::cells::{Cell, split};
use crate::layout::Layout;
use crate::markup;

#[derive(Serialize)]
pub struct Look {
    rows: Vec<String>,
    caret: (usize, usize),
    selected: String,
}

pub struct Field {
    columns: usize,
    cells: Vec<Cell>,
    caret: usize,
    anchor: usize,
    /// The column that up and down try to keep.
    pub goal: Option<usize>,
}

impl Field {
    pub fn new(columns: usize, text: &str) -> Self {
        let cells = markup::read(text);
        Self {
            columns,
            caret: cells.len(),
            anchor: cells.len(),
            cells,
            goal: None,
        }
    }

    fn layout(&self) -> Layout<'_> {
        Layout::new(&self.cells, self.columns)
    }

    fn selection(&self) -> (usize, usize) {
        (self.anchor.min(self.caret), self.anchor.max(self.caret))
    }

    // Changing the message

    /// Put cells in place of others, with the caret behind them.
    fn replace(&mut self, (start, end): (usize, usize), cells: Vec<Cell>) {
        self.caret = start + cells.len();
        self.anchor = self.caret;
        self.cells.splice(start..end, cells);
    }

    pub fn type_text(&mut self, text: &str) {
        self.replace(self.selection(), split(text));
    }

    pub fn paste(&mut self, text: &str) {
        self.replace(self.selection(), markup::read(text));
    }

    pub fn mention(&mut self, id: String, name: String) {
        self.replace(self.selection(), vec![Cell::Mention { id, name }]);
    }

    pub fn back(&mut self) {
        let (mut start, end) = self.selection();
        if start == end {
            start = start.saturating_sub(1);
        }
        self.replace((start, end), Vec::new());
    }

    pub fn delete(&mut self) {
        let (start, mut end) = self.selection();
        if start == end {
            end = (end + 1).min(self.cells.len());
        }
        self.replace((start, end), Vec::new());
    }

    pub fn copy(&self) -> String {
        let (start, end) = self.selection();
        markup::write(&self.cells[start..end])
    }

    pub fn cut(&mut self) -> String {
        let copied = self.copy();
        self.replace(self.selection(), Vec::new());
        copied
    }

    pub fn send(&mut self) -> String {
        let sent = markup::write(&self.cells);
        self.replace((0, self.cells.len()), Vec::new());
        sent
    }

    // Moving about

    fn go(&mut self, place: usize, extend: bool) {
        self.caret = place;
        if !extend {
            self.anchor = place;
        }
    }

    pub fn left(&mut self, extend: bool) {
        let (start, end) = self.selection();
        if start < end && !extend {
            self.go(start, extend);
        } else {
            self.go(self.caret.saturating_sub(1), extend);
        }
    }

    pub fn right(&mut self, extend: bool) {
        let (start, end) = self.selection();
        if start < end && !extend {
            self.go(end, extend);
        } else {
            self.go((self.caret + 1).min(self.cells.len()), extend);
        }
    }

    pub fn home(&mut self, extend: bool) {
        let layout = self.layout();
        let (row, _) = layout.locate(self.caret);
        self.go(layout.starts[row], extend);
    }

    pub fn end(&mut self, extend: bool) {
        let layout = self.layout();
        let (row, _) = layout.locate(self.caret);
        self.go(layout.last_place(row), extend);
    }

    pub fn up(&mut self, extend: bool) {
        self.climb(-1, extend);
    }

    pub fn down(&mut self, extend: bool) {
        self.climb(1, extend);
    }

    fn climb(&mut self, by: i64, extend: bool) {
        let layout = self.layout();
        let (row, column) = layout.locate(self.caret);
        let goal = self.goal.unwrap_or(column);
        let row = row as i64 + by;
        let place = if (0..layout.starts.len() as i64).contains(&row) {
            layout.place_at(row, goal as i64)
        } else {
            self.caret
        };
        self.goal = Some(goal);
        self.go(place, extend);
    }

    pub fn click(&mut self, row: i64, column: i64, extend: bool) {
        self.go(self.layout().place_at(row - 1, column), extend);
    }

    pub fn all(&mut self) {
        self.anchor = 0;
        self.caret = self.cells.len();
    }

    pub fn look(&self) -> Look {
        let layout = self.layout();
        let (row, column) = layout.locate(self.caret);
        Look {
            rows: layout.rows(),
            caret: (row + 1, column),
            selected: self.copy(),
        }
    }
}
