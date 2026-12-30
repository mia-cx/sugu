//! A list has one owner. Its buffer stays put during an element borrow,
//! even when the table of list handles grows in another call.
use super::{Runtime, release, retain};
use std::cell::Cell;
use std::mem::MaybeUninit;

// Charge the same capacity as the interpreter even though a generated
// element takes only one machine word.
const ITEM_BYTES: usize = size_of::<sugu::interp::Value>();

#[derive(Default)]
pub(super) struct Array {
    items: Vec<Cell<usize>>,
    text: bool,
}

impl Array {
    // Both push and copy reserve only when the buffer is full.
    fn grow(&mut self, remaining: &mut usize, additional: usize) -> bool {
        if additional > *remaining / ITEM_BYTES || self.items.try_reserve_exact(additional).is_err()
        {
            return false;
        }
        *remaining -= additional * ITEM_BYTES;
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

pub extern "C" fn empty(rt: &mut Runtime, text: usize) -> usize {
    rt.list(Array {
        items: Vec::new(),
        text: text != 0,
    })
}

pub extern "C" fn move_list(rt: &mut Runtime, slot: &mut usize, next: usize) {
    let old = std::mem::replace(slot, next);
    if old == 0 {
        return;
    }
    let array = std::mem::take(&mut rt.arrays[old - 1]);
    rt.remaining += array.items.capacity() * ITEM_BYTES;
    if array.text {
        for item in array.items {
            release(rt, item.get());
        }
    }
    rt.free_arrays.push(old);
}

pub extern "C" fn length(rt: &Runtime, handle: usize) -> usize {
    rt.arrays[handle - 1].items.len()
}

pub extern "C" fn push(rt: &mut Runtime, handle: usize, value: usize) -> usize {
    let array = &mut rt.arrays[handle - 1];
    let cap = array.items.capacity();
    if array.items.len() == cap && !array.grow(&mut rt.remaining, cap.max(1)) {
        return 0;
    }
    array.items.push(Cell::new(value));
    if array.text {
        retain(rt, value);
    }
    1
}

pub extern "C" fn copy_list(rt: &mut Runtime, handle: usize) -> usize {
    let array = &rt.arrays[handle - 1];
    let mut copy = Array {
        items: Vec::new(),
        text: array.text,
    };
    if !copy.grow(&mut rt.remaining, array.items.len()) {
        return 0;
    }
    copy.items.extend_from_slice(&array.items);
    if copy.text {
        for item in &copy.items {
            retain(rt, item.get());
        }
    }
    rt.list(copy)
}

pub extern "C" fn element(rt: &Runtime, handle: usize, index: usize) -> *mut usize {
    rt.arrays[handle - 1]
        .items
        .get(index)
        .map_or(std::ptr::null_mut(), Cell::as_ptr)
}

pub extern "C" fn remove(
    rt: &mut Runtime,
    handle: usize,
    index: usize,
    out: &mut MaybeUninit<usize>,
) -> usize {
    let array = &mut rt.arrays[handle - 1];
    if index >= array.items.len() {
        return 0;
    }
    let value = array.items.remove(index).get();
    // As with a newly computed string, the following assignment installs
    // the reference. Keep the buffer alive until then.
    if array.text
        && let Some(i) = rt.pool.index(value)
    {
        rt.pool.strings[i].references -= 1;
    }
    out.write(value);
    1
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
