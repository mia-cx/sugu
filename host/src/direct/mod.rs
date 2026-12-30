//! A call passes the runtime, remaining depth, a pointer to the caller's
//! result slot and one word per argument.
//! A nonzero return unwinds through every caller's cleanup block.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[path = "amd64.rs"]
mod arch;
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[path = "arm64.rs"]
mod arch;
mod memory;
mod runtime;

use arch::{A, ARGS, B, FP, SP};
use runtime::Runtime;
use std::collections::BTreeMap;
use std::io::Write;
use std::rc::Rc;
use sugu::Span;
use sugu::interp::Trap;
use sugu::ir::{
    Argument, BinOp, Callee, Function, Mode, Offset, Operand, PANIC_CALL_DEPTH,
    PANIC_DIVIDE_BY_ZERO, PANIC_INDEX, PANIC_MEMORY, PANIC_OVERFLOW, PANIC_STATUS, Place, Program,
    Rvalue, Step, Stmt, Symbol, TextOp, Ty,
};

// Leave space for the saved frame pointer and return address in 4 KiB.
// The frame size and every local address fit in ARM64's 12-bit immediate.
const ALIGNMENT: usize = 16;
const WORD: usize = 8;
const MAX_FRAME: usize = 4096 - 2 * WORD;
const FRAME_TOO_LARGE: &str = "direct generator stack frame exceeds 4080 bytes";
// SP points at outgoing stack arguments. Both ABIs have enough argument
// registers to leave room for the result pointer and three private words.
const MAX_PARAMS: usize = 16;
const HIDDEN: usize = 3;
const RESULT: usize = 15;
const _: () = assert!(MAX_PARAMS + HIDDEN <= ARGS.len() + RESULT);
// Projected arguments can use the outgoing words plus STATUS.
const _: () = assert!(MAX_PARAMS <= RESULT + 1);
const CONTEXT: usize = RESULT + 1;
const DEPTH: usize = CONTEXT + 1;
const STATUS: usize = DEPTH + 1;
const FIRST_LOCAL: usize = STATUS + 1;
// Only calls cross function boundaries. On ARM64, BL has a signed
// 26-bit word displacement and conditional branches have 19 bits.
const MAX_FUNCTION: usize = 512 * 1024;
const MAX_CODE: usize = 128 * 1024 * 1024;
const UNSUPPORTED: &str = "program outside the direct generator's supported subset";
type Result<T> = std::result::Result<T, &'static str>;
type Site = (Rc<str>, Span, &'static str);

enum Branch {
    Call,
    Always,
    Zero,
    Nonzero,
    Address,
    NoOverflow,
    Equal,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Word,
    Text,
    List,
}

impl Kind {
    fn of(ty: &Ty) -> Result<Self> {
        match ty {
            Ty::Int | Ty::Bool => Ok(Self::Word),
            Ty::String => Ok(Self::Text),
            Ty::Array(item) if matches!(**item, Ty::Int | Ty::Bool | Ty::String) => Ok(Self::List),
            _ => Err(UNSUPPORTED),
        }
    }
}

#[derive(Default)]
struct Code(Vec<u8>);

impl Code {
    fn patch(&mut self, at: usize) {
        self.patch_to(at, self.0.len());
    }

    fn argument(&mut self, index: usize) {
        if let Some(&reg) = ARGS.get(index) {
            self.copy(reg, A);
        } else {
            self.store(A, SP, index - ARGS.len());
        }
    }

    fn helper(&mut self, address: usize) {
        self.load(ARGS[0], SP, CONTEXT);
        self.host(address);
    }

    fn put(&mut self, base: u8, slot: usize, kind: Kind) {
        if kind == Kind::Word {
            self.store(A, base, slot);
            return;
        }
        self.argument(2);
        self.address(ARGS[1], base, slot);
        self.helper(if kind == Kind::List {
            runtime::move_list as *const () as usize
        } else {
            runtime::assign as *const () as usize
        });
    }
}

#[derive(Default)]
struct Generator<'a> {
    code: Code,
    calls: Vec<(usize, &'a Symbol)>,
    traps: Vec<Site>,
}

pub(super) struct Outcome {
    pub result: std::result::Result<u8, (Rc<str>, Trap)>,
    #[cfg(test)]
    releases: Vec<(String, usize)>,
}

/// Accepts the validated program from package::compile. Check every
/// reachable function before mapping any executable memory.
pub(super) fn run(
    program: &Program,
    output: &mut dyn Write,
) -> std::result::Result<Outcome, String> {
    let entry = program.main.as_ref().unwrap();
    let main = &program.modules[&entry.module].functions[&entry.name];
    if !main.param_modes.is_empty() {
        return Err(UNSUPPORTED.into());
    }
    let mut generator = Generator::default();
    let mut targets = BTreeMap::new();
    let mut runtime = Runtime::new(output);
    let mut literals = BTreeMap::new();
    let mut pending = vec![entry];
    while let Some(symbol) = pending.pop() {
        let key = (&symbol.module, &symbol.name);
        if targets.contains_key(&key) {
            continue;
        }
        let file = &program.modules[&symbol.module];
        let first = literals
            .entry(&symbol.module)
            .or_insert_with(|| runtime.literals(&file.strings));
        let function = &file.functions[&symbol.name];
        let start = generator.function(&symbol.module, function, *first)?;
        if generator.code.0.len() > MAX_CODE {
            return Err("direct generator code limit exceeded".into());
        }
        targets.insert(key, start);
        pending.extend(&function.callees);
    }
    for (at, symbol) in generator.calls {
        generator
            .code
            .patch_to(at, targets[&(&symbol.module, &symbol.name)]);
    }
    let start = targets[&(&entry.module, &entry.name)];
    let mut result = 0;
    // SAFETY: all calls target complete procedures. Main takes only the
    // three hidden arguments. At MAX_CALL_DEPTH, 10,000 calls of at most
    // 4 KiB use less than 40 MiB of the CLI worker's 512 MiB stack.
    let status = unsafe { memory::execute(&generator.code.0, start, &mut runtime, &mut result) }
        .map_err(|error| format!("cannot run generated code: {error}"))?;
    if !runtime.all_released() {
        return Err("direct generator left owned storage alive".into());
    }
    let result = if let Some(error) = runtime.error {
        Err((entry.module.clone(), Trap::Output(error)))
    } else if let Some(id) = status.checked_sub(1) {
        let (module, span, message) = generator.traps[id].clone();
        // A slice can fail on its bounds or a character boundary before
        // reaching the allocation checked at this same source position.
        let message = runtime.slice_error.unwrap_or(message);
        Err((module, Trap::Panic { message, span }))
    } else {
        u8::try_from(result as i32).map_err(|_| {
            (
                entry.module.clone(),
                Trap::Panic {
                    message: PANIC_STATUS,
                    span: main.origin,
                },
            )
        })
    };
    Ok(Outcome {
        result,
        #[cfg(test)]
        releases: runtime.releases,
    })
}

impl<'p> Generator<'p> {
    fn function(&mut self, module: &Rc<str>, f: &'p Function, literals: usize) -> Result<usize> {
        if let Some(ty) = &f.ret {
            Kind::of(ty)?;
        }
        if f.param_modes.len() > MAX_PARAMS {
            return Err(UNSUPPORTED);
        }
        let mut locals = Vec::new();
        let mut owned = Vec::new();
        let mut next = FIRST_LOCAL;
        for (id, local) in f.locals.iter().enumerate() {
            locals.push(next);
            let mode = f.param_modes.get(id);
            match (&local.ty, mode) {
                (Ty::Named(def), None | Some(Mode::Read | Mode::Mut)) => {
                    let fields = def.members.fields();
                    // A borrowed row takes one word. Its field offsets still
                    // need to fit even in a procedure with no callers.
                    if fields.is_empty() || (mode.is_some() && fields.len() > MAX_FRAME / WORD) {
                        return Err(UNSUPPORTED);
                    }
                    for (index, (_, ty)) in fields.iter().enumerate() {
                        match ty {
                            Ty::String if mode.is_none() => owned.push((next + index, Kind::Text)),
                            Ty::Int | Ty::Bool | Ty::String => {}
                            _ => return Err(UNSUPPORTED),
                        }
                    }
                    if mode.is_none() {
                        next += fields.len() - 1;
                    }
                }
                (ty, _) => {
                    let kind = Kind::of(ty)?;
                    if kind != Kind::Word && matches!(mode, None | Some(Mode::Value)) {
                        owned.push((next, kind));
                    }
                }
            }
            next += 1;
            if next > MAX_FRAME / WORD {
                return Err(FRAME_TOO_LARGE);
            }
        }

        let start = self.code.0.len();
        let frame = (next * WORD).next_multiple_of(ALIGNMENT);
        self.code.enter(frame as u32);
        // Touch the new frame immediately so calls cannot skip a guard page.
        self.code.store(ARGS[0], SP, CONTEXT);
        self.code.store(ARGS[1], SP, DEPTH);
        if f.ret.is_some() {
            self.code.store(ARGS[2], SP, RESULT);
        }
        for (i, &slot) in locals.iter().take(f.param_modes.len()).enumerate() {
            let arg = i + HIDDEN;
            if let Some(&reg) = ARGS.get(arg) {
                self.code.store(reg, SP, slot);
            } else {
                // Saved FP and return address precede the incoming stack words.
                self.code.load(A, FP, 2 + arg - ARGS.len());
                self.code.store(A, SP, slot);
            }
        }
        // Save every incoming register before calling helpers. Each text
        // argument owns a reference even when two refer to the same buffer.
        let params = owned.partition_point(|&(slot, _)| slot < FIRST_LOCAL + f.param_modes.len());
        for &(slot, kind) in &owned[..params] {
            if kind == Kind::Text {
                self.code.load(ARGS[1], SP, slot);
                self.code.helper(runtime::retain as *const () as usize);
            }
        }
        self.code.constant(0);
        for &(slot, _) in &owned[params..] {
            self.code.store(A, SP, slot);
        }
        let mut body = Body {
            start,
            code: &mut self.code,
            calls: &mut self.calls,
            traps: &mut self.traps,
            exits: Vec::new(),
            module,
            literals,
            f,
            locals,
        };
        body.statements(&f.body, None)?;
        body.code.constant(0);
        for at in body.exits {
            body.code.patch(at);
        }
        // A panic may skip any number of explicit IR drops. An empty
        // slot is always safe to release, even before initialization.
        self.code.store(A, SP, STATUS);
        for (slot, kind) in owned {
            self.code.constant(0);
            self.code.put(SP, slot, kind);
        }
        self.code.load(A, SP, STATUS);
        self.code.leave();
        if self.code.0.len() - start > MAX_FUNCTION {
            return Err("direct generator function limit exceeded");
        }
        Ok(start)
    }
}

struct Loop {
    start: usize,
    breaks: Vec<usize>,
}

struct Body<'a, 'p> {
    start: usize,
    code: &'a mut Code,
    calls: &'a mut Vec<(usize, &'p Symbol)>,
    traps: &'a mut Vec<Site>,
    exits: Vec<usize>,
    module: &'a Rc<str>,
    literals: usize,
    f: &'p Function,
    locals: Vec<usize>,
}

