//! Score a recorded race, including trial rounds that never took place.

mod course;

use std::collections::HashSet;
use std::io;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use course::{Award, Course};

const STROKES: std::ops::RangeInclusive<i64> = 1..=4;
const REST: i64 = 0;

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Action {
    Try,
    Row,
}

#[derive(Deserialize)]
struct Sheet {
    crews: usize,
    currents: Vec<(i64, i64)>,
    bells: Vec<(i64, i64)>,
    events: Vec<(Action, Vec<i64>)>,
}

#[derive(Default)]
struct Crew {
    position: i64,
    coins: i64,
    spent: HashSet<i64>,
}

impl Crew {
    fn play(&mut self, stroke: i64, landing: i64) {
        self.position = landing;
        if stroke == REST {
            self.spent.clear();
        } else {
            self.spent.insert(stroke);
        }
    }

    fn hand(&self) -> Vec<i64> {
        STROKES
            .filter(|stroke| !self.spent.contains(stroke))
            .collect()
    }

    fn standing(&self) -> (i64, i64) {
        (self.coins, self.position)
    }
}

#[derive(Serialize)]
struct Round {
    #[serde(rename = "land")]
    landings: Vec<i64>,
    #[serde(rename = "bells")]
    awards: Vec<Award>,
}

struct Race {
    crews: Vec<Crew>,
    course: Course,
    finish: i64,
    marker: usize,
    over: bool,
}

impl Race {
    fn new(sheet: &Sheet) -> Self {
        let &(finish, _) = sheet.bells.last().expect("at least one bell");
        Self {
            crews: (0..sheet.crews).map(|_| Crew::default()).collect(),
            course: Course {
                currents: sheet.currents.iter().copied().collect(),
                bells: sheet.bells.clone(),
            },
            finish,
            marker: 0,
            over: false,
        }
    }

    /// Check the entire play before any crew spends a card.
    fn check(&self, strokes: &[i64]) -> Result<(), &'static str> {
        if self.over {
            return Err("over");
        }
        if strokes.len() != self.crews.len() {
            return Err("crew");
        }
        if strokes
            .iter()
            .any(|stroke| *stroke != REST && !STROKES.contains(stroke))
        {
            return Err("card");
        }
        if self
            .crews
            .iter()
            .zip(strokes)
            .any(|(crew, stroke)| crew.spent.contains(stroke))
        {
            return Err("spent");
        }
        Ok(())
    }

    /// Trials and scored rounds get exactly the same calculation.
    fn plan(&self, strokes: &[i64]) -> Round {
        let starts: Vec<i64> = self.crews.iter().map(|crew| crew.position).collect();
        let landings = self.course.advance(&starts, strokes);
        let awards = self.course.awards(&landings, self.marker);
        Round { landings, awards }
    }

    /// Only a successful row changes the table.
    fn commit(&mut self, strokes: &[i64], round: &Round) {
        for (seat, crew) in self.crews.iter_mut().enumerate() {
            crew.play(strokes[seat], round.landings[seat]);
            crew.coins += round
                .awards
                .iter()
                .map(|(_, shares)| shares[seat])
                .sum::<i64>();
        }
        self.course.remove(&round.awards);
        self.marker = (self.marker + 1) % self.crews.len();
        self.over = round.landings.iter().any(|&square| square >= self.finish);
    }

    fn event(&mut self, action: Action, strokes: &[i64]) -> Value {
        if let Err(problem) = self.check(strokes) {
            return json!(problem);
        }
        let round = self.plan(strokes);
        if action == Action::Row {
            self.commit(strokes, &round);
        }
        json!(round)
    }

    /// Award joint wins when both coins and final position agree.
    fn winners(&self) -> Vec<usize> {
        if !self.over {
            return Vec::new();
        }
        let best = self.crews.iter().map(Crew::standing).max();
        (1..)
            .zip(&self.crews)
            .filter(|(_, crew)| Some(crew.standing()) == best)
            .map(|(seat, _)| seat)
            .collect()
    }
}

/// Replay the event sheet and return the final state of the race.
fn solve(sheet: &Sheet) -> Value {
    let mut race = Race::new(sheet);
    let results: Vec<Value> = sheet
        .events
        .iter()
        .map(|(action, strokes)| race.event(*action, strokes))
        .collect();
    let crews: Vec<_> = race
        .crews
        .iter()
        .map(|crew| (crew.position, crew.coins, crew.hand()))
        .collect();
    json!({
        "results": results,
        "crews": crews,
        "marker": race.marker + 1,
        "winners": race.winners(),
    })
}

fn main() {
    let sheet = serde_json::from_reader(io::stdin()).expect("a race sheet as JSON");
    println!("{}", solve(&sheet));
}
