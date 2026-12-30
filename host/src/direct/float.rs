//! Float travels as a word. Each arithmetic instruction rounds once before
//! another operation can use its result.
use super::{A, ARGS, B, BinOp, Body, Branch, Offset, Operand, Result, runtime};
use sugu::ir::{FloatOp, PANIC_DIVIDE_BY_ZERO, PANIC_FLOAT, PANIC_OVERFLOW, PANIC_ROOT};

impl Body<'_, '_> {
    pub(super) fn float_binary(
        &mut self,
        op: BinOp,
        lhs: Operand,
        rhs: Operand,
        span: Offset,
    ) -> Result<()> {
        self.operand(rhs)?;
        self.code.copy(B, A);
        if matches!(op, BinOp::Div | BinOp::Rem) {
            // Both signs of zero divide by zero. Keep the original in B.
            self.code.discard_sign();
            self.require(Branch::Nonzero64, span, PANIC_DIVIDE_BY_ZERO);
        }
        self.operand(lhs)?;
        if op == BinOp::Rem {
            self.code.argument(0);
            self.code.copy(ARGS[1], B);
            self.code.host(runtime::remainder as *const () as usize);
            return Ok(());
        }
        self.code.float_binary(op);
        if matches!(op, BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div) {
            self.code.finite();
            self.require(Branch::NotEqual, span, PANIC_FLOAT);
        }
        Ok(())
    }

    pub(super) fn float(
        &mut self,
        dst: usize,
        op: FloatOp,
        value: Operand,
        span: Offset,
    ) -> Result<()> {
        self.operand(value)?;
        match op {
            FloatOp::FromInt => self.code.int_to_float(),
            FloatOp::Sqrt => {
                self.code.sqrt();
                self.code.finite();
                self.require(Branch::NotEqual, span, PANIC_ROOT);
            }
            FloatOp::Round | FloatOp::Floor | FloatOp::Ceil => {
                self.code.argument(1);
                self.code.constant(op as u32);
                self.code.argument(2);
                self.pointer(ARGS[3], dst);
                self.code.helper(runtime::whole as *const () as usize);
                self.require(Branch::Nonzero, span, PANIC_OVERFLOW);
                return Ok(());
            }
        }
        self.store(dst);
        Ok(())
    }
}
