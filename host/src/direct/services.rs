//! What a program can ask the outside for: a line of input and files. The helpers write
//! their answer into the destination, so its layout must be the one that they expect.
use super::{ARGS, Body, Branch, Offset, Operand, PANIC_MEMORY, Place, Result, runtime};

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
        self.code.argument(2);
        self.operand(text)?;
        self.code.argument(3);
        self.pointer(ARGS[1], dst);
        self.code.helper(match overwrite {
            true => runtime::overwrite_file as *const () as usize,
            false => runtime::create_file as *const () as usize,
        });
        Ok(())
    }

    pub(super) fn run_program(&mut self, dst: usize, name: Operand, args: &Place) -> Result<()> {
        self.buffer(args)?;
        self.operand(name)?;
        self.code.argument(2);
        self.pointer(ARGS[3], dst);
        self.code.helper(runtime::run_program as *const () as usize);
        // The program sees what was printed before, so writing that can fail here.
        self.exits.push(self.code.branch(Branch::Nonzero));
        Ok(())
    }

    pub(super) fn program_text(&mut self, dst: usize, errors: bool, span: Offset) {
        self.code.constant(errors.into());
        self.code.argument(1);
        self.pointer(ARGS[2], dst);
        self.code
            .helper(runtime::program_text as *const () as usize);
        self.require(Branch::Nonzero, span, PANIC_MEMORY);
    }

    fn offsets(&self, id: usize) -> &[usize] {
        &self.layouts.get(&self.f.locals[id].ty).offsets
    }
}
