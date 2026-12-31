//! Messages as plain text: a mention is written @{id|name}, and a plain @ as @@.

use crate::cells::{Cell, split};

fn is_id(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| matches!(c, 'a'..='z' | '0'..='9' | '-'))
}

fn is_name(text: &str) -> bool {
    !text.is_empty() && !text.contains(['|', '{', '}', '\n'])
}

/// Turn marked-up text into cells.
pub fn read(text: &str) -> Vec<Cell> {
    let mut cells = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        if let Some(after) = rest.strip_prefix("@@") {
            plain.push('@');
            rest = after;
        } else if let Some(after) = rest.strip_prefix("@{") {
            let Some((inside, after)) = after.split_once('}') else {
                break;
            };
            if let Some((id, name)) = inside.split_once('|')
                && is_id(id)
                && is_name(name)
            {
                cells.extend(split(&plain));
                cells.push(Cell::Mention {
                    id: id.to_string(),
                    name: name.to_string(),
                });
                plain.clear();
            }
            rest = after;
        } else {
            plain.push(first);
            rest = &rest[first.len_utf8()..];
        }
    }
    cells.extend(split(&plain));
    cells
}

pub fn write(cells: &[Cell]) -> String {
    cells
        .iter()
        .map(|cell| match cell {
            Cell::Character(character) => character.replace('@', "@@"),
            Cell::Mention { id, name } => format!("@{{{id}|{name}}}"),
        })
        .collect()
}
