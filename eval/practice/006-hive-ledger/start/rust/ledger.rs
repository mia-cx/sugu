//! Which frame hangs where, with everything needed to take changes back.

use std::collections::BTreeMap;

/// A command that can't be done.
pub struct Problem(pub &'static str);

/// Hive and index.
type Spot = (String, usize);

/// A spot is `None` for a frame that hangs nowhere.
struct Change {
    frame: i64,
    before: Option<Spot>,
    after: Option<Spot>,
}

/// Hives, the finished steps, and the changes of inspections that are still open.
pub struct Ledger {
    hives: BTreeMap<String, Vec<i64>>,
    room: usize,
    next_number: i64,
    done: Vec<Vec<Change>>,
    undone: Vec<Vec<Change>>,
    inspections: Vec<Vec<Change>>,
}

impl Ledger {
    pub fn new(hives: BTreeMap<String, Vec<i64>>, room: usize) -> Self {
        let next_number = hives.values().flatten().max().unwrap_or(&0) + 1;
        Self {
            hives,
            room,
            next_number,
            done: Vec::new(),
            undone: Vec::new(),
            inspections: Vec::new(),
        }
    }

    // Changing frames

    fn find(&self, frame: i64) -> Result<Spot, Problem> {
        for (hive, frames) in &self.hives {
            if let Some(index) = frames.iter().position(|&other| other == frame) {
                return Ok((hive.clone(), index));
            }
        }
        Err(Problem("no such frame"))
    }

    fn check_spot(&self, hive: &str, place: i64, moving: Option<i64>) -> Result<Spot, Problem> {
        let frames = self.hives.get(hive).ok_or(Problem("no such hive"))?;
        let others = frames
            .iter()
            .filter(|&&frame| Some(frame) != moving)
            .count();
        if others >= self.room {
            return Err(Problem("hive full"));
        }
        if !(1..=others as i64 + 1).contains(&place) {
            return Err(Problem("no such place"));
        }
        Ok((hive.to_string(), place as usize - 1))
    }

    pub fn add(&mut self, hive: &str, place: i64) -> Result<i64, Problem> {
        let frame = self.next_number;
        let after = self.check_spot(hive, place, None)?;
        self.change(frame, None, Some(after));
        Ok(frame)
    }

    pub fn move_frame(&mut self, frame: i64, hive: &str, place: i64) -> Result<(), Problem> {
        let before = self.find(frame)?;
        let after = self.check_spot(hive, place, Some(frame))?;
        self.change(frame, Some(before), Some(after));
        Ok(())
    }

    pub fn melt(&mut self, frame: i64) -> Result<(), Problem> {
        let before = self.find(frame)?;
        self.change(frame, Some(before), None);
        Ok(())
    }

    fn change(&mut self, frame: i64, before: Option<Spot>, after: Option<Spot>) {
        if before == after {
            return;
        }
        let change = Change {
            frame,
            before,
            after,
        };
        self.apply(&change);
        self.undone.clear();
        match self.inspections.last_mut() {
            Some(changes) => changes.push(change),
            None => self.done.push(vec![change]),
        }
    }

    fn apply(&mut self, change: &Change) {
        match &change.before {
            Some((hive, index)) => {
                self.frames(hive).remove(*index);
            }
            None => self.next_number = self.next_number.max(change.frame + 1),
        }
        if let Some(spot) = &change.after {
            self.hang(change.frame, spot);
        }
    }

    fn revert(&mut self, change: &Change) {
        for frames in self.hives.values_mut() {
            if let Some(index) = frames.iter().position(|&frame| frame == change.frame) {
                frames.remove(index);
            }
        }
        match &change.before {
            Some(spot) => self.hang(change.frame, spot),
            None => self.next_number = self.next_number.min(change.frame),
        }
    }

    fn hang(&mut self, frame: i64, (hive, index): &Spot) {
        let frames = self.frames(hive);
        frames.insert(frames.len().min(*index), frame);
    }

    fn frames(&mut self, hive: &str) -> &mut Vec<i64> {
        self.hives.get_mut(hive).expect("a hive in the ledger")
    }

    // Steps and inspections

    pub fn open(&mut self) {
        self.inspections.push(Vec::new());
    }

    fn end_inspection(&mut self) -> Result<Vec<Change>, Problem> {
        self.inspections.pop().ok_or(Problem("no inspection"))
    }

    pub fn close(&mut self) -> Result<(), Problem> {
        let changes = self.end_inspection()?;
        if let Some(outer) = self.inspections.last_mut() {
            outer.extend(changes);
        } else if !changes.is_empty() {
            self.done.push(changes);
        }
        Ok(())
    }

    pub fn abandon(&mut self) -> Result<(), Problem> {
        for change in self.end_inspection()? {
            self.revert(&change);
        }
        Ok(())
    }

    pub fn undo(&mut self) -> Result<(), Problem> {
        if !self.inspections.is_empty() {
            return Err(Problem("inspection open"));
        }
        let step = self.done.pop().ok_or(Problem("nothing to undo"))?;
        for change in step.iter().rev() {
            self.revert(change);
        }
        self.undone.push(step);
        Ok(())
    }

    pub fn redo(&mut self) -> Result<(), Problem> {
        if !self.inspections.is_empty() {
            return Err(Problem("inspection open"));
        }
        let step = self.undone.pop().ok_or(Problem("nothing to redo"))?;
        for change in &step {
            self.apply(change);
        }
        self.done.push(step);
        Ok(())
    }

    pub fn show(&self) -> &BTreeMap<String, Vec<i64>> {
        &self.hives
    }
}
