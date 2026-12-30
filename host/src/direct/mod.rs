//! A call passes the runtime, remaining depth and one word per argument.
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
use std::io::{self, Write};
use std::rc::Rc;
use sugu::Span;
use sugu::ir::{
    Argument, BinOp, Callee, Function, Mode, Offset, Operand, PANIC_CALL_DEPTH, PANIC_OVERFLOW,
    Place, Program, Rvalue, Step, Stmt, Symbol, TextOp, Ty,
};

// Leave space for the saved frame pointer and return address in 4 KiB.
// The frame size and every local address fit in ARM64's 12-bit immediate.
const ALIGNMENT: usize = 16;
const WORD: usize = 8;
const MAX_FRAME: usize = 4096 - 2 * WORD;
const FRAME_TOO_LARGE: &str = "direct generator stack frame exceeds 4080 bytes";
// SP points at outgoing stack arguments. Three private words follow them.
const CONTEXT: usize = 16;
const DEPTH: usize = CONTEXT + 1;
const STATUS: usize = DEPTH + 1;
const FIRST_LOCAL: usize = STATUS + 1;
// Even conditional branches can reach across the whole mapping on ARM64.
const MAX_CODE: usize = 512 * 1024;
const UNSUPPORTED: &str = "program outside the direct generator's supported subset";
type Result<T> = std::result::Result<T, &'static str>;
type Site = (Rc<str>, Span, &'static str);

enum Branch {
    Call,
    Always,
    Zero,
    Nonzero,
    NoOverflow,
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
    pub result: io::Result<Option<Site>>,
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
    for (module, file) in &program.modules {
        for (name, function) in &file.functions {
            let start = generator.function(module, function)?;
            targets.insert((module, name), start);
        }
    }
    for (at, symbol) in generator.calls {
        generator
            .code
            .patch_to(at, targets[&(&symbol.module, &symbol.name)]);
    }
    let start = targets[&(&entry.module, &entry.name)];
    let mut runtime = Runtime::new(output);
    // SAFETY: all calls target complete procedures. Main takes only the
    // two hidden arguments. At MAX_CALL_DEPTH, 10,000 calls of at most
    // 4 KiB use less than 40 MiB of the CLI worker's 512 MiB stack.
    let status = unsafe { memory::execute(&generator.code.0, start, &mut runtime) }
        .map_err(|error| format!("cannot run generated code: {error}"))?;
    if !runtime.all_released() {
        return Err("direct generator left owned text alive".into());
    }
    Ok(Outcome {
        result: match runtime.error {
            Some(error) => Err(error),
            None => Ok(status.checked_sub(1).map(|id| generator.traps[id].clone())),
        },
        #[cfg(test)]
        releases: runtime.releases,
    })
}

impl<'p> Generator<'p> {
    fn function(&mut self, module: &Rc<str>, f: &'p Function) -> Result<usize> {
        if f.ret.is_some() || f.param_modes.len() > CONTEXT {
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
                (Ty::String, None) => owned.push(next),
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
        for (i, &slot) in locals.iter().take(f.param_modes.len()).enumerate() {
            let arg = i + 2;
            if let Some(&reg) = ARGS.get(arg) {
                self.code.store(reg, SP, slot);
            } else {
                // Saved FP and return address precede the incoming stack words.
                self.code.load(A, FP, 2 + arg - ARGS.len());
                self.code.store(A, SP, slot);
            }
        }
        self.code.constant(0);
        for &slot in &owned {
            self.code.store(A, SP, slot);
        }
        let mut body = Body {
            code: &mut self.code,
            calls: &mut self.calls,
            traps: &mut self.traps,
            exits: Vec::new(),
            module,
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
        if self.code.0.len() > MAX_CODE {
            return Err("direct generator code limit exceeded");
        }
        Ok(start)
    }
}

struct Loop {
    start: usize,
    breaks: Vec<usize>,
}

struct Body<'a, 'p> {
    code: &'a mut Code,
    calls: &'a mut Vec<(usize, &'p Symbol)>,
    traps: &'a mut Vec<Site>,
    exits: Vec<usize>,
    module: &'a Rc<str>,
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
            Rvalue::Text(TextOp::FromInt(op), _) => {
                self.operand(*op)?;
                self.code.argument(1);
                self.code.helper(runtime::from_int as *const () as usize);
            }
            Rvalue::Binary { op, lhs, rhs, span } => {
                self.operand(*rhs)?;
                self.code.copy(B, A);
                self.operand(*lhs)?;
                match op {
                    BinOp::Add => {
                        self.code.add();
                        self.require(Branch::NoOverflow, *span, PANIC_OVERFLOW);
                    }
                    BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Ne => {
                        self.code.compare(*op)
                    }
                    _ => return Err(UNSUPPORTED),
                }
            }
            _ => return Err(UNSUPPORTED),
        }
        self.store(dst, None)
    }

    fn call(&mut self, id: usize, args: &[Argument], span: Offset) -> Result<()> {
        if args.len() > CONTEXT {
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
            self.code.argument(i + 2);
        }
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
            if self.code.0.len() > MAX_CODE {
                return Err("direct generator code limit exceeded");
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
                Stmt::Call {
                    callee: Callee::Fn(id),
                    args,
                    span,
                } => self.call(*id, args, *span)?,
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
                Stmt::Return(None) => {
                    self.code.constant(0);
                    self.exits.push(self.code.branch(Branch::Always));
                }
                Stmt::Print {
                    values,
                    error: false,
                } if !values.is_empty() => {
                    for (i, &op) in values.iter().enumerate() {
                        let ty = self.f.operand_ty(op);
                        if !matches!(ty, Ty::Int | Ty::String) {
                            return Err(UNSUPPORTED);
                        }
                        self.code.constant((i + 1 == values.len()).into());
                        self.code.argument(3);
                        self.code.constant((ty == Ty::String).into());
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
