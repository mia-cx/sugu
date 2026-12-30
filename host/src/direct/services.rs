//! What a program can ask the outside for: a line of input and files. The helpers write
//! their answer into the destination, so its layout must be the one that they expect.
use super::{ARGS, Body, Branch, Offset, Operand, PANIC_MEMORY, Result, SP, runtime};

/// Keeps a file's name while its text is loaded.
const NAME: usize = 1;

impl Body<'_, '_> {
    pub(super) fn read_line(&mut self, dst: usize, span: Offset) {
        self.pointer(ARGS[1], dst);
        self.code.helper(runtime::read_line as *const () as usize);
        self.require(Branch::Nonzero, span, PANIC_MEMORY);
    }

    pub(super) fn read_file(&mut self, dst: usize, name: Operand, span: Offset) -> Result<()> {
        debug_assert_eq!(self.offsets(dst), runtime::FILE_RESULT);
        self.operand(name)?;
        self.code.argument(2);
        self.pointer(ARGS[1], dst);
        self.code.helper(runtime::read_file as *const () as usize);
        self.require(Branch::Nonzero, span, PANIC_MEMORY);
        Ok(())
    }

    pub(super) fn write_file(
        &mut self,
        dst: usize,
        name: Operand,
        text: Operand,
        overwrite: bool,
    ) -> Result<()> {
        self.operand(name)?;
        self.code.store(super::A, SP, NAME);
        self.operand(text)?;
        self.code.argument(3);
        self.code.load(ARGS[2], SP, NAME);
        self.pointer(ARGS[1], dst);
        self.code.helper(match overwrite {
            true => runtime::overwrite_file as *const () as usize,
            false => runtime::create_file as *const () as usize,
        });
        Ok(())
    }

    fn offsets(&self, id: usize) -> &[usize] {
        &self.layouts.get(&self.f.locals[id].ty).offsets
    }
}
