use crate::pixels::Pixels;

/// One tile as it was before an edit.
pub struct Change {
    pub tile: usize,
    pub before: Pixels,
}

/// Undo and redo steps for one document.
pub struct History {
    done: Vec<Change>,
    undone: Vec<Change>,
    limit: usize,
}

impl History {
    /// An empty history that keeps the latest `limit` changes.
    pub fn new(limit: usize) -> Self {
        History { done: vec![], undone: vec![], limit: limit.max(1) }
    }

    /// Records a change that was just made, and forgets every step that could be redone.
    pub fn record(&mut self, change: Change) {
        self.undone.clear();
        self.done.push(change);
        if self.done.len() > self.limit {
            self.done.remove(0);
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    /// Takes back the latest change. Does nothing when there is none.
    pub fn undo(&mut self, tiles: &mut [Pixels]) {
        if let Some(change) = self.done.pop() {
            self.undone.push(exchange(tiles, change));
        }
    }

    /// Makes the latest undone change again. Does nothing when there is none.
    pub fn redo(&mut self, tiles: &mut [Pixels]) {
        if let Some(change) = self.undone.pop() {
            self.done.push(exchange(tiles, change));
        }
    }

    /// How many pixels the recorded steps keep in memory.
    pub fn stored_pixels(&self) -> i32 {
        let sizes = self.done.iter().chain(&self.undone).map(|c| c.before.size());
        sizes.map(|s| s.width * s.height).sum()
    }
}

// Installs the saved tile and returns a change that holds the one it replaced.
fn exchange(tiles: &mut [Pixels], change: Change) -> Change {
    let before = std::mem::replace(&mut tiles[change.tile], change.before);
    Change { tile: change.tile, before }
}
