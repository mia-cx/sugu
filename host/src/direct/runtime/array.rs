//! A list has one owner. Its buffer stays put during an element borrow,
//! even when the table of list handles grows in another call.
use super::super::layout::{Kind, Layout};
use super::{Runtime, release, retain};
use std::cell::Cell;

#[derive(Default)]
pub(super) struct Array {
    items: Vec<Cell<usize>>,
    layout: usize,
}

impl Array {
    // Both push and copy reserve only when the buffer is full.
    fn grow(&mut self, layout: &Layout, remaining: &mut usize, additional: usize) -> bool {
        if additional > *remaining / layout.bytes
            || self
                .items
                .try_reserve_exact(additional * layout.words.len())
                .is_err()
        {
            return false;
        }
        *remaining -= additional * layout.bytes;
        true
    }
}

impl Runtime<'_> {
    fn list(&mut self, array: Array) -> usize {
        if let Some(handle) = self.free_arrays.pop() {
            self.arrays[handle - 1] = array;
            handle
        } else {
            self.arrays.push(array);
            self.arrays.len()
        }
    }
}

pub extern "C" fn empty(rt: &mut Runtime, layout: usize) -> usize {
    rt.list(Array {
        items: Vec::new(),
        layout,
    })
}

pub extern "C" fn move_list(rt: &mut Runtime, slot: &mut usize, next: usize) {
    drop_list(rt, std::mem::replace(slot, next));
}

fn drop_list(rt: &mut Runtime, old: usize) {
    if old == 0 {
        return;
    }
    let array = std::mem::take(&mut rt.arrays[old - 1]);
    let layout = &rt.layouts[array.layout];
    let width = layout.words.len();
    rt.remaining += array.items.capacity() / width * layout.bytes;
    for i in 0..width {
        let kind = rt.layouts[array.layout].words[i];
        if kind == Kind::Word {
            continue;
        }
        for item in array.items.iter().skip(i).step_by(width) {
            if kind == Kind::Text {
                release(rt, item.get());
            } else {
                drop_list(rt, item.get());
            }
        }
    }
    rt.free_arrays.push(old);
}

pub extern "C" fn length(rt: &Runtime, handle: usize) -> usize {
    let array = &rt.arrays[handle - 1];
    array.items.len() / rt.layouts[array.layout].words.len()
}

// Reserve before transferring any owner. A failed push leaves the
// source in its original slot for the caller's cleanup block.
pub extern "C" fn push(rt: &mut Runtime, handle: usize) -> *mut usize {
    let array = &mut rt.arrays[handle - 1];
    let layout = &rt.layouts[array.layout];
    let width = layout.words.len();
    let start = array.items.len();
    if start == array.items.capacity()
        && !array.grow(layout, &mut rt.remaining, (start / width).max(1))
    {
        return std::ptr::null_mut();
    }
    array.items.resize(start + width, Cell::new(0));
    array.items[start].as_ptr()
}

pub extern "C" fn copy_list(rt: &mut Runtime, handle: usize) -> usize {
    let array = &rt.arrays[handle - 1];
    let layout = &rt.layouts[array.layout];
    let width = layout.words.len();
    let mut copy = Array {
        items: Vec::new(),
        layout: array.layout,
    };
    if !copy.grow(layout, &mut rt.remaining, array.items.len() / width) {
        return 0;
    }
    copy.items.extend_from_slice(&array.items);
    for i in 0..width {
        if rt.layouts[copy.layout].words[i] == Kind::Text {
            for item in copy.items.iter().skip(i).step_by(width) {
                retain(rt, item.get());
            }
        }
    }
    rt.list(copy)
}

pub extern "C" fn element(rt: &Runtime, handle: usize, index: usize) -> *mut usize {
    let array = &rt.arrays[handle - 1];
    let width = rt.layouts[array.layout].words.len();
    array
        .items
        .chunks_exact(width)
        .nth(index)
        .map_or(std::ptr::null_mut(), |item| item[0].as_ptr())
}

// The checked element has already been moved into the destination.
pub extern "C" fn erase(rt: &mut Runtime, handle: usize, index: usize) {
    let array = &mut rt.arrays[handle - 1];
    let width = rt.layouts[array.layout].words.len();
    let start = index * width;
    array.items.drain(start..start + width);
}

pub extern "C" fn join(rt: &mut Runtime, handle: usize, separator: usize) -> usize {
    let items = &rt.arrays[handle - 1].items;
    let separator = rt.pool.get(separator);
    let separators = separator.len().checked_mul(items.len().saturating_sub(1));
    let size = separators.and_then(|start| {
        items.iter().try_fold(start, |n, item| {
            n.checked_add(rt.pool.get(item.get()).len())
        })
    });
    let Some(mut out) = size.and_then(|n| rt.allocate(n)) else {
        return 0;
    };
    for (i, item) in items.iter().enumerate() {
        if i != 0 {
            out.push_str(separator);
        }
        out.push_str(rt.pool.get(item.get()));
    }
    rt.install(out)
}
