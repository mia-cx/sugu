//! Lay out a spine label on one or two lines.

use std::io;

use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Label {
    title: String,
    width: usize,
}

/// Strip the control marks and remember possible line endings.
fn decode(title: &str) -> Result<(Vec<char>, Vec<usize>), Value> {
    let mut letters = Vec::new();
    let mut cuts = Vec::new();
    let mut offset = 0;
    let mut escape = false;
    for (index, char) in title.chars().enumerate() {
        if escape {
            if !matches!(char, '|' | '\\') {
                return Err(json!({"escape": index}));
            }
            letters.push(char);
            offset += char.len_utf8();
            escape = false;
        } else if char == '\\' {
            escape = true;
        } else if char == '|' {
            cuts.push(offset);
        } else {
            letters.push(char);
            offset += char.len_utf8();
        }
    }
    if escape {
        return Err(json!({"escape": title.chars().count()}));
    }
    Ok((letters, cuts))
}

/// Return the printable lines or the first label error.
fn solve(label: &Label) -> Value {
    let (text, cuts) = match decode(&label.title) {
        Ok(decoded) => decoded,
        Err(error) => return error,
    };
    let width = label.width;
    if text.len() <= width {
        return json!([String::from_iter(text)]);
    }
    for &cut in cuts.iter().rev() {
        if cut <= width && text.len() - cut <= width {
            let (first, second) = text.split_at(cut);
            return json!([String::from_iter(first), String::from_iter(second)]);
        }
    }
    json!({"overflow": true})
}

fn main() {
    let label = serde_json::from_reader(io::stdin()).expect("a label as JSON");
    println!("{}", solve(&label));
}
