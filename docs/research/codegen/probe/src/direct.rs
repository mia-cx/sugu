//! Typed IR straight to x86-64 machine code in memory, in one pass.
//!
//! The five most used locals of a function, weighted by loop depth, live in
//! callee-saved registers for the whole function. The rest live on the stack.
//! No optimization happens except joining a comparison to the branch after it.

use std::ffi::c_void;

use sugu::diag::Span;
use sugu::ir::{
    BinOp, Callee, Function, LocalId, MAX_CALL_DEPTH, Operand, Program, Rvalue, Stmt, Ty,
};

use crate::runtime::{self, CALL_DEPTH, DIVIDE_BY_ZERO, OVERFLOW, Str};

const RAX: u8 = 0;
const RCX: u8 = 1;
const RDX: u8 = 2;
/// rdi, rsi, rdx, rcx, r8, r9.
const ARGUMENTS: [u8; 6] = [7, 6, 2, 1, 8, 9];
/// rbx, r12 to r15: a callee must preserve them.
const HOMES: [u8; 5] = [3, 12, 13, 14, 15];
/// The call-depth counter sits in its own page in front of the code.
const DATA_BYTES: usize = 4096;

// Condition codes, as x86 encodes them in `jcc` and `setcc`.
const ALWAYS: u8 = 0x10;
const IF_OVERFLOW: u8 = 0x0;
const IF_ABOVE_OR_EQUAL: u8 = 0x3;
const IF_EQUAL: u8 = 0x4;
const IF_NOT_EQUAL: u8 = 0x5;

#[derive(Clone, Copy, PartialEq)]
enum Home {
    Reg(u8),
    /// Offset from rbp.
    Slot(i32),
}

pub struct Code {
    base: *mut u8,
    main: usize,
    pub size: usize,
    /// The machine code points into these.
    _strings: Vec<Str>,
}

impl Code {
    pub fn run(&self) {
        // SAFETY: `main` is the offset of a compiled `fn()` in an executable mapping.
        let main: extern "C" fn() =
            unsafe { std::mem::transmute(self.base.add(DATA_BYTES + self.main)) };
        main();
    }
}

unsafe extern "C" {
    fn mmap(
        address: *mut c_void,
        length: usize,
        protection: i32,
        flags: i32,
        file: i32,
        offset: i64,
    ) -> *mut c_void;
    fn mprotect(address: *mut c_void, length: usize, protection: i32) -> i32;
}

pub fn compile(program: &Program) -> Code {
    let strings: Vec<Str> = program
        .strings
        .iter()
        .map(|s| Str {
            ptr: s.as_ptr(),
            len: s.len(),
        })
        .collect();
    let mut asm = Asm {
        code: Vec::with_capacity(program.functions.len() * 512),
        calls: Vec::new(),
        panics: Vec::new(),
    };
    // Every panic ends here, with its arguments already in place.
    asm.call_runtime(runtime::panic as *const () as usize);
    let mut offsets = Vec::with_capacity(program.functions.len());
    for function in &program.functions {
        offsets.push(asm.code.len());
        let (homes, uses) = assign_homes(function);
        Lower {
            asm: &mut asm,
            function,
            strings: &strings,
            homes,
            uses,
            exits: Vec::new(),
            returns: Vec::new(),
        }
        .function();
    }
    for (at, callee) in std::mem::take(&mut asm.calls) {
        asm.patch(at, offsets[callee]);
    }
    let size = asm.code.len();
    let length = DATA_BYTES + size.next_multiple_of(4096);
    // SAFETY: a fresh private mapping of `length` bytes, filled before it becomes executable.
    let base = unsafe {
        let base = mmap(std::ptr::null_mut(), length, 1 | 2, 0x02 | 0x20, -1, 0).cast::<u8>();
        assert!(base as isize != -1, "mmap failed");
        base.cast::<u32>().write(1);
        base.add(DATA_BYTES)
            .copy_from_nonoverlapping(asm.code.as_ptr(), size);
        assert_eq!(
            mprotect(base.add(DATA_BYTES).cast(), length - DATA_BYTES, 1 | 4),
            0
        );
        base
    };
    Code {
        base,
        main: offsets[program.main.unwrap()],
        size,
        _strings: strings,
    }
}

