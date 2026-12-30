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
    NoOverflow,
    Equal,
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

/// Accepts the validated program from package::compile. Reject the entire
/// unsupported subset before mapping any executable memory.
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
    for (module, file) in &program.modules {
        let literals = runtime.literals(&file.strings);
        for (name, function) in &file.functions {
            let start = generator.function(module, function, literals)?;
            if generator.code.0.len() > MAX_CODE {
                return Err("direct generator code limit exceeded".into());
            }
            targets.insert((module, name), start);
        }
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
        return Err("direct generator left owned text alive".into());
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
        if !matches!(f.ret, None | Some(Ty::Int | Ty::Bool | Ty::String))
            || f.param_modes.len() > MAX_PARAMS
        {
            return Err(UNSUPPORTED);
        }
        let mut locals = Vec::new();
        let mut owned = Vec::new();
        let mut next = FIRST_LOCAL;
        for (id, local) in f.locals.iter().enumerate() {
            locals.push(next);
            let mode = f.param_modes.get(id);
            match (&local.ty, mode) {
                (Ty::Int | Ty::Bool, None | Some(Mode::Value)) => {}
                (Ty::String, None | Some(Mode::Value)) => owned.push(next),
                (Ty::Named(def), None | Some(Mode::Read | Mode::Mut)) => {
                    let fields = def.members.fields();
                    // A borrowed row takes one word. Its field offsets still
                    // need to fit even in a procedure with no callers.
                    if fields.is_empty() || (mode.is_some() && fields.len() > MAX_FRAME / WORD) {
                        return Err(UNSUPPORTED);
                    }
                    for (index, (_, ty)) in fields.iter().enumerate() {
                        match ty {
                            Ty::String if mode.is_none() => owned.push(next + index),
                            Ty::Int | Ty::Bool | Ty::String => {}
                            _ => return Err(UNSUPPORTED),
                        }
                    }
                    if mode.is_none() {
                        next += fields.len() - 1;
                    }
                }
                _ => return Err(UNSUPPORTED),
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
        let params = owned.partition_point(|&slot| slot < FIRST_LOCAL + f.param_modes.len());
        for &slot in &owned[..params] {
            self.code.load(ARGS[1], SP, slot);
            self.code.helper(runtime::retain as *const () as usize);
        }
        self.code.constant(0);
        for &slot in &owned[params..] {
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
        // text slot is always safe to release, even before initialization.
        self.code.store(A, SP, STATUS);
        for slot in owned {
            self.code.constant(0);
            self.code.address(ARGS[1], SP, slot);
            self.code.argument(2);
            self.code.helper(runtime::assign as *const () as usize);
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

    fn operand(&mut self, value: Operand) -> Result<()> {
        match value {
            Operand::Int(n) => self.code.constant(n as u32),
            Operand::Bool(b) => self.code.constant(b.into()),
            Operand::Str(id) => self
                .code
                .constant((self.literals + id).try_into().map_err(|_| UNSUPPORTED)?),
            Operand::Local(id) if !matches!(self.f.locals[id].ty, Ty::Named(_)) => {
                self.code.load(A, SP, self.locals[id]);
            }
            _ => return Err(UNSUPPORTED),
        }
        Ok(())
    }

    // The address is either in this frame or relative to a borrowed struct.
    fn address(&mut self, root: usize, field: Option<usize>) -> Result<(u8, usize, bool)> {
        let local = self.locals[root];
        match (&self.f.locals[root].ty, field) {
            (Ty::Named(def), Some(i)) => {
                let text = def.members.fields()[i].1 == Ty::String;
                if root < self.f.param_modes.len() {
                    self.code.load(B, SP, local);
                    Ok((B, i, text))
                } else {
                    Ok((SP, local + i, text))
                }
            }
            (Ty::Named(_), _) | (_, Some(_)) => Err(UNSUPPORTED),
            (ty, None) => Ok((SP, local, ty == &Ty::String)),
        }
    }

    fn store(&mut self, root: usize, field: Option<usize>) -> Result<()> {
        let (base, index, text) = self.address(root, field)?;
        if text {
            self.code.argument(2);
            self.code.address(ARGS[1], base, index);
            self.code.helper(runtime::assign as *const () as usize);
        } else {
            self.code.store(A, base, index);
        }
        Ok(())
    }

    fn assign(&mut self, dst: usize, value: &Rvalue) -> Result<()> {
        match value {
            Rvalue::Use(op) => self.operand(*op)?,
            Rvalue::Field(Place { root, path }) => {
                let [Step::Field(i)] = path.as_slice() else {
                    return Err(UNSUPPORTED);
                };
                let (base, index, _) = self.address(*root, Some(*i))?;
                self.code.load(A, base, index);
            }
            Rvalue::Struct { fields, .. } => {
                for (i, &op) in fields.iter().enumerate() {
                    self.operand(op)?;
                    self.store(dst, Some(i))?;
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
                return self.call(*id, args, *span, self.locals[dst]);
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
        self.store(dst, None)
    }

    fn text(&mut self, dst: usize, op: &TextOp, span: Offset) -> Result<()> {
        let (helper, args): (*const (), &[_]) = match *op {
            TextOp::FromInt(n) => (runtime::from_int as _, &[n]),
            TextOp::Len(s) => (runtime::len as _, &[s]),
            TextOp::Equal(a, b, _) => (runtime::equal as _, &[a, b]),
            TextOp::Concat(a, b) => (runtime::concat as _, &[a, b]),
            TextOp::Slice(s, start, end) => (runtime::slice as _, &[s, start, end]),
            TextOp::ByteAt(s, index) => {
                self.code.address(ARGS[3], SP, self.locals[dst]);
                (runtime::byte_at as _, &[s, index])
            }
            TextOp::Join(..) => return Err(UNSUPPORTED),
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
        self.store(dst, None)
    }

    fn call(&mut self, id: usize, args: &[Argument], span: Offset, result: usize) -> Result<()> {
        if args.len() > MAX_PARAMS {
            return Err(UNSUPPORTED);
        }
        // Load the lowest registers last. The result register doubles as
        // the first argument on ARM64.
        for (i, arg) in args.iter().enumerate().rev() {
            match arg {
                Argument::Value(op) => self.operand(*op)?,
                Argument::Borrow { place, .. } if place.path.is_empty() => {
                    let slot = self.locals[place.root];
                    if place.root < self.f.param_modes.len() {
                        self.code.load(A, SP, slot);
                    } else {
                        self.code.address(A, SP, slot);
                    }
                }
                _ => return Err(UNSUPPORTED),
            }
            self.code.argument(i + HIDDEN);
        }
        self.code.address(ARGS[2], SP, result);
        // The current frame counts towards the limit. No global counter
        // needs restoring on early returns or panics.
        self.code.constant(u32::MAX);
        self.code.copy(B, A);
        self.code.load(A, SP, DEPTH);
        self.code.add();
        self.require(Branch::Nonzero, span, PANIC_CALL_DEPTH);
        self.code.argument(1);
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
                Stmt::SetField { place, value } => {
                    let [Step::Field(i)] = place.path.as_slice() else {
                        return Err(UNSUPPORTED);
                    };
                    self.operand(*value)?;
                    self.store(place.root, Some(*i))?;
                }
                Stmt::Drop(id) => {
                    if let Ty::Named(def) = &self.f.locals[*id].ty {
                        for (i, (_, ty)) in def.members.fields().iter().enumerate() {
                            if ty == &Ty::String {
                                self.code.constant(0);
                                self.store(*id, Some(i))?;
                            }
                        }
                    } else if self.f.locals[*id].ty == Ty::String {
                        self.code.constant(0);
                        self.store(*id, None)?;
                    }
                }
                // Discarded scalar results may use the status slot. Its
                // value is written only once this procedure is exiting.
                Stmt::Call {
                    callee: Callee::Fn(id),
                    args,
                    span,
                } => self.call(*id, args, *span, STATUS)?,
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
                        if self.f.ret == Some(Ty::String) {
                            // Retain the answer in the caller before releasing
                            // this frame, including a returned parameter.
                            self.code.argument(2);
                            self.code.load(ARGS[1], SP, RESULT);
                            self.code.helper(runtime::assign as *const () as usize);
                        } else {
                            self.code.load(B, SP, RESULT);
                            self.code.store(A, B, 0);
                        }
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
