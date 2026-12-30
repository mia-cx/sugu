//! A map is a balanced tree over one buffer of entries, which are also linked in the
//! order they were added. A removed entry's place is used again by the next new key.
//!
//! The tree is an AVL tree: the two sides of an entry differ by at most one in height.
//! So even keys chosen to be slow stay within the comparisons that the language promises.
use std::cell::Cell;
use std::cmp::Ordering;
use std::rc::Rc;

use super::{Trap, Value, panic, spend, text};
use crate::diag::Span;
use crate::ir::PANIC_MEMORY;

const NONE: u32 = u32::MAX;
/// An AVL tree of 2^31 entries is at most this high.
const HIGHEST: usize = 45;

#[derive(PartialEq, Eq)]
pub struct Map {
    entries: Vec<Entry>,
    len: usize,
    root: u32,
    /// The oldest and newest entry.
    ends: [u32; 2],
    /// The first unused place. The others follow through `later`.
    free: u32,
    remaining: Rc<Cell<usize>>,
    entry_bytes: usize,
}

#[derive(PartialEq, Eq)]
struct Entry {
    key: Value,
    value: Value,
    /// The entries below this one, with smaller and with larger keys.
    below: [u32; 2],
    height: u8,
    earlier: u32,
    later: u32,
}

/// The entries from the root down to a key, each with the side that leads on.
struct Path {
    steps: [(u32, usize); HIGHEST],
    len: usize,
}

impl Path {
    fn push(&mut self, entry: u32, side: usize) {
        self.steps[self.len] = (entry, side);
        self.len += 1;
    }
}

impl Clone for Map {
    fn clone(&self) -> Self {
        unreachable!("a map has only one owner")
    }
}

impl Drop for Map {
    fn drop(&mut self) {
        self.remaining
            .set(self.remaining.get() + self.entries.capacity() * self.entry_bytes);
    }
}

/// Each comparison costs one unit. Texts of the same length also cost one per started
/// 64 bytes, and other texts are told apart by their lengths alone.
fn compare(a: &Value, b: &Value, fuel: &mut Option<u64>) -> Result<Ordering, Trap> {
    spend(fuel, 1)?;
    match (a, b) {
        (Value::Int(a), Value::Int(b)) => Ok(a.cmp(b)),
        (Value::Str(a), Value::Str(b)) => {
            if a.len() == b.len() {
                text::charge(fuel, a.len())?;
            }
            Ok(a.len().cmp(&b.len()).then_with(|| a.cmp(b)))
        }
        _ => unreachable!("validated keys"),
    }
}

