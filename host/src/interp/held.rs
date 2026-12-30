//! A value that belongs to the host. A script holds, lends and moves it, and only the
//! host's own functions look inside.
use std::any::Any;
use std::cell::{Cell, Ref, RefCell, RefMut};
use std::rc::Rc;

use super::Value;

pub struct Held {
    /// Empty once it went back to the host.
    data: RefCell<Option<Box<dyn Any>>>,
    /// How many bytes the host says it stands for.
    size: fn(&dyn Any) -> usize,
    /// What it takes of the script's memory at the moment, and of which call.
    charged: Cell<usize>,
    budget: RefCell<Option<Rc<Cell<usize>>>>,
}

impl Held {
    pub fn new<T: 'static>(value: T, size: fn(&dyn Any) -> usize) -> Self {
        Self {
            data: RefCell::new(Some(Box::new(value))),
            size,
            charged: Cell::new(0),
            budget: RefCell::new(None),
        }
    }

    /// The checker made sure that nothing changes it meanwhile.
    pub fn get<T: 'static>(&self) -> Ref<'_, T> {
        Ref::map(self.data.borrow(), |data| {
            let data = data.as_ref().expect("the script still has it");
            data.downcast_ref().expect("the module was checked")
        })
    }

    pub fn get_mut<T: 'static>(&self) -> RefMut<'_, T> {
        RefMut::map(self.data.borrow_mut(), |data| {
            let data = data.as_mut().expect("the script still has it");
            data.downcast_mut().expect("the module was checked")
        })
    }

    /// Gives it back to the host. It no longer counts for the script.
    pub fn take<T: 'static>(&self) -> T {
        self.release();
        let data = self.data.borrow_mut().take();
        let data = data.expect("the script still has it");
        *data.downcast().expect("the module was checked")
    }

    fn release(&self) {
        if let Some(budget) = self.budget.borrow_mut().take() {
            budget.set(budget.get() + self.charged.take());
        }
    }

    fn measure(&self) -> usize {
        self.data.borrow().as_deref().map_or(0, self.size)
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.release();
    }
}

/// Two owners never hold the same value, and no program can compare them.
impl PartialEq for Held {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}
impl Eq for Held {}

/// Adds what the host's value inside `value`, if any, takes of the current memory.
pub(super) fn charged(value: &Value) -> usize {
    let mut found = Vec::new();
    collect(value, &mut found);
    found.iter().map(|held| held.charged.get()).sum()
}

/// Finds the host's values that a host can give or receive.
pub(super) fn collect(value: &Value, found: &mut Vec<Rc<Held>>) {
    match value {
        Value::Held(held) => found.push(held.clone()),
        Value::Variant {
            value: Some(value), ..
        } => collect(value, found),
        _ => {}
    }
}

/// Asks for the size of values that are new or may have changed. They count together, so
/// two of them can swap their contents near the limit. Returns whether they fit.
pub(super) fn settle(budget: &Rc<Cell<usize>>, values: &[Rc<Held>]) -> bool {
    let before: usize = values.iter().map(|held| held.charged.get()).sum();
    let sizes: Vec<usize> = values.iter().map(|held| held.measure()).collect();
    let after = sizes.iter().try_fold(0usize, |sum, n| sum.checked_add(*n));
    let Some(left) = after.and_then(|after| (budget.get() + before).checked_sub(after)) else {
        return false;
    };
    budget.set(left);
    for (held, size) in values.iter().zip(sizes) {
        held.charged.set(size);
        *held.budget.borrow_mut() = Some(budget.clone());
    }
    true
}
