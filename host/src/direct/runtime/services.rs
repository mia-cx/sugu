//! The outside world, with the same limits and errors as in the interpreter.
use super::{Runtime, array, assign};
use crate::direct::layout::Kind;
use std::io::Write;
use std::rc::Rc;
use sugu::interp::{
    FileError, Input, LARGEST_FILE, ReadError, ReadFile, WriteError, WriteFile, WriteMode,
};
use sugu::ir::{PANIC_INPUT, PANIC_MEMORY};

/// What the command line lets a program use.
pub struct World<'a> {
    pub arguments: &'a [Rc<str>],
    pub input: &'a mut Input,
    pub files: Option<&'a mut ReadFile<'a>>,
    pub writer: Option<&'a mut WriteFile<'a>>,
    pub out: &'a mut dyn Write,
    pub err: &'a mut dyn Write,
}

/// Where the text and the number of `Result<String, Int>` stand.
pub const FILE_RESULT: [usize; 2] = [1, 2];

impl Runtime<'_> {
    /// The list for `main`, or zero if it is too long. Its texts are free, like literals.
    pub fn arguments(&mut self) -> usize {
        let first = self.literals(self.world.arguments);
        let list = array::empty(self, Kind::Text as usize);
        for text in first..first + self.world.arguments.len() {
            let slot = array::push(self, list);
            if slot.is_null() {
                let mut list = list;
                array::move_buffer(self, &mut list, 0);
                return 0;
            }
            // SAFETY: the helper just gave this slot, and nothing has moved the buffer.
            unsafe { slot.write(text) };
        }
        list
    }

    /// Text from outside with its first owner in `slot`. False if there is no room.
    fn receive(&mut self, slot: &mut usize, text: String) -> bool {
        if text.len() > self.longest() {
            return false;
        }
        let text = self.install(text);
        assign(self, slot, text);
        true
    }
}

/// Gives zero if it fails. A message other than the one for memory is kept for the panic.
pub extern "C" fn read_line(rt: &mut Runtime, option: &mut [usize; 2]) -> usize {
    let most = rt.longest();
    let World { input, out, .. } = &mut rt.world;
    let line = match input.line(most, || out.flush()) {
        Ok(line) => line,
        Err(error) => {
            match error {
                ReadError::Unwritten(error) => rt.error = Some(error),
                ReadError::Failed => rt.message = Some(PANIC_INPUT),
                ReadError::TooLong => rt.message = Some(PANIC_MEMORY),
            }
            return 0;
        }
    };
    let [tag, slot] = option;
    *tag = line.is_none().into();
    match line {
        Some(line) => rt.receive(slot, line).into(),
        None => {
            assign(rt, slot, 0);
            1
        }
    }
}

pub extern "C" fn read_file(rt: &mut Runtime, result: &mut [usize; 3], name: usize) -> usize {
    let files = rt.world.files.as_mut();
    let files = files.expect("the caller checked what the program needs");
    let text = files(rt.pool.get(name)).and_then(|text| match text.len() > LARGEST_FILE {
        true => Err(FileError::TooLarge),
        false => Ok(text),
    });
    let [tag, slot, reason] = result;
    *tag = text.is_err().into();
    *reason = text.as_ref().err().map_or(0, |error| *error as usize);
    match text {
        Ok(text) => rt.receive(slot, text).into(),
        Err(_) => {
            assign(rt, slot, 0);
            1
        }
    }
}

pub extern "C" fn create_file(rt: &mut Runtime, result: &mut [usize; 2], name: usize, text: usize) {
    write_file(rt, result, name, text, WriteMode::Create);
}

pub extern "C" fn overwrite_file(
    rt: &mut Runtime,
    result: &mut [usize; 2],
    name: usize,
    text: usize,
) {
    write_file(rt, result, name, text, WriteMode::Overwrite);
}

fn write_file(
    rt: &mut Runtime,
    result: &mut [usize; 2],
    name: usize,
    text: usize,
    mode: WriteMode,
) {
    let writer = rt.world.writer.as_mut();
    let writer = writer.expect("the caller checked what the program needs");
    let (name, text) = (rt.pool.get(name), rt.pool.get(text));
    let done = match text.len() > LARGEST_FILE {
        true => Err(WriteError::TooLarge),
        false => writer(name, text, mode),
    };
    *result = [
        done.is_err().into(),
        done.err().map_or(0, |error| error as usize),
    ];
}
