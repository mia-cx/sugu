//! Proof both faces and reconcile the foil spent on every impression.

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;

use crate::paper::{Position, Sheet};

pub type Mark = (String, char, i32, i32);

#[derive(Serialize)]
pub struct Ticket {
    top: Vec<String>,
    bottom: Vec<String>,
    marks: Vec<Mark>,
    waste: Vec<(usize, usize)>,
    thickest: (usize, usize),
}

struct Impression {
    colour: char,
    spent: usize,
}

pub struct Press {
    pub sheet: Sheet,
    impressions: BTreeMap<usize, Impression>,
    marks: Vec<String>,
}

impl Press {
    pub fn new(sheet: Sheet) -> Self {
        Self {
            sheet,
            impressions: BTreeMap::new(),
            marks: Vec::new(),
        }
    }

    /// Multiple registration marks may share a point.
    pub fn register(
        &mut self,
        name: &str,
        side: char,
        position: Position,
    ) -> Result<(), &'static str> {
        if self.marks.iter().any(|mark| mark == name) {
            return Err("duplicate");
        }
        let face = self.sheet.exposed_mut(side, position).ok_or("outside")?;
        face.marks.push(name.to_string());
        self.marks.push(name.to_string());
        Ok(())
    }

    /// Spend foil even where the die misses the paper.
    pub fn stamp(&mut self, number: usize, colour: char, side: char, positions: &[Position]) {
        let mut ink = Impression { colour, spent: 0 };
        for &position in positions {
            ink.spent += 1;
            if let Some(face) = self.sheet.exposed_mut(side, position) {
                face.stamp = Some(number);
            }
        }
        self.impressions.insert(number, ink);
    }

    /// Read both faces without changing the state of the press.
    pub fn proof(&self) -> Ticket {
        Proof::new(self).render()
    }
}

struct Proof<'a> {
    press: &'a Press,
    visible: HashMap<&'a str, Mark>,
    counts: HashMap<usize, usize>,
}

impl<'a> Proof<'a> {
    fn new(press: &'a Press) -> Self {
        Self {
            press,
            visible: HashMap::new(),
            counts: HashMap::new(),
        }
    }

    fn pixel(&mut self, side: char, x: i32, y: i32) -> char {
        let press = self.press;
        let Some(face) = press.sheet.exposed(side, (x, y)) else {
            return '-';
        };
        if let Some(number) = face.stamp {
            *self.counts.entry(number).or_default() += 1;
            return press.impressions[&number].colour;
        }
        for name in &face.marks {
            self.visible.insert(name, (name.clone(), side, x, y));
        }
        '.'
    }

    fn image(&mut self, side: char) -> Vec<String> {
        let (width, height) = (self.press.sheet.width, self.press.sheet.height);
        (0..height)
            .map(|y| (0..width).map(|x| self.pixel(side, x, y)).collect())
            .collect()
    }

    /// Maximum stack depth, and the number of grid positions at that depth.
    fn thickness(&self) -> (usize, usize) {
        let count = self.press.sheet.cells.len();
        (if count > 0 { 1 } else { 0 }, count)
    }

    /// Count hidden and discarded foil with the original pass number.
    fn losses(&self) -> Vec<(usize, usize)> {
        self.press
            .impressions
            .iter()
            .map(|(number, ink)| {
                let count = self.counts.get(number).unwrap_or(&0);
                (*number, ink.spent - count)
            })
            .collect()
    }

    fn register(&self) -> Vec<Mark> {
        self.press
            .marks
            .iter()
            .filter_map(|name| self.visible.get(name.as_str()).cloned())
            .collect()
    }

    fn render(mut self) -> Ticket {
        let top = self.image('T');
        let bottom = self.image('B');
        Ticket {
            top,
            bottom,
            marks: self.register(),
            waste: self.losses(),
            thickest: self.thickness(),
        }
    }
}
