//! The outside world, with the same limits and errors as in the interpreter.
use super::{Runtime, array, assign};
use crate::direct::layout::Kind;
use crate::interp::{
    FileError, LARGEST_FILE, ReadError, RunError, WriteError, WriteMode, too_large,
};
use crate::ir::{PANIC_INPUT, PANIC_MEMORY};
use crate::world::World;
use std::mem::MaybeUninit;

/// Where the text and the number of `Result<String, Int>` stand.
pub const FILE_RESULT: [usize; 2] = [1, 2];

/// The destination of input, as an option. A fresh frame clears only what owns something,
/// so the plain words may hold anything until they are written.
#[repr(C)]
pub struct InputText {
    tag: MaybeUninit<usize>,
    text: usize,
}

/// The destination of a file's text or a number that says why there is none.
#[repr(C)]
pub struct FileText {
    tag: MaybeUninit<usize>,
    text: usize,
    reason: MaybeUninit<usize>,
}

/// The destination of a write, with a number that says why it failed.
#[repr(C)]
pub struct Written {
    tag: MaybeUninit<usize>,
    reason: MaybeUninit<usize>,
}

/// The destination of a program's status, or of a number that says why it has none. Both
/// share a word.
#[repr(C)]
pub struct Status {
    tag: MaybeUninit<usize>,
    number: MaybeUninit<usize>,
}

impl Runtime<'_> {
    /// The list for `main`, or zero if it is too long. Its texts are free, like literals.
    pub fn arguments(&mut self) -> usize {
        let arguments = self.world.as_ref().expect("CLI arguments").arguments;
        let first = self.literals(arguments.iter().cloned());
        let list = array::empty(self, Kind::Text as usize);
        for text in first..first + arguments.len() {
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
pub extern "C" fn read_input(rt: &mut Runtime, all: usize, to: &mut InputText) -> usize {
    let most = rt.longest();
    let World { input, out, .. } = rt.world.as_mut().expect("CLI services");
    let line = match input.read(all != 0, most, || out.flush()) {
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
    to.tag.write(line.is_none().into());
    match line {
        Some(line) => rt.receive(&mut to.text, line).into(),
        None => {
            assign(rt, &mut to.text, 0);
            1
        }
    }
}

pub extern "C" fn read_file(rt: &mut Runtime, to: &mut FileText, name: usize) -> usize {
    let files = rt.world.as_mut().expect("CLI services").files.as_mut();
    let files = files.expect("the caller checked what the program needs");
    let name = rt.pool.get(name);
    let text = files(name).and_then(|text| match too_large(name, &text) {
        true => Err(FileError::TooLarge),
        false => Ok(text),
    });
    to.tag.write(text.is_err().into());
    let reason = text.as_ref().err();
    to.reason.write(reason.map_or(0, |error| *error as usize));
    match text {
        Ok(text) => rt.receive(&mut to.text, text).into(),
        Err(_) => {
            assign(rt, &mut to.text, 0);
            1
        }
    }
}

/// Gives a status for the way out if what was printed before couldn't be written.
pub extern "C" fn run_program(
    rt: &mut Runtime,
    list: usize,
    name: usize,
    to: &mut Status,
) -> usize {
    let World { out, err, .. } = rt.world.as_mut().expect("CLI services");
    if let Err(error) = out.flush().and_then(|()| err.flush()) {
        rt.error = Some(error);
        return 1;
    }
    let args = rt.arrays[list - 1].items.iter();
    let args: Vec<&str> = args.map(|arg| rt.pool.get(arg.get())).collect();
    let name = rt.pool.get(name);
    let done = if args.iter().any(|arg| arg.contains('\0')) {
        Err(RunError::BadArgument)
    } else if name.contains('\0') {
        Err(RunError::NotAllowed)
    } else {
        let programs = rt.world.as_mut().expect("CLI services").programs.as_mut();
        let programs = programs.expect("the caller checked what the program needs");
        programs(name, &args)
    };
    to.tag.write(done.is_err().into());
    match done {
        Ok(ran) => {
            to.number.write(ran.status as u32 as usize);
            rt.wrote = [ran.stdout, ran.stderr];
        }
        Err(error) => {
            to.number.write(error as usize);
        }
    }
    0
}

/// Takes what the last program wrote. Gives zero if there is no room.
pub extern "C" fn program_text(rt: &mut Runtime, errors: usize, slot: &mut usize) -> usize {
    let text = std::mem::take(&mut rt.wrote[errors]);
    rt.receive(slot, text).into()
}

pub extern "C" fn create_file(rt: &mut Runtime, to: &mut Written, name: usize, text: usize) {
    write_file(rt, to, name, text, WriteMode::Create);
}

pub extern "C" fn overwrite_file(rt: &mut Runtime, to: &mut Written, name: usize, text: usize) {
    write_file(rt, to, name, text, WriteMode::Overwrite);
}

fn write_file(rt: &mut Runtime, to: &mut Written, name: usize, text: usize, mode: WriteMode) {
    let writer = rt.world.as_mut().expect("CLI services").writer.as_mut();
    let writer = writer.expect("the caller checked what the program needs");
    let (name, text) = (rt.pool.get(name), rt.pool.get(text));
    let done = match text.len() > LARGEST_FILE {
        true => Err(WriteError::TooLarge),
        false => writer(name, text, mode),
    };
    to.tag.write(done.is_err().into());
    to.reason
        .write(done.err().map_or(0, |error| error as usize));
}
