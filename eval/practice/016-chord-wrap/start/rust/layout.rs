//! Break lines of text between words.

use std::mem;

/// Return the rows for one line. `first` and `rest` are what the rows start with.
pub fn wrap(line: &str, width: usize, first: &str, rest: &str) -> Vec<String> {
    let mut rows = Vec::new();
    let mut row = first.to_string();
    let mut empty = true;
    for word in line.split(' ').filter(|word| !word.is_empty()) {
        if !empty && row.chars().count() + 1 + word.chars().count() > width {
            rows.push(mem::replace(&mut row, rest.to_string()));
            empty = true;
        }
        if !empty {
            row.push(' ');
        }
        row.push_str(word);
        empty = false;
    }
    rows.push(row.trim_end().to_string());
    rows
}