impl Body<'_, '_> {
    fn require(&mut self, ok: Branch, span: Offset, message: &'static str) {
        let next = self.code.branch(ok);
        self.traps
            .push((self.module.clone(), span.at(self.f.origin), message));
        self.code.constant(self.traps.len() as u32);
        self.exits.push(self.code.branch(Branch::Always));
        self.code.patch(next);
    }

    fn borrowed(&self, id: usize) -> bool {
        matches!(self.f.param_modes.get(id), Some(Mode::Read | Mode::Mut))
    }

    fn pointer(&mut self, reg: u8, id: usize) {
        if self.borrowed(id) {
            self.code.load(reg, SP, self.locals[id]);
        } else {
            self.code.address(reg, SP, self.locals[id]);
        }
    }

    fn operand(&mut self, value: Operand) -> Result<()> {
        match value {
            Operand::Int(n) => self.code.constant(n as u32),
            Operand::Bool(b) => self.code.constant(b.into()),
            Operand::Str(id) => self
                .code
                .constant((self.literals + id).try_into().map_err(|_| UNSUPPORTED)?),
            Operand::Local(id) if !matches!(self.f.locals[id].ty, Ty::Named(_)) => {
                self.code.load(A, SP, self.locals[id]);
                if self.borrowed(id) {
                    self.code.load(A, A, 0);
                }
            }
            Operand::Take(id) if matches!(self.f.locals[id].ty, Ty::Array(_)) => {
                self.code.load(B, SP, self.locals[id]);
                self.code.constant(0);
                self.code.store(A, SP, self.locals[id]);
                self.code.copy(A, B);
            }
            _ => return Err(UNSUPPORTED),
        }
        Ok(())
    }

