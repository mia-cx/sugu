//! Find readings on a proof strip without splitting a piece of type.

use std::io;

use serde::Deserialize;
use serde_json::{Value, json};

const VOWELS: &str = "aeiouAEIOU";
/// The combining marks, and the vowels with each of them in the same order.
const ACCENTS: [(char, &str); 2] = [('\u{301}', "áéíóúÁÉÍÓÚ"), ('\u{308}', "äëïöüÄËÏÖÜ")];
const DOUBLES: &str = "æÆœŒßẞ";

#[derive(Deserialize)]
struct Search {
    reading: String,
    strips: Vec<String>,
}

/// One piece of type in lower case, with its span in the original text.
struct Piece {
    letter: char,
    start: usize,
    end: usize,
}

fn is_letter(char: char) -> bool {
    char.is_ascii_alphabetic()
        || DOUBLES.contains(char)
        || ACCENTS.iter().any(|(_, forms)| forms.contains(char))
}

/// Return the pieces of a text, or `None` if anything in it can't be read.
/// Only a pattern can have question marks.
fn read(text: &str, pattern: bool) -> Option<Vec<Piece>> {
    let mut pieces = Vec::new();
    let mut chars = text.chars().enumerate().peekable();
    while let Some((start, mut letter)) = chars.next() {
        let mut end = start + 1;
        if matches!(letter, ' ' | '-') {
            continue;
        }
        if letter == '?' && pattern {
            pieces.push(Piece { letter, start, end });
            continue;
        }
        if !is_letter(letter) {
            return None;
        }
        let next = chars.peek().map(|&(_, char)| char);
        if let Some((_, forms)) = ACCENTS.iter().find(|&&(mark, _)| Some(mark) == next) {
            let vowel = VOWELS.chars().position(|vowel| vowel == letter)?;
            letter = forms.chars().nth(vowel)?;
            end += 1;
            chars.next();
        }
        letter = letter.to_lowercase().next()?;
        pieces.push(Piece { letter, start, end });
    }
    Some(pieces)
}

/// Compare one piece of type at a time. Return where the match ends in the text.
fn match_end(row: &[Piece], pattern: &[Piece]) -> Option<usize> {
    let row = row.get(..pattern.len())?;
    let same = row
        .iter()
        .zip(pattern)
        .all(|(actual, wanted)| wanted.letter == '?' || actual.letter == wanted.letter);
    if same { Some(row.last()?.end) } else { None }
}

fn highlights(text: &str, pattern: &[Piece]) -> Value {
    let Some(row) = read(text, false) else {
        return json!("damaged");
    };
    let mut spans = Vec::new();
    for (index, piece) in row.iter().enumerate() {
        if let Some(end) = match_end(&row[index..], pattern) {
            spans.push([piece.start, end]);
        }
    }
    json!(spans)
}

/// Validate the reading first, then report each strip independently.
fn solve(search: &Search) -> Value {
    let Some(pattern) = read(&search.reading, true) else {
        return json!("invalid");
    };
    if pattern.is_empty() {
        return json!("empty");
    }
    search
        .strips
        .iter()
        .map(|text| highlights(text, &pattern))
        .collect()
}

fn main() {
    let search = serde_json::from_reader(io::stdin()).expect("a search as JSON");
    println!("{}", solve(&search));
}
