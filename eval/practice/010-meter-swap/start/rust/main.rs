//! Water bills for the allotments.

use std::io;

use serde::Deserialize;
use serde_json::{Value, json};

/// The day and what the meter showed.
type Reading = (i64, i64);

#[derive(Deserialize)]
struct Plot {
    plot: String,
    digits: u32,
    readings: Vec<Value>,
}

#[derive(Deserialize)]
struct Request {
    price: i64,
    standing: i64,
    plots: Vec<Plot>,
}

fn round_half_up(amount: i64, unit: i64) -> i64 {
    (2 * amount + unit) / (2 * unit)
}

/// Add up the use between readings. A lower reading means the meter went round.
fn litres_used(readings: &[Reading], digits: u32) -> i64 {
    readings
        .windows(2)
        .map(|pair| (pair[1].1 - pair[0].1).rem_euclid(10_i64.pow(digits)))
        .sum()
}

fn bill(plot: &Plot, price: i64, standing: i64) -> Value {
    if plot.readings.len() < 2 {
        return json!({"plot": plot.plot, "problem": "not enough readings"});
    }
    let readings: Vec<Reading> = plot
        .readings
        .iter()
        .map(|entry| Reading::deserialize(entry).expect("a day and a reading"))
        .collect();
    let litres = litres_used(&readings, plot.digits);
    let days = readings[readings.len() - 1].0 - readings[0].0;
    json!({
        "plot": plot.plot,
        "litres": litres,
        "pence": round_half_up(litres * price, 1000) + days * standing,
    })
}

fn solve(request: &Request) -> Value {
    request
        .plots
        .iter()
        .map(|plot| bill(plot, request.price, request.standing))
        .collect()
}

fn main() {
    let request = serde_json::from_reader(io::stdin()).expect("a request as JSON");
    println!("{}", solve(&request));
}