impl Map {
    /// `held` is the memory that a key and its value take.
    pub fn new(held: usize, remaining: Rc<Cell<usize>>) -> Self {
        Self {
            entries: Vec::new(),
            len: 0,
            root: NONE,
            ends: [NONE; 2],
            free: NONE,
            remaining,
            entry_bytes: size_of::<Entry>() - 2 * size_of::<Value>() + held,
        }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    /// The place of a key. It stays the same until the entry is removed.
    pub fn find(&self, key: &Value, fuel: &mut Option<u64>) -> Result<Option<u32>, Trap> {
        let mut at = self.root;
        while at != NONE {
            let entry = &self.entries[at as usize];
            match compare(key, &entry.key, fuel)? {
                Ordering::Equal => return Ok(Some(at)),
                order => at = entry.below[usize::from(order == Ordering::Greater)],
            }
        }
        Ok(None)
    }

    pub fn key(&self, at: u32) -> &Value {
        &self.entries[at as usize].key
    }

    pub fn value(&self, at: u32) -> &Value {
        &self.entries[at as usize].value
    }

    pub fn value_mut(&mut self, at: u32) -> &mut Value {
        &mut self.entries[at as usize].value
    }

    /// The oldest entry, or the one added after `at`.
    pub fn next(&self, at: Option<u32>) -> Option<u32> {
        let next = at.map_or(self.ends[0], |at| self.entries[at as usize].later);
        (next != NONE).then_some(next)
    }

    /// Adds an entry, or replaces the value of one and returns the old value.
    pub fn insert(
        &mut self,
        key: Value,
        value: Value,
        fuel: &mut Option<u64>,
        span: Span,
    ) -> Result<Option<Value>, Trap> {
        let (path, found) = self.walk(&key, fuel)?;
        if found != NONE {
            return Ok(Some(std::mem::replace(self.value_mut(found), value)));
        }
        let entry = Entry {
            key,
            value,
            below: [NONE; 2],
            height: 1,
            earlier: self.ends[1],
            later: NONE,
        };
        let at = self.free;
        let at = if at != NONE {
            self.free = self.entries[at as usize].later;
            self.entries[at as usize] = entry;
            at
        } else {
            self.reserve(span)?;
            self.entries.push(entry);
            self.entries.len() as u32 - 1
        };
        match self.ends[1] {
            NONE => self.ends[0] = at,
            newest => self.entries[newest as usize].later = at,
        }
        self.ends[1] = at;
        self.len += 1;
        self.balance(path, at);
        Ok(None)
    }

    /// Takes an entry out and returns its value.
    pub fn remove(&mut self, key: &Value, fuel: &mut Option<u64>) -> Result<Option<Value>, Trap> {
        let (mut path, at) = self.walk(key, fuel)?;
        if at == NONE {
            return Ok(None);
        }
        let below = self.entries[at as usize].below;
        let top = if below[0] == NONE || below[1] == NONE {
            // At most one entry below, which moves up.
            below[usize::from(below[0] == NONE)]
        } else {
            // The entry with the next larger key takes the place.
            let place = path.len;
            path.push(at, 1);
            let mut next = below[1];
            while self.entries[next as usize].below[0] != NONE {
                path.push(next, 0);
                next = self.entries[next as usize].below[0];
            }
            path.steps[place].0 = next;
            let top = self.entries[next as usize].below[1];
            self.entries[next as usize].below = below;
            top
        };
        self.balance(path, top);

        let Entry { earlier, later, .. } = self.entries[at as usize];
        match earlier {
            NONE => self.ends[0] = later,
            earlier => self.entries[earlier as usize].later = later,
        }
        match later {
            NONE => self.ends[1] = earlier,
            later => self.entries[later as usize].earlier = earlier,
        }
        self.len -= 1;
        let entry = &mut self.entries[at as usize];
        entry.later = std::mem::replace(&mut self.free, at);
        // The key gives its memory back now, and not when the place is used again.
        entry.key = Value::Moved;
        Ok(Some(std::mem::replace(&mut entry.value, Value::Moved)))
    }

    /// The way to a key, and its place or `NONE`.
    fn walk(&self, key: &Value, fuel: &mut Option<u64>) -> Result<(Path, u32), Trap> {
        let mut path = Path {
            steps: [(NONE, 0); HIGHEST],
            len: 0,
        };
        let mut at = self.root;
        while at != NONE {
            let entry = &self.entries[at as usize];
            let side = match compare(key, &entry.key, fuel)? {
                Ordering::Equal => break,
                order => usize::from(order == Ordering::Greater),
            };
            path.push(at, side);
            at = entry.below[side];
        }
        Ok((path, at))
    }

    fn reserve(&mut self, span: Span) -> Result<(), Trap> {
        let cap = self.entries.capacity();
        if self.entries.len() < cap {
            return Ok(());
        }
        let failed = || panic(PANIC_MEMORY, span);
        let next = (cap * 2).clamp(1, i32::MAX as usize);
        if cap >= next || next - cap > self.remaining.get() / self.entry_bytes {
            return Err(failed());
        }
        self.entries
            .try_reserve_exact(next - cap)
            .map_err(|_| failed())?;
        self.remaining
            .set(self.remaining.get() - (self.entries.capacity() - cap) * self.entry_bytes);
        Ok(())
    }

    fn height(&self, at: u32) -> u8 {
        match at {
            NONE => 0,
            at => self.entries[at as usize].height,
        }
    }

    /// Hangs `top` at the end of the path, then evens out every entry on the way up.
    fn balance(&mut self, path: Path, mut top: u32) {
        for &(at, side) in path.steps[..path.len].iter().rev() {
            self.entries[at as usize].below[side] = top;
            top = self.even(at);
        }
        self.root = top;
    }

    /// Returns the entry that now stands where `at` did.
    fn even(&mut self, at: u32) -> u32 {
        let below = self.entries[at as usize].below;
        let heights = below.map(|at| self.height(at));
        if heights[0].abs_diff(heights[1]) <= 1 {
            self.measure(at);
            return at;
        }
        let high = usize::from(heights[1] > heights[0]);
        let inner = self.entries[below[high] as usize].below;
        if self.height(inner[1 - high]) > self.height(inner[high]) {
            self.entries[at as usize].below[high] = self.rotate(below[high], 1 - high);
        }
        self.rotate(at, high)
    }

    /// Lifts the entry on this side of `at` above it.
    fn rotate(&mut self, at: u32, side: usize) -> u32 {
        let up = self.entries[at as usize].below[side];
        self.entries[at as usize].below[side] = self.entries[up as usize].below[1 - side];
        self.entries[up as usize].below[1 - side] = at;
        self.measure(at);
        self.measure(up);
        up
    }

    fn measure(&mut self, at: u32) {
        let [a, b] = self.entries[at as usize].below;
        self.entries[at as usize].height = self.height(a).max(self.height(b)) + 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPAN: Span = Span { line: 1, col: 1 };

    fn empty(limit: usize) -> (Map, Rc<Cell<usize>>) {
        let remaining = Rc::new(Cell::new(limit));
        let map = Map::new(2 * size_of::<Value>(), remaining.clone());
        (map, remaining)
    }

    fn ok<T>(result: Result<T, Trap>) -> T {
        result.unwrap_or_else(|_| panic!("the operation stopped"))
    }

    /// What an operation costs, and what it returns.
    fn cost<T>(run: impl FnOnce(&mut Option<u64>) -> Result<T, Trap>) -> (u64, T) {
        let mut fuel = Some(1 << 40);
        let result = ok(run(&mut fuel));
        ((1 << 40) - fuel.unwrap(), result)
    }

    fn number(value: &Value) -> i32 {
        let Value::Int(n) = value else {
            panic!("expected a number")
        };
        *n
    }

    fn listed(map: &Map) -> Vec<(i32, i32)> {
        std::iter::successors(map.next(None), |at| map.next(Some(*at)))
            .map(|at| (number(map.key(at)), number(map.value(at))))
            .collect()
    }

    /// The comparisons that docs/alpha.md allows for a map of this size.
    fn allowed(len: usize) -> u64 {
        2 * u64::from((len + 1).next_power_of_two().ilog2())
    }

    /// Whether every entry is in order, even and measured right.
    fn check(map: &Map, at: u32, between: (i64, i64)) -> u8 {
        if at == NONE {
            return 0;
        }
        let entry = &map.entries[at as usize];
        let key = i64::from(number(&entry.key));
        assert!(between.0 < key && key < between.1, "keys out of order");
        let left = check(map, entry.below[0], (between.0, key));
        let right = check(map, entry.below[1], (key, between.1));
        assert!(left.abs_diff(right) <= 1, "one side is too high");
        assert_eq!(entry.height, left.max(right) + 1);
        entry.height
    }

    #[test]
    fn a_map_agrees_with_a_plain_list() {
        // A small generator, so a failure repeats.
        let mut state = 1u64;
        let mut random = |below: u64| {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((state >> 33) % below) as i32
        };
        for keys in [4, 40, 400] {
            let (mut map, remaining) = empty(1 << 20);
            let mut list: Vec<(i32, i32)> = Vec::new();
            let mut most = 0;
            for round in 0..4000 {
                let key = random(keys);
                let place = list.iter().position(|(other, _)| *other == key);
                let bound = allowed(list.len());
                let used = match random(5) {
                    0 | 1 => {
                        let (used, old) =
                            cost(|fuel| map.insert(Value::Int(key), Value::Int(round), fuel, SPAN));
                        assert_eq!(old.as_ref().map(number), place.map(|at| list[at].1));
                        match place {
                            Some(at) => list[at].1 = round,
                            None => list.push((key, round)),
                        }
                        used
                    }
                    2 | 3 => {
                        let (used, old) = cost(|fuel| map.remove(&Value::Int(key), fuel));
                        let expected = place.map(|at| list.remove(at).1);
                        assert_eq!(old.as_ref().map(number), expected);
                        used
                    }
                    _ => {
                        let (used, at) = cost(|fuel| map.find(&Value::Int(key), fuel));
                        let found = at.map(|at| number(map.value(at)));
                        assert_eq!(found, place.map(|at| list[at].1));
                        used
                    }
                };
                assert!(used <= bound, "{used} comparisons, {bound} allowed");
                assert_eq!(map.len(), list.len());
                assert_eq!(listed(&map), list);
                check(&map, map.root, (i64::MIN, i64::MAX));
                most = most.max(list.len());
                assert!(map.entries.len() <= most, "removed places are used again");
            }
            drop(map);
            assert_eq!(remaining.get(), 1 << 20, "all memory comes back");
        }
    }

    #[test]
    fn sorted_keys_stay_within_the_promised_comparisons() {
        let up: Vec<i32> = (0..20_000).collect();
        let down = up.iter().rev().copied().collect();
        for keys in [up, down] {
            let (mut map, _) = empty(usize::MAX);
            for (len, key) in keys.iter().enumerate() {
                let (used, _) =
                    cost(|fuel| map.insert(Value::Int(*key), Value::Bool(true), fuel, SPAN));
                assert!(used <= allowed(len), "{used} comparisons for {len} keys");
            }
            for (gone, key) in keys.iter().enumerate() {
                let (used, _) = cost(|fuel| map.remove(&Value::Int(*key), fuel));
                assert!(used <= allowed(keys.len() - gone));
            }
            assert_eq!(map.root, NONE);
        }
    }

    #[test]
    fn long_keys_cost_more_only_when_their_lengths_match() {
        let key = |n: usize, len: usize| Value::Str(format!("{n:0>len$}").into());
        let (mut map, _) = empty(1 << 20);
        for n in 0..7 {
            ok(map.insert(key(n, 100), Value::Int(1), &mut None, SPAN));
        }
        let most = (0..7).map(|n| cost(|fuel| map.find(&key(n, 100), fuel)).0);
        // Three levels, each with one comparison and two times 64 bytes.
        assert_eq!(most.max(), Some(9));
        assert_eq!(cost(|fuel| map.find(&key(0, 90), fuel)).0, 3);
    }

    #[test]
    fn a_map_stops_at_the_memory_limit_and_stays_whole() {
        let (mut map, _) = empty(1000);
        let filled = (0..).find(|n| {
            map.insert(Value::Int(*n), Value::Int(*n), &mut None, SPAN)
                .is_err()
        });
        let filled = filled.unwrap();
        assert!(filled > 1);
        assert_eq!(
            listed(&map),
            (0..filled).map(|n| (n, n)).collect::<Vec<_>>()
        );
    }

    #[test]
    fn running_out_of_fuel_changes_nothing() {
        let (mut map, _) = empty(1 << 20);
        for n in 0..7 {
            ok(map.insert(Value::Int(n), Value::Int(n), &mut None, SPAN));
        }
        let before = listed(&map);
        assert!(
            map.insert(Value::Int(9), Value::Int(9), &mut Some(2), SPAN)
                .is_err()
        );
        assert!(map.remove(&Value::Int(0), &mut Some(2)).is_err());
        assert_eq!(listed(&map), before);
    }
}
