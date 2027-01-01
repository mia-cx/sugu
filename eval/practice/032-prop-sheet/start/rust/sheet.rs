//! A prop sheet as a list of entries. Whatever isn't changed keeps its lines.

use crate::fields::{fold, join_parts, split_parts};

/// A prop line, a field, or a line without meaning, with its lines in the file.
#[derive(Default)]
pub struct Entry {
    pub lines: Vec<String>,
    pub prop: Option<u32>,
    pub name: Option<String>,
    pub parts: Vec<String>,
}

impl Entry {
    pub fn field(prop: u32, name: String, parts: Vec<String>) -> Self {
        Self {
            lines: fold(&format!("{name}={}", join_parts(&parts))),
            prop: Some(prop),
            name: Some(name),
            parts,
        }
    }

    /// A folded line goes on with the last part and may bring more.
    fn carry_on(&mut self, line: &str, text: &str) {
        let mut more = split_parts(text).into_iter();
        self.lines.push(line.to_owned());
        if let (Some(last), Some(first)) = (self.parts.last_mut(), more.next()) {
            last.push_str(&first);
        }
        self.parts.extend(more);
    }
}

pub fn read(text: &str) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    let mut prop = None;
    for line in text.lines() {
        if let Some(text) = line.strip_prefix(' ') {
            let field = entries.last_mut().expect("a field above a folded line");
            field.carry_on(line, text);
            continue;
        }
        let mut entry = Entry {
            lines: vec![line.to_owned()],
            ..Entry::default()
        };
        if let Some(number) = line.strip_prefix("prop ") {
            prop = Some(number.parse().expect("the number of a prop"));
            entry.prop = prop;
        } else if !line.is_empty() && !line.starts_with('#') {
            let (name, text) = line.split_once('=').expect("a field with its parts");
            entry.prop = prop;
            entry.name = Some(name.to_owned());
            entry.parts = split_parts(text);
        }
        entries.push(entry);
    }
    entries
}

pub fn write(entries: &[Entry]) -> String {
    entries
        .iter()
        .flat_map(|entry| &entry.lines)
        .map(|line| format!("{line}\n"))
        .collect()
}