    fn list(&mut self, place: &Place) -> Result<()> {
        if !place.path.is_empty() {
            return Err(UNSUPPORTED);
        }
        self.operand(Operand::Local(place.root))?;
        self.code.argument(1);
        Ok(())
    }

    // Resolve a place only when it is used. A store's right hand side
    // may have grown or shortened the list since the index was saved.
    fn address(&mut self, root: usize, path: &[Step]) -> Result<(u8, usize, Kind)> {
        let (index, kind) = match (&self.f.locals[root].ty, path) {
            (Ty::Named(def), [Step::Field(i)]) => (*i, Kind::of(&def.members.fields()[*i].1)?),
            (Ty::Array(item), &[Step::Index(index, span)]) => {
                self.operand(Operand::Local(root))?;
                self.code.argument(1);
                self.operand(index)?;
                self.code.argument(2);
                self.code.helper(runtime::element as *const () as usize);
                self.require(Branch::Address, span, PANIC_INDEX);
                self.code.copy(B, A);
                return Ok((B, 0, Kind::of(item)?));
            }
            (ty, []) => (0, Kind::of(ty)?),
            _ => return Err(UNSUPPORTED),
        };
        if self.borrowed(root) {
            self.code.load(B, SP, self.locals[root]);
            Ok((B, index, kind))
        } else {
            Ok((SP, self.locals[root] + index, kind))
        }
    }

