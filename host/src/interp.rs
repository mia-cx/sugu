//! Reference interpreter over validated IR.

use std::io::{self, Write};

use crate::diag::Span;
use crate::ir::{
    BinOp, FuncId, LocalId, MAX_CALL_DEPTH, Operand, PANIC_CALL_DEPTH, PANIC_DIVIDE_BY_ZERO,
    PANIC_OVERFLOW, Program, Rvalue, Stmt, Ty,
};

/// Why a run stopped early.
pub enum Trap {
    Panic { message: &'static str, span: Span },
    Output(io::Error),
}

/// Runs `main`, writing `print` output to `out`. Execution uses heap-backed
/// call and control stacks so Chasm nesting does not consume the host stack.
pub fn run(program: &Program, out: &mut dyn Write) -> Result<(), Trap> {
    let mut interp = Interp {
        program,
        out,
        locals: Vec::new(),
        calls: Vec::new(),
        control: Vec::new(),
    };
    interp.enter(program.main, &[], None);
    interp.execute()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Value {
    Int(i32),
    Bool(bool),
    Str(usize),
}

struct Call {
    locals_base: usize,
    control_base: usize,
    /// Absolute slot in the caller, or `None` when the result is discarded.
    dst: Option<usize>,
}

struct Block<'a> {
    stmts: &'a [Stmt],
    next: usize,
    repeat: bool,
}

struct Interp<'a> {
    program: &'a Program,
    out: &'a mut dyn Write,
    /// Contiguous local slots for active calls, reclaimed on return.
    locals: Vec<Value>,
    /// Active calls, counting `main`; no tail-call elision at the depth limit.
    calls: Vec<Call>,
    control: Vec<Block<'a>>,
}

impl Interp<'_> {
    fn enter(&mut self, func: FuncId, args: &[Operand], dst: Option<usize>) {
        let function = &self.program.functions[func];
        let caller_base = self.calls.last().map_or(0, |call| call.locals_base);
        let locals_base = self.locals.len();
        self.locals
            .extend(function.locals.iter().map(|local| match local.ty {
                Ty::Int => Value::Int(0),
                Ty::Bool => Value::Bool(false),
                Ty::String => Value::Str(0),
            }));
        // Arguments are already lowered operands. Read caller slots even when
        // growing the shared vector relocates it; no per-call argument buffer.
        for (index, arg) in args.iter().enumerate() {
            self.locals[locals_base + index] = read(&self.locals[caller_base..locals_base], *arg);
        }
        self.calls.push(Call {
            locals_base,
            control_base: self.control.len(),
            dst,
        });
        self.control.push(Block {
            stmts: &function.body,
            next: 0,
            repeat: false,
        });
    }

    fn leave(&mut self, value: Option<Value>) {
        let call = self.calls.pop().expect("an active call");
        // Return skips all pending branches and loops in this call, while its
        // caller's cursor already points to the statement after the call.
        self.control.truncate(call.control_base);
        self.locals.truncate(call.locals_base);
        if let Some(dst) = call.dst {
            self.locals[dst] = value.expect("the validator requires a return value");
        }
    }

    fn execute(&mut self) -> Result<(), Trap> {
        while let Some(call) = self.calls.last() {
            let base = call.locals_base;
            let control_base = call.control_base;
            let block = self.control.last_mut().expect("an active block");
            let Some(stmt) = block.stmts.get(block.next) else {
                if block.repeat {
                    // Reuse the loop cursor: iterations do not grow the stack.
                    block.next = 0;
                } else {
                    self.control.pop();
                    if self.control.len() == control_base {
                        self.leave(None);
                    }
                }
                continue;
            };
            block.next += 1;
            let locals = &self.locals[base..];
            match stmt {
                Stmt::Assign {
                    dst,
                    value: Rvalue::Call { func, args, span },
                } => self.invoke(*func, args, *span, Some(*dst))?,
                Stmt::Assign { dst, value } => {
                    self.locals[base + *dst] = rvalue(locals, value)?;
                }
                Stmt::Call { func, args, span } => self.invoke(*func, args, *span, None)?,
                Stmt::Print(operand) => {
                    let result = match read(locals, *operand) {
                        Value::Int(n) => writeln!(self.out, "{n}"),
                        Value::Bool(b) => writeln!(self.out, "{b}"),
                        Value::Str(id) => {
                            let text = &self.program.strings[id];
                            self.out
                                .write_all(text.as_bytes())
                                .and_then(|()| self.out.write_all(b"\n"))
                        }
                    };
                    result.map_err(Trap::Output)?;
                }
                Stmt::If {
                    cond,
                    then_body,
                    else_body,
                } => {
                    let stmts = if read(locals, *cond) == Value::Bool(true) {
                        then_body
                    } else {
                        else_body
                    };
                    self.control.push(Block {
                        stmts,
                        next: 0,
                        repeat: false,
                    });
                }
                Stmt::Loop(stmts) => {
                    self.control.push(Block {
                        stmts,
                        next: 0,
                        repeat: true,
                    });
                }
                Stmt::Break => {
                    let loop_index = self.control[control_base..]
                        .iter()
                        .rposition(|block| block.repeat)
                        .expect("the validator rejects `break` outside a loop");
                    self.control.truncate(control_base + loop_index);
                }
                Stmt::Return(value) => {
                    let value = value.map(|operand| read(locals, operand));
                    self.leave(value);
                }
            }
        }
        Ok(())
    }

    fn invoke(
        &mut self,
        func: FuncId,
        args: &[Operand],
        span: Span,
        dst: Option<LocalId>,
    ) -> Result<(), Trap> {
        if self.calls.len() >= MAX_CALL_DEPTH as usize {
            return Err(panic(PANIC_CALL_DEPTH, span));
        }
        let base = self.calls.last().expect("an active caller").locals_base;
        self.enter(func, args, dst.map(|dst| base + dst));
        Ok(())
    }
}

