//! A tree slot is also the offset, in elements, into the array of values.
//! Only the tree decides when to reuse a slot and when to charge for growth.
use super::super::layout::Kind;
use super::{Pool, Runtime, array::Array, element, release, retain};
use crate::interp::MapSlots;
use std::cell::Cell;
use std::cmp::Ordering;
use std::ptr::null_mut;

pub(super) struct Index {
    pub(super) slots: MapSlots,
    text: bool,
}

impl Index {
    pub(super) fn release_keys(&self, rt: &mut Runtime) {
        if self.text {
            let mut slot = self.slots.next(None);
            while let Some(at) = slot {
                release(rt, *self.slots.key(at));
                slot = self.slots.next(slot);
            }
        }
    }
}

fn compare(pool: &Pool, text: bool) -> impl Fn(&usize, &usize) -> Result<Ordering, ()> {
    move |&a, &b| {
        if text {
            let (a, b) = (pool.get(a), pool.get(b));
            Ok(a.len().cmp(&b.len()).then_with(|| a.cmp(b)))
        } else {
            Ok((a as i32).cmp(&(b as i32)))
        }
    }
}

pub extern "C" fn empty_map(rt: &mut Runtime, key: usize, layout: usize) -> usize {
    let held = rt.layouts[key].bytes + rt.layouts[layout].bytes;
    let index = Index {
        slots: MapSlots::new(held, rt.remaining.clone()),
        text: key == Kind::Text as usize,
    };
    rt.buffer(Array {
        items: Vec::new(),
        layout,
        index: Some(Box::new(index)),
    })
}

pub extern "C" fn insert(rt: &mut Runtime, handle: usize, key: usize) -> *mut usize {
    let array = &mut rt.arrays[handle - 1];
    let index = array.index.as_mut().unwrap();
    let Ok((slot, old)) = index
        .slots
        .insert_by(key, (), compare(&rt.pool, index.text), || ())
    else {
        return null_mut();
    };
    let width = rt.layouts[array.layout].words.len();
    let start = slot as usize * width;
    // Even if the value allocation fails, cleanup visits the new key.
    if old.is_none() && index.text {
        retain(rt, key);
    }
    let items = &mut rt.arrays[handle - 1].items;
    if start == items.len() {
        if items.try_reserve(width).is_err() {
            return null_mut();
        }
        items.resize(start + width, Cell::new(0));
    }
    items[start].as_ptr()
}

fn find(rt: &Runtime, handle: usize, key: usize) -> Option<u32> {
    let index = rt.arrays[handle - 1].index.as_ref().unwrap();
    index
        .slots
        .find_by(&key, compare(&rt.pool, index.text))
        .unwrap()
}

pub extern "C" fn has(rt: &Runtime, handle: usize, key: usize) -> usize {
    find(rt, handle, key).is_some().into()
}

pub extern "C" fn index(
    rt: &Runtime,
    handle: usize,
    key: usize,
    dst: &mut std::mem::MaybeUninit<usize>,
) -> usize {
    let Some(at) = find(rt, handle, key) else {
        return 0;
    };
    dst.write(at as usize);
    1
}

pub extern "C" fn get(rt: &Runtime, handle: usize, key: usize) -> *mut usize {
    find(rt, handle, key).map_or(null_mut(), |at| element(rt, handle, at as usize))
}

// The following transfer clears every owner before this slot can be reused.
pub extern "C" fn remove(rt: &mut Runtime, handle: usize, key: usize) -> *mut usize {
    let index = rt.arrays[handle - 1].index.as_mut().unwrap();
    let removed = index
        .slots
        .remove_by(&key, compare(&rt.pool, index.text), (0, ()))
        .unwrap();
    let Some((at, stored, ())) = removed else {
        return null_mut();
    };
    if index.text {
        release(rt, stored);
    }
    element(rt, handle, at as usize)
}

pub extern "C" fn next(rt: &Runtime, handle: usize, at: usize) -> usize {
    let index = rt.arrays[handle - 1].index.as_ref().unwrap();
    let previous = (at as u32 != u32::MAX).then_some(at as u32);
    index.slots.next(previous).unwrap_or(u32::MAX) as usize
}

pub extern "C" fn key(rt: &Runtime, handle: usize, at: usize) -> usize {
    let index = rt.arrays[handle - 1].index.as_ref().unwrap();
    *index.slots.key(at as u32)
}