    fn store(&mut self, root: usize, path: &[Step]) -> Result<()> {
        let (base, index, kind) = self.address(root, path)?;
        self.code.put(base, index, kind);
        Ok(())
    }

    fn assign(&mut self, dst: usize, value: &Rvalue) -> Result<()> {
        match value {
            Rvalue::Use(op) => self.operand(*op)?,
            Rvalue::Field(Place { root, path }) => {
                let (base, index, _) = self.address(*root, path)?;
                self.code.load(A, base, index);
            }
            Rvalue::EmptyArray(item, _) => {
                self.code.constant((item == &Ty::String).into());
                self.code.argument(1);
                self.code.helper(runtime::empty as *const () as usize);
            }
            Rvalue::Len(place) => {
                self.list(place)?;
                self.code.helper(runtime::length as *const () as usize);
            }
            Rvalue::CopyArray { place, span } => {
                self.list(place)?;
                self.code.helper(runtime::copy_list as *const () as usize);
                self.require(Branch::Nonzero, *span, PANIC_MEMORY);
            }
            Rvalue::Remove { place, index, span } => {
                self.list(place)?;
                self.operand(*index)?;
                self.code.argument(2);
                self.code.address(ARGS[3], SP, STATUS);
                self.code.helper(runtime::remove as *const () as usize);
                self.require(Branch::Nonzero, *span, PANIC_INDEX);
                self.code.load(A, SP, STATUS);
            }
            Rvalue::Struct { fields, .. } => {
                for (i, &op) in fields.iter().enumerate() {
                    self.operand(op)?;
                    self.store(dst, &[Step::Field(i)])?;
                }
                return Ok(());
            }
            Rvalue::Text(op, span) => return self.text(dst, op, *span),
            Rvalue::Call {
                callee: Callee::Fn(id),
                args,
                span,
                ..
            } => {
                return self.call(*id, args, *span, Some(dst));
            }
            Rvalue::Neg { operand, span } => {
                self.operand(*operand)?;
                self.code.negate();
                self.require(Branch::NoOverflow, *span, PANIC_OVERFLOW);
            }
            Rvalue::Not(operand) => {
                self.operand(*operand)?;
                self.code.invert_bool();
            }
            Rvalue::Binary { op, lhs, rhs, span } => {
                self.operand(*rhs)?;
                if matches!(op, BinOp::Div | BinOp::Rem) {
                    self.require(Branch::Nonzero, *span, PANIC_DIVIDE_BY_ZERO);
                }
                self.code.copy(B, A);
                self.operand(*lhs)?;
                match op {
                    BinOp::Add => {
                        self.code.add();
                        self.require(Branch::NoOverflow, *span, PANIC_OVERFLOW);
                    }
                    BinOp::Sub => {
                        self.code.subtract();
                        self.require(Branch::NoOverflow, *span, PANIC_OVERFLOW);
                    }
                    BinOp::Mul => {
                        let fits = self.code.multiply();
                        self.require(fits, *span, PANIC_OVERFLOW);
                    }
                    BinOp::Div => {
                        self.code.divide(false);
                        self.require(Branch::Equal, *span, PANIC_OVERFLOW);
                    }
                    BinOp::Rem => self.code.divide(true),
                    BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Ne => {
                        self.code.compare(*op)
                    }
                }
            }
            _ => return Err(UNSUPPORTED),
        }
        self.store(dst, &[])
    }