/// Picks each local's home, and counts how often each local is read.
fn assign_homes(function: &Function) -> (Vec<Home>, Vec<u32>) {
    let mut count = Count {
        weights: vec![0; function.locals.len()],
        reads: vec![0; function.locals.len()],
    };
    count.block(&function.body, 1);
    let mut order: Vec<LocalId> = (0..function.locals.len()).collect();
    order.sort_by_key(|id| std::cmp::Reverse(count.weights[*id]));
    let mut homes = vec![Home::Slot(0); function.locals.len()];
    for (rank, id) in order.into_iter().enumerate() {
        homes[id] = match HOMES.get(rank) {
            Some(reg) => Home::Reg(*reg),
            // The first five slots save the caller's registers.
            None => Home::Slot(-8 * (rank as i32 + 1)),
        };
    }
    (homes, count.reads)
}

struct Count {
    weights: Vec<u64>,
    reads: Vec<u32>,
}

impl Count {
    fn read(&mut self, operand: Operand, weight: u64) {
        if let Operand::Local(id) = operand {
            self.weights[id] += weight;
            self.reads[id] += 1;
        }
    }

    fn block(&mut self, stmts: &[Stmt], weight: u64) {
        for stmt in stmts {
            match stmt {
                Stmt::Assign { dst, value } => {
                    self.weights[*dst] += weight;
                    match value {
                        Rvalue::Use(a) | Rvalue::Not(a) | Rvalue::Neg { operand: a, .. } => {
                            self.read(*a, weight)
                        }
                        Rvalue::Binary { lhs, rhs, .. } => {
                            self.read(*lhs, weight);
                            self.read(*rhs, weight);
                        }
                        Rvalue::Call { args, .. } => {
                            args.iter().for_each(|a| self.read(*a, weight))
                        }
                    }
                }
                Stmt::Call { args, .. } => args.iter().for_each(|a| self.read(*a, weight)),
                Stmt::Print(a) | Stmt::Return(Some(a)) => self.read(*a, weight),
                Stmt::If {
                    cond,
                    then_body,
                    else_body,
                } => {
                    self.read(*cond, weight);
                    self.block(then_body, weight);
                    self.block(else_body, weight);
                }
                Stmt::Loop(body) => self.block(body, weight.saturating_mul(8)),
                Stmt::Break | Stmt::Return(None) => {}
            }
        }
    }
}

struct Asm {
    code: Vec<u8>,
    /// Calls to patch once every function has an offset.
    calls: Vec<(usize, usize)>,
    /// Jumps to a panic, whose code goes after the function's body.
    panics: Vec<(usize, i32, Span)>,
}

impl Asm {
    fn byte(&mut self, byte: u8) {
        self.code.push(byte);
    }

    fn int(&mut self, n: i32) {
        self.code.extend(n.to_le_bytes());
    }

    /// Emits `opcode reg, home`, or `opcode home, reg` for a store opcode.
    fn op(&mut self, wide: bool, opcode: &[u8], reg: u8, home: Home) {
        let base = if let Home::Reg(r) = home { r >> 3 } else { 0 };
        let rex = 0x40 | u8::from(wide) << 3 | (reg >> 3) << 2 | base;
        if rex != 0x40 {
            self.byte(rex);
        }
        self.code.extend(opcode);
        let field = (reg & 7) << 3;
        match home {
            Home::Reg(r) => self.byte(0xc0 | field | (r & 7)),
            Home::Slot(at) if at >= -128 => {
                self.byte(0x45 | field);
                self.byte(at as i8 as u8);
            }
            Home::Slot(at) => {
                self.byte(0x85 | field);
                self.int(at);
            }
        }
    }

    fn set(&mut self, reg: u8, n: i32) {
        if reg >= 8 {
            self.byte(0x41);
        }
        self.byte(0xb8 | (reg & 7));
        self.int(n);
    }

    fn set_wide(&mut self, reg: u8, n: usize) {
        self.byte(0x48 | reg >> 3);
        self.byte(0xb8 | (reg & 7));
        self.code.extend(n.to_le_bytes());
    }

    fn call_runtime(&mut self, address: usize) {
        self.set_wide(RAX, address);
        self.code.extend([0xff, 0xd0]);
    }

    /// Emits a jump with no target yet. Returns the place to patch.
    fn jump(&mut self, condition: u8) -> usize {
        if condition == ALWAYS {
            self.byte(0xe9);
        } else {
            self.code.extend([0x0f, 0x80 | condition]);
        }
        self.int(0);
        self.code.len() - 4
    }

