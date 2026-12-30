use crate::ranking::{active, Label};

fn show(input: &[(&str, i32)]) {
    let labels: Vec<_> = input
        .iter()
        .map(|&(name, count)| Label { name: name.into(), count })
        .collect();
    let rows = active(&labels);
    println!("{}", rows.len());
    for row in rows {
        println!("{} {}", row.name, row.count);
    }
}

pub fn run() {
    show(&[("web", 3), ("docs", 12), ("old", 0), ("build", 1), ("api", 12), ("worker", 3)]);
    show(&[]);
    show(&[("tests", 2)]);
}