    fn text(&mut self, dst: usize, op: &TextOp, span: Offset) -> Result<()> {
        let (helper, args): (*const (), &[_]) = match *op {
            TextOp::FromInt(n) => (runtime::from_int as _, &[n]),
            TextOp::Len(s) => (runtime::len as _, &[s]),
            TextOp::Equal(a, b, _) => (runtime::equal as _, &[a, b]),
            TextOp::Concat(a, b) => (runtime::concat as _, &[a, b]),
            TextOp::Slice(s, start, end) => (runtime::slice as _, &[s, start, end]),
            TextOp::ByteAt(s, index) => {
                self.pointer(ARGS[3], dst);
                (runtime::byte_at as _, &[s, index])
            }
            TextOp::Join(ref place, sep) => {
                self.list(place)?;
                self.operand(sep)?;
                self.code.argument(2);
                (runtime::join as _, &[])
            }
        };
        for (i, &arg) in args.iter().enumerate() {
            self.operand(arg)?;
            self.code.argument(i + 1);
        }
        self.code.helper(helper as usize);
        match op {
            TextOp::ByteAt(..) => {
                self.require(Branch::Nonzero, span, PANIC_INDEX);
                return Ok(());
            }
            TextOp::Equal(_, _, false) => self.code.invert_bool(),
            TextOp::Equal(..) | TextOp::Len(_) => {}
            _ => self.require(Branch::Nonzero, span, PANIC_MEMORY),
        }
        self.store(dst, &[])
    }

