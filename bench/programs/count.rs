#[cfg(tree)]
use std::collections::BTreeMap as Map;
#[cfg(not(tree))]
use std::collections::HashMap as Map;

fn main() {
    let mut counts = Map::<i32, i32>::new();
    let mut k = 0;
    for _ in 0..1_000_000 {
        k = (k * 241 + 101) % 120_000;
        #[cfg(two)]
        counts.insert(k, counts.get(&k).copied().unwrap_or(0) + 1);
        #[cfg(not(two))]
        {
            *counts.entry(k).or_default() += 1;
        }
    }
    let check: i32 = counts.iter().map(|(key, n)| key % 97 * n).sum();
    println!("{} {}", counts.len(), check);
}