fn rvalue(locals: &[Value], rvalue: &Rvalue) -> Result<Value, Trap> {
    Ok(match rvalue {
        Rvalue::Use(operand) => read(locals, *operand),
        Rvalue::Binary { op, lhs, rhs, span } => {
            binary(*op, read(locals, *lhs), read(locals, *rhs), *span)?
        }
        Rvalue::Neg { operand, span } => {
            let n = int(read(locals, *operand));
            Value::Int(
                n.checked_neg()
                    .ok_or_else(|| panic(PANIC_OVERFLOW, *span))?,
            )
        }
        Rvalue::Not(operand) => Value::Bool(read(locals, *operand) != Value::Bool(true)),
        Rvalue::Call { .. } => unreachable!("calls suspend in the execution loop"),
    })
}

fn binary(op: BinOp, lhs: Value, rhs: Value, span: Span) -> Result<Value, Trap> {
    let overflow = || panic(PANIC_OVERFLOW, span);
    let divide_by_zero = || panic(PANIC_DIVIDE_BY_ZERO, span);
    Ok(match op {
        BinOp::Add => Value::Int(int(lhs).checked_add(int(rhs)).ok_or_else(overflow)?),
        BinOp::Sub => Value::Int(int(lhs).checked_sub(int(rhs)).ok_or_else(overflow)?),
        BinOp::Mul => Value::Int(int(lhs).checked_mul(int(rhs)).ok_or_else(overflow)?),
        BinOp::Div if int(rhs) == 0 => return Err(divide_by_zero()),
        // With a nonzero divisor, only `i32::MIN / -1` overflows.
        BinOp::Div => Value::Int(int(lhs).checked_div(int(rhs)).ok_or_else(overflow)?),
        BinOp::Rem if int(rhs) == 0 => return Err(divide_by_zero()),
        // `i32::MIN % -1` is mathematically 0, which fits.
        BinOp::Rem => Value::Int(int(lhs).wrapping_rem(int(rhs))),
        BinOp::Lt => Value::Bool(int(lhs) < int(rhs)),
        BinOp::Le => Value::Bool(int(lhs) <= int(rhs)),
        BinOp::Gt => Value::Bool(int(lhs) > int(rhs)),
        BinOp::Ge => Value::Bool(int(lhs) >= int(rhs)),
        BinOp::Eq => Value::Bool(lhs == rhs),
        BinOp::Ne => Value::Bool(lhs != rhs),
    })
}

fn read(locals: &[Value], operand: Operand) -> Value {
    match operand {
        Operand::Local(id) => locals[id],
        Operand::Int(n) => Value::Int(n),
        Operand::Bool(b) => Value::Bool(b),
        Operand::Str(id) => Value::Str(id),
    }
}

fn int(value: Value) -> i32 {
    match value {
        Value::Int(n) => n,
        Value::Bool(_) | Value::Str(_) => unreachable!("the validator checks operand types"),
    }
}

fn panic(message: &'static str, span: Span) -> Trap {
    Trap::Panic { message, span }
}

#[cfg(test)]
mod tests;
