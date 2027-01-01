//! Summarise the latest returns from the bird hides.

use std::collections::BTreeMap;
use std::io;

use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Card {
    hide: String,
    bird: String,
    revision: u32,
    count: i64,
}

#[derive(Deserialize)]
struct Survey {
    cards: Vec<Card>,
}

/// Keep the most recent usable card for each hide and species.
fn observations(cards: &[Card]) -> impl Iterator<Item = &Card> {
    let mut latest: BTreeMap<(&str, &str), &Card> = BTreeMap::new();
    for card in cards {
        if card.count < 0 {
            continue;
        }
        let kept = latest.entry((&card.hide, &card.bird)).or_insert(card);
        if card.revision >= kept.revision {
            *kept = card;
        }
    }
    latest.into_values()
}

/// Return each hide with its total and its number of species.
fn hide_report(cards: &[Card]) -> Vec<(&str, i64, usize)> {
    let mut totals: BTreeMap<&str, (i64, usize)> = BTreeMap::new();
    for card in observations(cards) {
        let (birds, species) = totals.entry(&card.hide).or_default();
        *birds += card.count;
        *species += usize::from(card.count > 0);
    }
    totals
        .into_iter()
        .map(|(hide, (birds, species))| (hide, birds, species))
        .collect()
}

/// Return each species with its highest count and the hides that had it.
fn bird_report(cards: &[Card]) -> Vec<(&str, i64, Vec<&str>)> {
    let mut sightings: BTreeMap<&str, Vec<&Card>> = BTreeMap::new();
    for card in observations(cards) {
        sightings.entry(&card.bird).or_default().push(card);
    }
    sightings
        .into_iter()
        .map(|(bird, records)| {
            let peak = records.iter().map(|card| card.count).max().unwrap_or(0);
            let mut tied: Vec<&str> = records
                .iter()
                .filter(|card| card.count == peak)
                .map(|card| card.hide.as_str())
                .collect();
            tied.sort();
            (bird, peak, tied)
        })
        .collect()
}

/// Make both reports from the same bundle of cards.
fn solve(survey: &Survey) -> Value {
    let cards = &survey.cards;
    let bad: Vec<usize> = (1..)
        .zip(cards)
        .filter(|(_, card)| card.count < -1)
        .map(|(position, _)| position)
        .collect();
    json!({
        "hides": hide_report(cards),
        "birds": bird_report(cards),
        "bad": bad,
    })
}

fn main() {
    let survey = serde_json::from_reader(io::stdin()).expect("a survey as JSON");
    println!("{}", solve(&survey));
}