    fn patch(&mut self, at: usize, target: usize) {
        let distance = target as i64 - (at as i64 + 4);
        self.code[at..at + 4].copy_from_slice(&(distance as i32).to_le_bytes());
    }

    fn here(&mut self, at: usize) {
        self.patch(at, self.code.len());
    }

    fn panic_if(&mut self, condition: u8, code: i32, span: Span) {
        let at = self.jump(condition);
        self.panics.push((at, code, span));
    }

    /// `opcode [depth]`, where `after` bytes of the instruction follow the address.
    fn depth(&mut self, opcode: [u8; 2], after: usize) {
        self.code.extend(opcode);
        let next = DATA_BYTES + self.code.len() + 4 + after;
        self.int(-(next as i32));
    }
}

struct Lower<'a> {
    asm: &'a mut Asm,
    function: &'a Function,
    strings: &'a [Str],
    homes: Vec<Home>,
    uses: Vec<u32>,
    /// Jumps out of each enclosing loop, innermost last.
    exits: Vec<Vec<usize>>,
    returns: Vec<usize>,
}

impl Lower<'_> {
    fn function(mut self) {
        let saved = self.homes.len().min(HOMES.len());
        let slots = self.homes.len().max(HOMES.len());
        self.asm
            .code
            .extend([0x55, 0x48, 0x89, 0xe5, 0x48, 0x81, 0xec]); // push rbp; mov rbp, rsp; sub rsp, n
        self.asm.int((slots * 8).next_multiple_of(16) as i32);
        for (index, reg) in HOMES[..saved].iter().enumerate() {
            self.asm
                .op(true, &[0x89], *reg, Home::Slot(-8 * (index as i32 + 1)));
        }
        assert!(
            self.function.param_count <= ARGUMENTS.len(),
            "stack arguments are not implemented"
        );
        for (id, reg) in ARGUMENTS[..self.function.param_count].iter().enumerate() {
            self.store(id, *reg);
        }
        self.block(&self.function.body);
        for at in std::mem::take(&mut self.returns) {
            self.asm.here(at);
        }
        for (index, reg) in HOMES[..saved].iter().enumerate() {
            self.asm
                .op(true, &[0x8b], *reg, Home::Slot(-8 * (index as i32 + 1)));
        }
        self.asm.code.extend([0xc9, 0xc3]); // leave; ret
        for (at, code, span) in std::mem::take(&mut self.asm.panics) {
            self.asm.here(at);
            for (reg, n) in ARGUMENTS
                .into_iter()
                .zip([code, span.line as i32, span.col as i32])
            {
                self.asm.set(reg, n);
            }
            let end = self.asm.jump(ALWAYS);
            self.asm.patch(end, 0);
        }
    }

    fn wide(&self, id: LocalId) -> bool {
        self.function.locals[id].ty == Ty::String
    }

    fn load(&mut self, reg: u8, operand: Operand) {
        match operand {
            Operand::Local(id) if self.homes[id] == Home::Reg(reg) => {}
            Operand::Local(id) => self.asm.op(self.wide(id), &[0x8b], reg, self.homes[id]),
            Operand::Int(n) => self.asm.set(reg, n),
            Operand::Bool(b) => self.asm.set(reg, i32::from(b)),
            Operand::Str(id) => self.asm.set_wide(reg, &raw const self.strings[id] as usize),
        }
    }

    fn store(&mut self, dst: LocalId, reg: u8) {
        if self.homes[dst] != Home::Reg(reg) {
            self.asm.op(self.wide(dst), &[0x89], reg, self.homes[dst]);
        }
    }

    /// Emits statements in order. Returns whether control cannot fall through.
    fn block(&mut self, stmts: &[Stmt]) -> bool {
        let mut stmts = stmts.iter().peekable();
        while let Some(stmt) = stmts.next() {
            // A comparison whose only reader is the next branch needs no stored Bool.
            if let Stmt::Assign {
                dst,
                value: Rvalue::Binary { op, lhs, rhs, .. },
            } = stmt
                && let Some(condition) = condition(*op)
                && self.uses[*dst] == 1
                && let Some(Stmt::If {
                    cond: Operand::Local(cond),
                    then_body,
                    else_body,
                }) = stmts.peek()
                && cond == dst
            {
                self.compare(*lhs, *rhs);
                if self.branch(condition, then_body, else_body) {
                    return true;
                }
                stmts.next();
            } else if self.stmt(stmt) {
                return true;
            }
        }
        false
    }

    fn compare(&mut self, lhs: Operand, rhs: Operand) {
        let reg = match lhs {
            Operand::Local(id) if let Home::Reg(reg) = self.homes[id] => reg,
            _ => {
                self.load(RAX, lhs);
                RAX
            }
        };
        self.arithmetic(0x3b, 7, reg, rhs);
    }

    /// `opcode reg, rhs`, where `extension` selects the same operation on an immediate.
    fn arithmetic(&mut self, opcode: u8, extension: u8, reg: u8, rhs: Operand) {
        let n = match rhs {
            Operand::Local(id) => return self.asm.op(false, &[opcode], reg, self.homes[id]),
            Operand::Int(n) => n,
            Operand::Bool(b) => i32::from(b),
            Operand::Str(_) => unreachable!("strings have no operators"),
        };
        if let Ok(short) = i8::try_from(n) {
            self.asm.op(false, &[0x83], extension, Home::Reg(reg));
            self.asm.byte(short as u8);
        } else {
            self.asm.op(false, &[0x81], extension, Home::Reg(reg));
            self.asm.int(n);
        }
    }

    fn branch(&mut self, condition: u8, then_body: &[Stmt], else_body: &[Stmt]) -> bool {
        if then_body.is_empty() {
            let after = self.asm.jump(condition);
            self.block(else_body);
            self.asm.here(after);
            return false;
        }
        let otherwise = self.asm.jump(condition ^ 1); // flipping the low bit negates a condition
        let then_ends = self.block(then_body);
        if else_body.is_empty() {
            self.asm.here(otherwise);
            return false;
        }
        let after = (!then_ends).then(|| self.asm.jump(ALWAYS));
        self.asm.here(otherwise);
        let else_ends = self.block(else_body);
        if let Some(after) = after {
            self.asm.here(after);
        }
        then_ends && else_ends
    }

    fn stmt(&mut self, stmt: &Stmt) -> bool {
        match stmt {
            Stmt::Assign { dst, value } => self.assign(*dst, value),
            Stmt::Call { callee, args, span } => self.call(*callee, args, *span),
            Stmt::Print(operand) => {
                let print = match self.function.operand_ty(*operand) {
                    Ty::Int => runtime::print_int as *const () as usize,
                    Ty::Bool => runtime::print_bool as *const () as usize,
                    Ty::String => runtime::print_str as *const () as usize,
                };
                self.load(ARGUMENTS[0], *operand);
                self.asm.call_runtime(print);
            }
            Stmt::If {
                cond,
                then_body,
                else_body,
            } => {
                self.load(RAX, *cond);
                self.asm.code.extend([0x85, 0xc0]); // test eax, eax
                return self.branch(IF_NOT_EQUAL, then_body, else_body);
            }
            Stmt::Loop(body) => {
                let head = self.asm.code.len();
                self.exits.push(Vec::new());
                if !self.block(body) {
                    let back = self.asm.jump(ALWAYS);
                    self.asm.patch(back, head);
                }
                for at in self.exits.pop().unwrap() {
                    self.asm.here(at);
                }
            }
            Stmt::Break => {
                let at = self.asm.jump(ALWAYS);
                self.exits.last_mut().unwrap().push(at);
                return true;
            }
            Stmt::Return(value) => {
                if let Some(value) = value {
                    self.load(RAX, *value);
                }
                let at = self.asm.jump(ALWAYS);
                self.returns.push(at);
                return true;
            }
        }
        false
    }

    fn call(&mut self, callee: Callee, args: &[Operand], span: Span) {
        let Callee::Fn(callee) = callee else {
            panic!("no host functions here")
        };
        for (reg, arg) in ARGUMENTS.into_iter().zip(args) {
            self.load(reg, *arg);
        }
        self.asm.depth([0x81, 0x3d], 4); // cmp dword [depth], n
        self.asm.int(MAX_CALL_DEPTH as i32);
        self.asm.panic_if(IF_ABOVE_OR_EQUAL, CALL_DEPTH, span);
        self.asm.depth([0xff, 0x05], 0); // inc dword [depth]
        self.asm.byte(0xe8);
        self.asm.calls.push((self.asm.code.len(), callee));
        self.asm.int(0);
        self.asm.depth([0xff, 0x0d], 0); // dec dword [depth]
    }

    fn assign(&mut self, dst: LocalId, value: &Rvalue) {
        match value {
            Rvalue::Use(operand) => {
                let reg = if let Home::Reg(reg) = self.homes[dst] {
                    reg
                } else {
                    RAX
                };
                self.load(reg, *operand);
                self.store(dst, reg);
            }
            Rvalue::Not(operand) => {
                self.load(RAX, *operand);
                self.asm.code.extend([0x83, 0xf0, 1]); // xor eax, 1
                self.store(dst, RAX);
            }
            Rvalue::Neg { operand, span } => {
                self.load(RAX, *operand);
                self.asm.code.extend([0xf7, 0xd8]); // neg eax
                self.asm.panic_if(IF_OVERFLOW, OVERFLOW, *span);
                self.store(dst, RAX);
            }
            Rvalue::Call { callee, args, span } => {
                self.call(*callee, args, *span);
                self.store(dst, RAX);
            }
            Rvalue::Binary {
                op: op @ (BinOp::Div | BinOp::Rem),
                lhs,
                rhs,
                span,
            } => self.divide(*op, dst, *lhs, *rhs, *span),
            Rvalue::Binary { op, lhs, rhs, span } => {
                if let Some(condition) = condition(*op) {
                    self.compare(*lhs, *rhs);
                    self.asm
                        .code
                        .extend([0x0f, 0x90 | condition, 0xc0, 0x0f, 0xb6, 0xc0]); // setcc al; movzx eax, al
                    return self.store(dst, RAX);
                }
                // Work in the result's register, unless that would destroy the right operand.
                let reg = match self.homes[dst] {
                    Home::Reg(reg) if !matches!(rhs, Operand::Local(id) if *id == dst) => reg,
                    _ => RAX,
                };
                self.load(reg, *lhs);
                match (op, rhs) {
                    (BinOp::Add, _) => self.arithmetic(0x03, 0, reg, *rhs),
                    (BinOp::Sub, _) => self.arithmetic(0x2b, 5, reg, *rhs),
                    (_, Operand::Local(id)) => {
                        self.asm.op(false, &[0x0f, 0xaf], reg, self.homes[*id])
                    }
                    (_, Operand::Int(n)) => {
                        self.asm.op(false, &[0x69], reg, Home::Reg(reg));
                        self.asm.int(*n);
                    }
                    _ => unreachable!("only Int multiplies"),
                }
                self.asm.panic_if(IF_OVERFLOW, OVERFLOW, *span);
                self.store(dst, reg);
            }
        }
    }

    fn divide(&mut self, op: BinOp, dst: LocalId, lhs: Operand, rhs: Operand, span: Span) {
        self.load(RAX, lhs);
        self.load(RCX, rhs);
        let mut done = None;
        // A literal other than 0 and -1 can neither divide by zero nor overflow.
        if !matches!(rhs, Operand::Int(n) if n != 0 && n != -1) {
            self.asm.code.extend([0x85, 0xc9]); // test ecx, ecx
            self.asm.panic_if(IF_EQUAL, DIVIDE_BY_ZERO, span);
            self.asm.code.extend([0x83, 0xf9, 0xff]); // cmp ecx, -1
            let ordinary = self.asm.jump(IF_NOT_EQUAL);
            if op == BinOp::Rem {
                self.asm.set(RDX, 0);
                done = Some(self.asm.jump(ALWAYS));
            } else {
                self.asm.byte(0x3d); // cmp eax, n
                self.asm.int(i32::MIN);
                self.asm.panic_if(IF_EQUAL, OVERFLOW, span);
            }
            self.asm.here(ordinary);
        }
        self.asm.code.extend([0x99, 0xf7, 0xf9]); // cdq; idiv ecx
        if let Some(done) = done {
            self.asm.here(done);
        }
        self.store(dst, if op == BinOp::Div { RAX } else { RDX });
    }
}

fn condition(op: BinOp) -> Option<u8> {
    Some(match op {
        BinOp::Lt => 0xc,
        BinOp::Ge => 0xd,
        BinOp::Le => 0xe,
        BinOp::Gt => 0xf,
        BinOp::Eq => IF_EQUAL,
        BinOp::Ne => IF_NOT_EQUAL,
        BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => return None,
    })
}
