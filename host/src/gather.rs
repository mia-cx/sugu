//! Smaller ways to do what the standard library does, for the size of the compiler.
use std::cmp::Ordering;

pub(crate) trait Gather: Iterator + Sized {
    /// Like `collect` into a map or a set. That sorts everything first, and brings 7 KB of
    /// sorting code for each type. This inserts one after the other.
    fn gather<All: Default + Extend<Self::Item>>(self) -> All {
        let mut all = All::default();
        all.extend(self);
        all
    }
}

impl<I: Iterator> Gather for I {}

/// Like `sort_by` of a vector. The code that sorts exists once, for the positions of the items.
pub(crate) fn sort_by<T>(items: &mut Vec<T>, compare: &dyn Fn(&T, &T) -> Ordering) {
    let mut order: Vec<usize> = (0..items.len()).collect();
    positions(&mut order, &|a, b| compare(&items[a], &items[b]));
    let mut old: Vec<Option<T>> = std::mem::take(items).into_iter().map(Some).collect();
    items.extend(order.into_iter().filter_map(|at| old[at].take()));
}

pub(crate) fn positions(order: &mut [usize], compare: &dyn Fn(usize, usize) -> Ordering) {
    order.sort_by(|a, b| compare(*a, *b));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_items_keep_their_order_and_a_later_entry_replaces_an_earlier_one() {
        let mut items: Vec<_> = (0..200).map(|i| (i * 7 % 5, i)).collect();
        let mut expected = items.clone();
        expected.sort_by_key(|(key, _)| *key);
        sort_by(&mut items, &|a, b| a.0.cmp(&b.0));
        assert_eq!(items, expected);

        let pairs = [("b", 1), ("a", 2), ("b", 3)];
        let gathered: std::collections::BTreeMap<_, _> = pairs.into_iter().gather();
        assert_eq!(gathered, pairs.into_iter().collect());
    }
}
