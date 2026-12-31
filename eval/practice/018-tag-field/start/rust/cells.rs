//! What a message is made of: characters as people see them, and mentions.

use std::fmt;

const GLUE: char = '\u{200d}';

#[derive(Clone)]
pub enum Cell {
    Character(String),
    Mention { id: String, name: String },
}

impl Cell {
    pub fn is(&self, character: &str) -> bool {
        matches!(self, Cell::Character(own) if own == character)
    }

    /// The columns a cell takes up on the screen.
    pub fn width(&self) -> usize {
        if self.is("\n") {
            0
        } else {
            self.to_string().chars().count()
        }
    }
}

impl fmt::Display for Cell {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Cell::Character(character) => write!(f, "{character}"),
            Cell::Mention { name, .. } => write!(f, "[{name}]"),
        }
    }
}

/// Whether this code point belongs to the character before it.
fn joins(code_point: char) -> bool {
    matches!(
        code_point,
        '\u{300}'..='\u{36f}' | '\u{fe00}'..='\u{fe0f}' | '\u{1f3fb}'..='\u{1f3ff}' | GLUE
    )
}

/// Split a text into its characters.
pub fn split(text: &str) -> Vec<Cell> {
    let mut characters: Vec<String> = Vec::new();
    for code_point in text.chars() {
        match characters.last_mut() {
            Some(last)
                if last != "\n"
                    && code_point != '\n'
                    && (joins(code_point) || last.ends_with(GLUE)) =>
            {
                last.push(code_point);
            }
            _ => characters.push(code_point.to_string()),
        }
    }
    characters.into_iter().map(Cell::Character).collect()
}
