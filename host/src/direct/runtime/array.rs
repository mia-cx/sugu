//! Lists and map values use the same flat buffer. It stays put during
//! an element borrow, even if another call grows the handle table.
use super::super::layout::{Kind, Layout};
use super::{Runtime, map::Index, release, retain};
use std::cell::Cell;

#[derive(Default)]
pub(super) struct Array {
    pub(super) items: Vec<Cell<usize>>,
    pub(super) layout: usize,
    pub(super) index: Option<Box<Index>>,
}

impl Array {
    // Both push and copy reserve only when the buffer is full.
    fn grow(&mut self, layout: &Layout, remaining: &Cell<usize>, additional: usize) -> bool {
        if additional > remaining.get() / layout.bytes
            || self
                .items
                .try_reserve_exact(additional * layout.words.len())
                .is_err()
        {
            return false;
        }
        remaining.set(remaining.get() - additional * layout.bytes);
        true
    }
}

impl Runtime<'_> {
    /// Import a whole array with the same initial capacity charge as the interpreter.
    pub(in crate::direct) fn import(&mut self, values: Vec<i32>) -> Option<usize> {
        let mut array = Array {
            layout: Kind::Word as usize,
            ..Array::default()
        };
        if !array.grow(&self.layouts[array.layout], &self.remaining, values.len()) {
            return None;
        }
        array
            .items
            .extend(values.into_iter().map(|n| Cell::new(n as u32 as usize)));
        Some(self.buffer(array))
    }

    /// The caller has paid for every item and owns the returned handle.
    pub(in crate::direct) fn export(&mut self, handle: usize, transfer: bool) -> Option<Vec<i32>> {
        let items = &self.arrays[handle - 1].items;
        // A job still owns the packed result. A normal call returns it to Rust.
        if transfer && items.len() > self.remaining.get() / size_of::<i32>() {
            return None;
        }
        let values = items.iter().map(|x| x.get() as i32).collect();
        drop_buffer(self, handle);
        Some(values)
    }

    pub(super) fn buffer(&mut self, array: Array) -> usize {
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
    rt.buffer(Array {
        layout,
        ..Array::default()
    })
}

pub extern "C" fn move_buffer(rt: &mut Runtime, slot: &mut usize, next: usize) {
    drop_buffer(rt, std::mem::replace(slot, next));
}

fn drop_buffer(rt: &mut Runtime, old: usize) {
    if old == 0 {
        return;
    }
    let array = std::mem::take(&mut rt.arrays[old - 1]);
    let layout = &rt.layouts[array.layout];
    let width = layout.words.len();
    if let Some(index) = array.index {
        // The tree returns the charge for both keys and values.
        index.release_keys(rt);
    } else {
        rt.remaining
            .set(rt.remaining.get() + array.items.capacity() / width * layout.bytes);
    }
    for i in 0..width {
        let kind = rt.layouts[array.layout].words[i];
        if kind == Kind::Word {
            continue;
        }
        for item in array.items.iter().skip(i).step_by(width) {
            if kind == Kind::Text {
                release(rt, item.get());
            } else {
                drop_buffer(rt, item.get());
            }
        }
    }
    rt.free_arrays.push(old);
}

pub extern "C" fn length(rt: &Runtime, handle: usize) -> usize {
    let array = &rt.arrays[handle - 1];
    if let Some(index) = &array.index {
        return index.slots.len();
    }
    array.items.len() / rt.layouts[array.layout].words.len()
}

// Reserve before transferring any owner. A failed push leaves the
// source in its original slot for the caller's cleanup block.
pub extern "C" fn push(rt: &mut Runtime, handle: usize) -> *mut usize {
    let array = &mut rt.arrays[handle - 1];
    let layout = &rt.layouts[array.layout];
    let width = layout.words.len();
    let start = array.items.len();
    if start == array.items.capacity() {
        // Twice as many, up to the largest index that an Int can name.
        let (len, most) = (start / width, i32::MAX as usize);
        let additional = len.max(1).min(most - len);
        if additional == 0 || !array.grow(layout, &rt.remaining, additional) {
            return std::ptr::null_mut();
        }
    }
    array.items.resize(start + width, Cell::new(0));
    array.items[start].as_ptr()
}

pub extern "C" fn copy_list(rt: &mut Runtime, handle: usize) -> usize {
    let array = &rt.arrays[handle - 1];
    let layout = &rt.layouts[array.layout];
    let width = layout.words.len();
    let mut copy = Array {
        layout: array.layout,
        ..Array::default()
    };
    if !copy.grow(layout, &rt.remaining, array.items.len() / width) {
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
    rt.buffer(copy)
}

/// Where an element starts. A negative quotient arrives with its sign in the upper half,
/// so only the lower 32 bits count.
fn first_word(index: usize, width: usize) -> usize {
    index as u32 as usize * width
}

pub extern "C" fn element(rt: &Runtime, handle: usize, index: usize) -> *mut usize {
    let array = &rt.arrays[handle - 1];
    let width = rt.layouts[array.layout].words.len();
    let item = array.items.get(first_word(index, width));
    item.map_or(std::ptr::null_mut(), Cell::as_ptr)
}

/// Check both indices before moving any word, including owned handles.
pub extern "C" fn swap(rt: &Runtime, handle: usize, a: usize, b: usize) -> usize {
    let array = &rt.arrays[handle - 1];
    let width = rt.layouts[array.layout].words.len();
    let item = |i| array.items.get(first_word(i, width)..)?.get(..width);
    let (Some(left), Some(right)) = (item(a), item(b)) else {
        return 0;
    };
    for (x, y) in left.iter().zip(right) {
        x.swap(y);
    }
    1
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
