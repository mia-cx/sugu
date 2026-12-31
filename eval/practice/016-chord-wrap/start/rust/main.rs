//! Wrap typed songs to the width of a page.

mod layout;

use std::io;

use layout::wrap;

fn heading(line: &str) -> Vec<String> {
    let title = line[1..].trim_matches(' ');
    vec![title.to_string(), "=".repeat(title.chars().count())]
}

/// Group the lines between blank lines. A heading is a block of its own.
fn blocks<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<Vec<&'a str>> {
    let mut found = Vec::new();
    let mut block = Vec::new();
    for line in lines {
        let starts_song = line.starts_with("# ");
        let blank = line.trim_matches(' ').is_empty();
        if !block.is_empty() && (starts_song || blank) {
            found.push(block);
            block = Vec::new();
        }
        if starts_song {
            found.push(vec![line]);
        } else if !blank {
            block.push(line);
        }
    }
    if !block.is_empty() {
        found.push(block);
    }
    found
}

fn refrain(block: &[&str], width: usize) -> Vec<String> {
    let mut lines = block.to_vec();
    lines[0] = &lines[0][1..];
    lines
        .iter()
        .flat_map(|line| wrap(line, width, &" ".repeat(6), &" ".repeat(8)))
        .collect()
}

fn verse(block: &[&str], width: usize, number: usize) -> Vec<String> {
    let mut rows = Vec::new();
    let mut label = format!("{:<4}", format!("{number}."));
    for line in block {
        rows.extend(wrap(line, width, &label, &" ".repeat(6)));
        label = " ".repeat(4);
    }
    rows
}

fn solve(text: &str) -> String {
    let mut lines = text.split('\n');
    let first = lines.next().unwrap_or_default();
    let width = first.trim().parse().expect("the width of the page");
    let mut number = 0;
    let mut printed = Vec::new();
    for block in blocks(lines) {
        let rows = if block[0].starts_with("# ") {
            number = 0;
            heading(block[0])
        } else if block[0].starts_with('>') {
            refrain(&block, width)
        } else {
            number += 1;
            verse(&block, width, number)
        };
        printed.push(rows.join("\n"));
    }
    printed.join("\n\n")
}

fn main() {
    let text = io::read_to_string(io::stdin()).expect("songs as UTF-8");
    print!("{}", solve(&text));
}
