use std::cell::RefCell;
use std::collections::HashMap;

thread_local!(static FILES: RefCell<HashMap<String, String>> = RefCell::default());

/// Reads a whole text file. A missing file reads as empty text.
pub fn read(name: &str) -> String {
    FILES.with_borrow(|files| files.get(name).cloned().unwrap_or_default())
}

/// Creates or replaces a text file.
pub fn write(name: &str, text: &str) {
    FILES.with_borrow_mut(|files| files.insert(name.into(), text.into()));
}
