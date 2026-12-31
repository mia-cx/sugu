//! The weekly report on stalls without staff.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};
use std::io;

use serde::{Deserialize, Serialize};

/// Stall, day, item, how many were put out, how many were left, and the price of one.
type Sheet = (String, u8, String, i64, i64, i64);
/// Stall, day and pence.
type Tin = (String, u8, i64);
/// Stall, day and item.
type Query<'a> = (&'a str, u8, &'a str);

#[derive(Deserialize)]
struct Week {
    sheets: Vec<Sheet>,
    tins: Vec<Tin>,
}

struct Batch<'a> {
    item: &'a str,
    count: i64,
    price: i64,
}

type Batches<'a> = HashMap<(&'a str, u8), Vec<Batch<'a>>>;

#[derive(Serialize)]
struct Stall<'a> {
    stall: &'a str,
    sold: BTreeMap<&'a str, i64>,
    owed: i64,
    taken: i64,
    short: i64,
    worst: Option<u8>,
}

#[derive(Serialize)]
struct Report<'a> {
    stalls: Vec<Stall<'a>>,
    queries: Vec<Query<'a>>,
}

/// Sort the batches by stall and day, and set aside the lines that can't be right.
fn read_sheets(lines: &[Sheet]) -> (Batches<'_>, Vec<Query<'_>>) {
    let mut batches = Batches::new();
    let mut queries = Vec::new();
    for (stall, day, item, put_out, left, price) in lines {
        if left > put_out {
            queries.push((stall.as_str(), *day, item.as_str()));
        } else {
            batches.entry((stall, *day)).or_default().push(Batch {
                item,
                count: put_out - left,
                price: *price,
            });
        }
    }
    (batches, queries)
}

fn report_stall<'a>(name: &'a str, tins: &[(u8, i64)], batches: &Batches<'a>) -> Stall<'a> {
    let mut sold = BTreeMap::new();
    let mut short_on = BTreeMap::new();
    let mut owed = 0;
    let mut taken = 0;
    for &(day, pence) in tins {
        let short = short_on.entry(day).or_insert(0);
        for batch in batches.get(&(name, day)).into_iter().flatten() {
            *sold.entry(batch.item).or_insert(0) += batch.count;
            owed += batch.count * batch.price;
            *short += batch.count * batch.price;
        }
        taken += pence;
        *short -= pence;
    }
    let worst = short_on
        .into_iter()
        .filter(|&(_, short)| short > 0)
        .max_by_key(|&(day, short)| (short, Reverse(day)))
        .map(|(day, _)| day);
    Stall {
        stall: name,
        sold,
        owed,
        taken,
        short: owed - taken,
        worst,
    }
}

fn solve(week: &Week) -> Report<'_> {
    let (batches, queries) = read_sheets(&week.sheets);
    let mut tins: BTreeMap<&str, Vec<(u8, i64)>> = week
        .sheets
        .iter()
        .map(|(stall, ..)| (stall.as_str(), Vec::new()))
        .collect();
    for (stall, day, pence) in &week.tins {
        tins.entry(stall).or_default().push((*day, *pence));
    }
    let stalls = tins
        .iter()
        .map(|(name, tins)| report_stall(name, tins, &batches))
        .collect();
    Report { stalls, queries }
}

fn main() {
    let week = serde_json::from_reader(io::stdin()).expect("a week as JSON");
    let report = serde_json::to_string(&solve(&week)).expect("a report as JSON");
    println!("{report}");
}
