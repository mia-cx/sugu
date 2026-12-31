//! Locate the printer's slips against the unchanged page proof.

use std::io;

use serde::Deserialize;
use serde_json::{Value, json};

/// Quote, left note, right note and replacement.
type Slip = (String, String, String, String);

#[derive(Deserialize)]
struct Bundle {
    page: String,
    slips: Vec<Slip>,
}

#[derive(Clone, Copy)]
struct Mark<'a> {
    start: usize,
    end: usize,
    text: &'a str,
}

impl Mark<'_> {
    fn overlaps(&self, other: &Mark) -> bool {
        self.start < other.end && other.start < self.end
    }
}

/// Count consecutive matching characters from the start.
fn matching(left: impl Iterator<Item = char>, right: impl Iterator<Item = char>) -> usize {
    left.zip(right).take_while(|(a, b)| a == b).count()
}

fn score(page: &str, mark: &Mark, left: &str, right: &str) -> (usize, usize) {
    let before = matching(page[..mark.start].chars().rev(), left.chars().rev());
    let after = matching(page[mark.end..].chars(), right.chars());
    (before + after, before.min(after))
}

fn matches<'a>(page: &str, quote: &str, text: &'a str) -> Vec<Mark<'a>> {
    (0..page.len())
        .filter(|&start| page[start..].starts_with(quote))
        .map(|start| Mark {
            start,
            end: start + quote.len(),
            text,
        })
        .collect()
}

fn locate<'a>(page: &str, slip: &'a Slip, accepted: &[Mark]) -> Result<Mark<'a>, &'static str> {
    let (quote, left, right, text) = slip;
    if quote.is_empty() {
        return Err("blank");
    }
    let candidates = matches(page, quote, text);
    if candidates.is_empty() {
        return Err("absent");
    }
    let ranked: Vec<_> = candidates
        .into_iter()
        .filter(|mark| !accepted.iter().any(|old| mark.overlaps(old)))
        .map(|mark| (score(page, &mark, left, right), mark))
        .collect();
    let Some(best) = ranked.iter().map(|&(rank, _)| rank).max() else {
        return Err("taken");
    };
    let mut winners = ranked.into_iter().filter(|&(rank, _)| rank == best);
    match (winners.next(), winners.next()) {
        (Some((_, mark)), None) => Ok(mark),
        _ => Err("tie"),
    }
}

/// Apply non-overlapping edits from left to right.
fn print_page(page: &str, accepted: &[Mark]) -> String {
    let mut marks = accepted.to_vec();
    marks.sort_by_key(|mark| mark.start);
    let mut cursor = 0;
    let mut printed = String::new();
    for mark in marks {
        printed.push_str(&page[cursor..mark.start]);
        printed.push_str(mark.text);
        cursor = mark.end;
    }
    printed.push_str(&page[cursor..]);
    printed
}

/// Return the revised proof and one finding per slip.
fn solve(bundle: &Bundle) -> Value {
    let page = &bundle.page;
    let mut accepted = Vec::new();
    let mut findings = Vec::new();
    for slip in &bundle.slips {
        match locate(page, slip, &accepted) {
            Ok(mark) => {
                findings.push(json!(mark.start + 1));
                accepted.push(mark);
            }
            Err(reason) => findings.push(json!(reason)),
        }
    }
    json!({"page": print_page(page, &accepted), "results": findings})
}

fn main() {
    let bundle = serde_json::from_reader(io::stdin()).expect("a bundle as JSON");
    println!("{}", solve(&bundle));
}
