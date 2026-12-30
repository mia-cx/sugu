//! First direct backend. A Sugu call passes the runtime followed by one
//! machine word per argument. A nonzero return identifies the failing add.
//! Only a parameterless main calling leaf procedures is supported so far.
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
use std::rc::Rc;
use sugu::Span;
use sugu::ir::{
    Argument, BinOp, Callee, Function, Mode, Operand, Place, Program, Rvalue, Step, Stmt, TextOp,
    Ty,
};

// SP points at outgoing stack arguments. Two private words follow them.
// Fixed frames keep every addressing displacement in range on both targets.
const FRAME: u32 = 2048;
const CONTEXT: usize = 16;
const STATUS: usize = CONTEXT + 1;
const FIRST_LOCAL: usize = STATUS + 1;
// Even conditional branches can reach across the whole mapping on ARM64.
const MAX_CODE: usize = 512 * 1024;
const UNSUPPORTED: &str = "program outside the direct generator's supported subset";
type Result<T> = std::result::Result<T, &'static str>;
type Site = (Rc<str>, Span);

enum Branch {
    Always,
    Zero,
    Nonzero,
    NoOverflow,
}

#[derive(Default)]
struct Code(Vec<u8>);

impl Code {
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
    targets: BTreeMap<(&'a str, &'a str), usize>,
    traps: Vec<Site>,
}

pub(super) struct Outcome {
    pub output: String,
    pub panic: Option<Site>,
    #[cfg(test)]
    releases: Vec<(String, usize)>,
}

/// Accepts the validated program from package::compile. Reject the entire
/// unsupported subset before mapping any executable memory.
pub(super) fn run(program: &Program) -> std::result::Result<Outcome, String> {
    let entry = program.main.as_ref().unwrap();
    let main = &program.modules[&entry.module].functions[&entry.name];
    if !main.param_modes.is_empty() {
        return Err(UNSUPPORTED.into());
    }
    let mut generator = Generator::default();
    for (module, file) in &program.modules {
        for (name, function) in &file.functions {
            if module == &entry.module && name == &entry.name {
                continue;
            }
            if !function.callees.is_empty() {
                return Err(UNSUPPORTED.into());
            }
            let start = generator.function(module, function)?;
            generator.targets.insert((module, name), start);
        }
    }
    let start = generator.function(&entry.module, main)?;
    let mut runtime = Runtime::default();
    // SAFETY: all targets are resolved before use. Main takes just the
    // runtime. Frames are bounded and callees cannot call other Sugu code.
    let status = unsafe { memory::execute(&generator.code.0, start, &mut runtime) }
        .map_err(|error| format!("cannot run generated code: {error}"))?;
    if !runtime.all_released() {
        return Err("direct generator left owned text alive".into());
    }
    let panic = status.checked_sub(1).map(|id| generator.traps[id].clone());
    Ok(Outcome {
        output: runtime.output,
        panic,
        #[cfg(test)]
        releases: runtime.releases,
    })
}

impl Generator<'_> {
    fn function(&mut self, module: &Rc<str>, f: &Function) -> Result<usize> {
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
                    if fields.is_empty() || fields.len() > FRAME as usize / 8 {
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
            if next > FRAME as usize / 8 {
                return Err(UNSUPPORTED);
            }
        }

        let start = self.code.0.len();
        self.code.enter();
        self.code.store(ARGS[0], SP, CONTEXT);
        for (i, &slot) in locals.iter().take(f.param_modes.len()).enumerate() {
            if let Some(&reg) = ARGS.get(i + 1) {
                self.code.store(reg, SP, slot);
            } else {
                // Saved FP and return address precede the incoming stack words.
                self.code.load(A, FP, 2 + i + 1 - ARGS.len());
                self.code.store(A, SP, slot);
            }
        }
        self.code.constant(0);
        for &slot in &owned {
            self.code.store(A, SP, slot);
        }
        let mut body = Body {
            code: &mut self.code,
            targets: &self.targets,
            traps: &mut self.traps,
            exits: Vec::new(),
            module,
            f,
            locals,
        };
        body.statements(&f.body)?;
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

struct Body<'a> {
    code: &'a mut Code,
    targets: &'a BTreeMap<(&'a str, &'a str), usize>,
    traps: &'a mut Vec<Site>,
    exits: Vec<usize>,
    module: &'a Rc<str>,
    f: &'a Function,
    locals: Vec<usize>,
}

impl Body<'_> {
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
            Rvalue::Binary {
                op: BinOp::Add,
                lhs,
                rhs,
                span,
            } => {
                self.operand(*rhs)?;
                self.code.copy(B, A);
                self.operand(*lhs)?;
                self.code.add();
                let ok = self.code.branch(Branch::NoOverflow);
                self.traps
                    .push((self.module.clone(), span.at(self.f.origin)));
                self.code.constant(self.traps.len() as u32);
                self.exits.push(self.code.branch(Branch::Always));
                self.code.patch(ok);
            }
            _ => return Err(UNSUPPORTED),
        }
        self.store(dst, None)
    }

    fn call(&mut self, id: usize, args: &[Argument]) -> Result<()> {
        let symbol = &self.f.callees[id];
        let target = self
            .targets
            .get(&(&symbol.module, &symbol.name))
            .ok_or(UNSUPPORTED)?;
        // Load the lowest registers last. The result register doubles as
        // the first argument on ARM64.
        for (i, arg) in args.iter().enumerate().rev() {
            match arg {
                Argument::Value(op) => self.operand(*op)?,
                Argument::Borrow { place, .. } if place.path.is_empty() => {
                    self.code.address(A, SP, self.locals[place.root]);
                }
                _ => return Err(UNSUPPORTED),
            }
            self.code.argument(i + 1);
        }
        self.code.load(ARGS[0], SP, CONTEXT);
        self.code.call(*target);
        self.exits.push(self.code.branch(Branch::Nonzero));
        Ok(())
    }

    fn statements(&mut self, body: &[Stmt]) -> Result<()> {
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
                    ..
                } => self.call(*id, args)?,
                Stmt::If {
                    cond,
                    then_body,
                    else_body,
                } if else_body.is_empty() => {
                    self.operand(*cond)?;
                    let skip = self.code.branch(Branch::Zero);
                    self.statements(then_body)?;
                    self.code.patch(skip);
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
    for (flag, printed) in [("false", 12), ("true", 6)] {
        fs::write(root.join("main.sg"), main.replace("false", flag)).unwrap();
        let program = sugu::package::compile(&root).unwrap();
        let outcome = run(&program).unwrap();
        // The old label dies before printing. The temporary dies after
        // the first line. Only the normal return prints a second line.
        assert_eq!(
            outcome.releases,
            [("0".into(), 0), ("36".into(), 6), ("37".into(), printed)]
        );
    }
    fs::remove_dir_all(root).unwrap();
}