    fn call(
        &mut self,
        id: usize,
        args: &[Argument],
        span: Offset,
        result: Option<usize>,
    ) -> Result<()> {
        if args.len() > MAX_PARAMS {
            return Err(UNSUPPORTED);
        }
        // Element lookup calls a helper. Save projected addresses before
        // filling registers or moving any owner. Stack arguments go to
        // lower slots than their saved addresses, so load in order.
        let saved = |i| if i == RESULT { STATUS } else { i };
        for (i, arg) in args.iter().enumerate() {
            if let Argument::Borrow { place, .. } = arg
                && !place.path.is_empty()
            {
                let (base, offset, _) = self.address(place.root, &place.path)?;
                self.code.address(A, base, offset);
                self.code.store(A, SP, saved(i));
            }
        }
        // The current frame counts towards the limit. No global counter
        // needs restoring on early returns or panics.
        self.code.constant(u32::MAX);
        self.code.copy(B, A);
        self.code.load(A, SP, DEPTH);
        self.code.add();
        self.require(Branch::Nonzero, span, PANIC_CALL_DEPTH);
        self.code.argument(1);
        for (i, arg) in args.iter().enumerate() {
            match arg {
                Argument::Value(op) => self.operand(*op)?,
                Argument::Borrow { place, .. } if place.path.is_empty() => {
                    self.pointer(A, place.root)
                }
                Argument::Borrow { .. } => self.code.load(A, SP, saved(i)),
            }
            self.code.argument(i + HIDDEN);
        }
        if let Some(dst) = result {
            self.pointer(ARGS[2], dst);
        } else {
            self.code.address(ARGS[2], SP, STATUS);
        }
        self.code.load(ARGS[0], SP, CONTEXT);
        self.calls
            .push((self.code.branch(Branch::Call), &self.f.callees[id]));
        self.exits.push(self.code.branch(Branch::Nonzero));
        Ok(())
    }

    fn statements(&mut self, body: &[Stmt], mut enclosing: Option<&mut Loop>) -> Result<()> {
        for stmt in body {
            if self.code.0.len() - self.start > MAX_FUNCTION {
                return Err("direct generator function limit exceeded");
            }
            match stmt {
                Stmt::Assign { dst, value } => self.assign(*dst, value)?,
                Stmt::CheckBorrow(place) => {
                    self.address(place.root, &place.path)?;
                }
                Stmt::Push { place, value, span } => {
                    self.list(place)?;
                    self.operand(*value)?;
                    self.code.argument(2);
                    self.code.helper(runtime::push as *const () as usize);
                    self.require(Branch::Nonzero, *span, PANIC_MEMORY);
                }
                Stmt::SetField { place, value } => {
                    let (base, offset, kind) = self.address(place.root, &place.path)?;
                    self.operand(*value)?;
                    self.code.put(base, offset, kind);
                }
                Stmt::Replace { dst, place, next } => {
                    let (base, offset, kind) = self.address(place.root, &place.path)?;
                    self.code.address(ARGS[1], base, offset);
                    self.operand(*next)?;
                    // The old owner goes straight into a fresh temporary.
                    self.code.load(B, ARGS[1], 0);
                    self.code.store(B, SP, self.locals[*dst]);
                    self.code.store(A, ARGS[1], 0);
                    if kind == Kind::Text {
                        self.code.argument(1);
                        self.code.helper(runtime::retain as *const () as usize);
                    }
                }
                Stmt::Drop(id) => {
                    if let Ty::Named(def) = &self.f.locals[*id].ty {
                        for (i, (_, ty)) in def.members.fields().iter().enumerate() {
                            if ty == &Ty::String {
                                self.code.constant(0);
                                self.store(*id, &[Step::Field(i)])?;
                            }
                        }
                    } else if self.f.locals[*id].ty.needs_drop() {
                        self.code.constant(0);
                        self.store(*id, &[])?;
                    }
                }
                // Discarded scalar results may use the status slot. Its
                // value is written only once this procedure is exiting.
                Stmt::Call {
                    callee: Callee::Fn(id),
                    args,
                    span,
                } => self.call(*id, args, *span, None)?,
                Stmt::If {
                    cond,
                    then_body,
                    else_body,
                } => {
                    self.operand(*cond)?;
                    // Loop conditions lower to an empty then arm and a break.
                    if then_body.is_empty() {
                        let skip = self.code.branch(Branch::Nonzero);
                        self.statements(else_body, enclosing.as_deref_mut())?;
                        self.code.patch(skip);
                        continue;
                    }
                    let skip = self.code.branch(Branch::Zero);
                    self.statements(then_body, enclosing.as_deref_mut())?;
                    let end = (!else_body.is_empty()).then(|| self.code.branch(Branch::Always));
                    self.code.patch(skip);
                    if let Some(end) = end {
                        self.statements(else_body, enclosing.as_deref_mut())?;
                        self.code.patch(end);
                    }
                }
                Stmt::Loop(body) => {
                    let mut current = Loop {
                        start: self.code.0.len(),
                        breaks: Vec::new(),
                    };
                    self.statements(body, Some(&mut current))?;
                    let back = self.code.branch(Branch::Always);
                    self.code.patch_to(back, current.start);
                    for at in current.breaks {
                        self.code.patch(at);
                    }
                }
                Stmt::Break => {
                    let current = enclosing.as_deref_mut().expect("break inside loop");
                    current.breaks.push(self.code.branch(Branch::Always));
                }
                Stmt::Continue => {
                    let current = enclosing.as_ref().expect("continue inside loop");
                    let back = self.code.branch(Branch::Always);
                    self.code.patch_to(back, current.start);
                }
                Stmt::Return(value) => {
                    if let Some(value) = value {
                        self.operand(*value)?;
                        self.code.load(B, SP, RESULT);
                        self.code.put(B, 0, Kind::of(self.f.ret.as_ref().unwrap())?);
                    }
                    self.code.constant(0);
                    self.exits.push(self.code.branch(Branch::Always));
                }
                Stmt::Print {
                    values,
                    error: false,
                } if !values.is_empty() => {
                    for (i, &op) in values.iter().enumerate() {
                        let kind = match self.f.operand_ty(op) {
                            Ty::Int => runtime::INT,
                            Ty::String => runtime::TEXT,
                            Ty::Bool => runtime::BOOL,
                            _ => return Err(UNSUPPORTED),
                        };
                        self.code.constant((i + 1 == values.len()).into());
                        self.code.argument(3);
                        self.code.constant(kind);
                        self.code.argument(2);
                        self.operand(op)?;
                        self.code.argument(1);
                        self.code.helper(runtime::print as *const () as usize);
                        self.exits.push(self.code.branch(Branch::Nonzero));
                    }
                }
                _ => return Err(UNSUPPORTED),
            }
        }
        Ok(())
    }
}

#[test]
fn replacement_and_both_exits_release_each_buffer_at_its_last_owner() {
    use std::fs;
    let root = std::env::temp_dir().join(format!("sugu-releases-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::write(
        root.join("edit.sg"),
        include_str!("../../tests/direct/edit.sg"),
    )
    .unwrap();
    let main = include_str!("../../tests/direct/main.sg");
    for (flag, printed) in [("false", 2), ("true", 1)] {
        fs::write(root.join("main.sg"), main.replace("false", flag)).unwrap();
        let program = sugu::package::compile(&root).unwrap();
        let outcome = run(&program, &mut std::io::sink()).unwrap();
        // The old label dies before printing. The temporary dies after
        // the first line. Only the normal return prints a second line.
        assert_eq!(
            outcome.releases,
            [("0".into(), 0), ("36".into(), 1), ("37".into(), printed)]
        );
    }
    fs::remove_dir_all(root).unwrap();
}
