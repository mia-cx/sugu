//! Reference interpreter over validated IR.
//!
//! Execution keeps calls, locals, and block cursors in heap vectors, so Sugu
//! call and block nesting never consumes the host thread's stack. Each call
//! into the interpreter starts with fresh stacks, fuel, and call depth.

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::rc::Rc;

use crate::diag::Span;
use crate::ir::{
    Argument, BinOp, Callee, Function, HostId, HostSig, LocalId, MAX_CALL_DEPTH, Mode, Operand,
    PANIC_CALL_DEPTH, PANIC_DIVIDE_BY_ZERO, PANIC_OVERFLOW, PANIC_STACK, Place, Program, Rvalue,
    Stmt, Ty,
};

/// Why a run stopped early.
pub enum Trap {
    Panic {
        message: &'static str,
        span: Span,
    },
    /// The run used up its fuel before finishing.
    OutOfFuel,
    /// A host function returned an error from the call at `span`.
    Host {
        host: HostId,
        message: String,
        span: Span,
    },
    Output(io::Error),
}

/// A runtime value. Strings are shared rather than indexed, so a string
/// outlives the program whose literal or host call produced it.
#[derive(Clone, PartialEq, Eq)]
pub enum Value {
    Int(i32),
    Bool(bool),
    Str(Rc<str>),
    Struct(Box<[Value]>),
    /// Only in parameter slots. Points directly to the owning frame.
    Ref(Place),
    /// A transfer emptied this local. A later assignment can fill it again.
    Moved,
}

/// Runs a host function. Arguments match its signature; the result must too.
pub type HostCall<'h> = dyn FnMut(HostId, Vec<Value>) -> Result<Option<Value>, String> + 'h;

/// Everything a run reaches outside the program.
pub struct Env<'e> {
    /// Receives `print` output.
    pub out: &'e mut dyn Write,
    pub host: &'e mut HostCall<'e>,
    /// Statements and loop iterations the run may execute; `None` is
    /// unlimited.
    pub fuel: Option<u64>,
}

/// Resolves symbolic calls once, including cycles. Only the interpreter
/// uses this numbering. Each embedded script keeps it between calls.
pub(crate) struct Executable {
    names: BTreeMap<Rc<str>, BTreeMap<Rc<str>, usize>>,
    functions: Vec<LinkedFunction>,
    pub hosts: Vec<HostSig>,
}

pub(crate) struct LinkedFunction {
    pub code: Function,
    path: Rc<str>,
    strings: Rc<[Rc<str>]>,
    targets: Vec<usize>,
    /// The memory one call takes.
    size: usize,
}

/// The memory that active calls may take together, so that deep calls with large
/// structs end in a panic as they do natively, and not in a full machine.
const STACK: usize = 64 << 20;

/// The memory a value takes here, which is much more than its native layout.
fn memory(ty: &Ty) -> usize {
    let inside = match ty {
        Ty::Struct(def) => def.fields.iter().map(|(_, ty)| memory(ty)).sum(),
        Ty::Int | Ty::Bool | Ty::String => 0,
    };
    size_of::<Value>() + inside
}

/// The memory one call of a function takes.
fn call_memory(code: &Function) -> usize {
    let modes = code.param_modes.iter().map(Some);
    let locals = code.locals.iter().zip(modes.chain(std::iter::repeat(None)));
    let locals = locals.map(|(local, mode)| match mode {
        // A borrowed parameter is a reference, whatever it points to.
        Some(Mode::Read | Mode::Mut) => size_of::<Value>(),
        _ => memory(&local.ty),
    });
    size_of::<Call>() + locals.sum::<usize>()
}

impl Executable {
    pub fn link(program: Program) -> Self {
        let mut names = BTreeMap::new();
        let mut functions = Vec::new();
        for (path, module) in program.modules {
            let mut ids = BTreeMap::new();
            let strings: Rc<[Rc<str>]> = module.strings.into();
            for (name, code) in module.functions {
                ids.insert(name, functions.len());
                functions.push(LinkedFunction {
                    size: call_memory(&code),
                    code,
                    path: path.clone(),
                    strings: strings.clone(),
                    targets: Vec::new(),
                });
            }
            names.insert(path, ids);
        }
        for function in &mut functions {
            function.targets = std::mem::take(&mut function.code.callees)
                .into_iter()
                .map(|symbol| names[&symbol.module][&symbol.name])
                .collect();
        }
        Self {
            names,
            functions,
            hosts: program.hosts,
        }
    }

    /// The names of the module and function for each number in `ran`.
    pub fn named(&self, ran: &[bool]) -> Vec<(Rc<str>, Rc<str>)> {
        let of = |(path, names): (&Rc<str>, &BTreeMap<Rc<str>, usize>)| {
            let ran = names.iter().filter(|(_, id)| ran[**id]);
            ran.map(|(name, _)| (path.clone(), name.clone()))
                .collect::<Vec<_>>()
        };
        self.names.iter().flat_map(of).collect()
    }

    /// Every function with its module, name and place in the source.
    pub fn all(&self) -> impl Iterator<Item = (&Rc<str>, &Rc<str>, Span)> {
        self.names.iter().flat_map(|(path, names)| {
            let place = |id: &usize| self.functions[*id].code.origin;
            names.iter().map(move |(name, id)| (path, name, place(id)))
        })
    }

    /// Puts other code in place of a function with the same signature. Its text
    /// literals are its own, so the rest of its module keeps theirs.
    pub fn replace(
        &mut self,
        module: &str,
        name: &str,
        mut code: Function,
        strings: Vec<Rc<str>>,
    ) -> LinkedFunction {
        let targets = std::mem::take(&mut code.callees)
            .into_iter()
            .map(|symbol| self.names[&symbol.module][&symbol.name])
            .collect();
        let function = LinkedFunction {
            size: call_memory(&code),
            code,
            path: module.into(),
            strings: strings.into(),
            targets,
        };
        self.restore(module, name, function)
    }

    /// Puts back what `replace` returned. Returns what stood there.
    pub fn restore(
        &mut self,
        module: &str,
        name: &str,
        function: LinkedFunction,
    ) -> LinkedFunction {
        let id = self.names[module][name];
        std::mem::replace(&mut self.functions[id], function)
    }

    pub fn function(&self, module: &str, name: &str) -> Option<&LinkedFunction> {
        self.names[module].get(name).map(|id| &self.functions[*id])
    }
}

/// Runs `main` with unlimited fuel and no hosts. A failure identifies the
/// active module so the caller can report the correct source file.
pub fn run(mut program: Program, out: &mut dyn Write) -> Result<(), (Rc<str>, Trap)> {
    let main = program
        .main
        .take()
        .expect("the CLI compiles programs with `main`");
    let program = Executable::link(program);
    let entry = program
        .function(&main.module, &main.name)
        .expect("validated main");
    let mut no_hosts = |_, _| unreachable!("the CLI registers no host functions");
    let env = Env {
        out,
        host: &mut no_hosts,
        fuel: None,
    };
    call(&program, entry, Vec::new(), env).map(|_| ())
}

/// What a call returns, or why it stopped and in which module.
pub(crate) type Returned = Result<Option<Value>, (Rc<str>, Trap)>;

/// Calls `func` in its defining module with arguments matching its parameters.
pub(crate) fn call(
    program: &Executable,
    func: &LinkedFunction,
    args: Vec<Value>,
    env: Env,
) -> Returned {
    trace(program, func, args, env, false).returned
}

/// How a call went.
pub(crate) struct Traced {
    pub returned: Returned,
    /// The fuel that is left.
    pub fuel: Option<u64>,
    /// Which functions ran, by their number in the program. Empty unless asked for.
    pub ran: Vec<bool>,
}

pub(crate) fn trace(
    program: &Executable,
    func: &LinkedFunction,
    args: Vec<Value>,
    env: Env,
    watch: bool,
) -> Traced {
    let mut interp = Interp {
        program,
        env,
        locals: Vec::new(),
        calls: Vec::new(),
        control: Vec::new(),
        ran: vec![false; if watch { program.functions.len() } else { 0 }],
        stack: 0,
    };
    if func.size > STACK {
        // Not even one call fits, so nothing runs.
        let error = panic(PANIC_STACK, func.code.origin);
        return Traced {
            returned: Err((func.path.clone(), error)),
            fuel: interp.env.fuel,
            ran: interp.ran,
        };
    }
    let base = interp.enter(func, None);
    for (slot, arg) in interp.locals[base..].iter_mut().zip(args) {
        *slot = arg;
    }
    let returned = interp.execute().map_err(|error| {
        let active = interp.calls.last().expect("a trap has an active call");
        (active.function.path.clone(), error)
    });
    Traced {
        returned,
        fuel: interp.env.fuel,
        ran: interp.ran,
    }
}

struct Call<'a> {
    function: &'a LinkedFunction,
    locals_base: usize,
    control_base: usize,
    stack_base: usize,
    /// Absolute slot in the caller, or `None` when the result is discarded.
    dst: Option<usize>,
}

struct Block<'a> {
    stmts: &'a [Stmt],
    next: usize,
    repeat: bool,
}

struct Interp<'a, 'e> {
    program: &'a Executable,
    env: Env<'e>,
    /// Contiguous local slots for active calls, reclaimed on return.
    locals: Vec<Value>,
    /// Active calls, counting the entry call; no tail-call elision at the
    /// depth limit.
    calls: Vec<Call<'a>>,
    control: Vec<Block<'a>>,
    /// Which functions were called, by their number in the program.
    ran: Vec<bool>,
    /// The memory of all active calls, by `LinkedFunction::size`.
    stack: usize,
}

impl<'a> Interp<'a, '_> {
    /// Pushes a call with zeroed locals and returns where they
    /// start.
    fn enter(&mut self, function: &'a LinkedFunction, dst: Option<usize>) -> usize {
        let locals_base = self.locals.len();
        let stack_base = self.stack;
        self.stack += function.size;
        self.locals
            .extend(function.code.locals.iter().map(|local| match local.ty {
                Ty::Int => Value::Int(0),
                Ty::Bool => Value::Bool(false),
                Ty::String => Value::Str(Rc::from("")),
                Ty::Struct(_) => Value::Struct(Box::default()),
            }));
        self.calls.push(Call {
            function,
            locals_base,
            control_base: self.control.len(),
            stack_base,
            dst,
        });
        self.control.push(Block {
            stmts: &function.code.body,
            next: 0,
            repeat: false,
        });
        locals_base
    }

    /// Ends the active call. Returns the value when nothing in the program
    /// receives it: the entry call's result, or a discarded one.
    fn leave(&mut self, value: Option<Value>) -> Option<Value> {
        let call = self.calls.pop().expect("an active call");
        self.stack = call.stack_base;
        // Return skips all pending branches and loops in this call, while its
        // caller's cursor already points to the statement after the call.
        self.control.truncate(call.control_base);
        self.locals.truncate(call.locals_base);
        let Some(dst) = call.dst else {
            return value;
        };
        *slot_mut(&mut self.locals, dst) = value.expect("the validator requires a return value");
        None
    }

    fn execute(&mut self) -> Result<Option<Value>, Trap> {
        loop {
            let call = self.calls.last().expect("an active call");
            let base = call.locals_base;
            let control_base = call.control_base;
            let block = self.control.last_mut().expect("an active block");
            let Some(stmt) = block.stmts.get(block.next) else {
                if block.repeat {
                    // Reuse the loop cursor: iterations do not grow the stack.
                    // Charging the iteration bounds even a loop with no body.
                    spend(&mut self.env.fuel)?;
                    block.next = 0;
                } else {
                    self.control.pop();
                    if self.control.len() == control_base {
                        let value = self.leave(None);
                        if self.calls.is_empty() {
                            return Ok(value);
                        }
                    }
                }
                continue;
            };
            block.next += 1;
            spend(&mut self.env.fuel)?;
            let locals = Slots {
                locals: &self.locals,
                base,
                strings: &call.function.strings,
            };
            let origin = call.function.code.origin;
            match stmt {
                Stmt::Assign {
                    dst,
                    value: Rvalue::Call { callee, args, span },
                } => self.invoke(callee, args, span.at(origin), Some(*dst))?,
                Stmt::Assign { dst, value } => {
                    let result = match value {
                        Rvalue::Use(op) => {
                            consume(&mut self.locals, base, &call.function.strings, *op)
                        }
                        Rvalue::Struct { fields, .. } => Value::Struct(
                            fields
                                .iter()
                                .map(|op| {
                                    consume(&mut self.locals, base, &call.function.strings, *op)
                                })
                                .collect(),
                        ),
                        _ => rvalue(locals, value, origin)?,
                    };
                    *slot_mut(&mut self.locals, base + *dst) = result;
                }
                Stmt::SetField { place, value } => {
                    let value = consume(&mut self.locals, base, &call.function.strings, *value);
                    let root = slot_mut(&mut self.locals, base + place.root);
                    *root.project_mut(&place.path) = value;
                }
                Stmt::Replace { dst, place, next } => {
                    let value = consume(&mut self.locals, base, &call.function.strings, *next);
                    let root = slot_mut(&mut self.locals, base + place.root);
                    let old = std::mem::replace(root.project_mut(&place.path), value);
                    self.locals[base + dst] = old;
                }
                Stmt::Call { callee, args, span } => {
                    self.invoke(callee, args, span.at(origin), None)?
                }
                Stmt::Print(values) => {
                    for (i, operand) in values.iter().enumerate() {
                        if i > 0 {
                            self.env.out.write_all(b" ").map_err(Trap::Output)?;
                        }
                        match read(locals, *operand) {
                            Value::Moved | Value::Struct(_) | Value::Ref(_) => {
                                unreachable!("only scalars reach print")
                            }
                            Value::Int(n) => write!(self.env.out, "{n}"),
                            Value::Bool(b) => write!(self.env.out, "{b}"),
                            Value::Str(text) => self.env.out.write_all(text.as_bytes()),
                        }
                        .map_err(Trap::Output)?;
                    }
                    self.env.out.write_all(b"\n").map_err(Trap::Output)?;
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
                    // The first iteration costs fuel like every later one.
                    spend(&mut self.env.fuel)?;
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
                    let value = value.map(|operand| {
                        consume(&mut self.locals, base, &call.function.strings, operand)
                    });
                    let value = self.leave(value);
                    if self.calls.is_empty() {
                        return Ok(value);
                    }
                }
            }
        }
    }

    fn invoke(
        &mut self,
        callee: &Callee,
        args: &[Argument],
        span: Span,
        dst: Option<LocalId>,
    ) -> Result<(), Trap> {
        if self.calls.len() >= MAX_CALL_DEPTH as usize {
            return Err(panic(PANIC_CALL_DEPTH, span));
        }
        let caller = self.calls.last().expect("an active caller");
        let caller_base = caller.locals_base;
        let strings = &caller.function.strings;
        let dst = dst.map(|dst| caller_base + dst);
        match callee {
            Callee::Fn(index) => {
                let target = caller.function.targets[*index];
                let function = &self.program.functions[target];
                // A reborrow keeps the full path back to the original owner.
                let path_bytes: usize = args
                    .iter()
                    .map(|arg| {
                        let Argument::Borrow { place, .. } = arg else {
                            return 0;
                        };
                        let inherited = match &self.locals[caller_base + place.root] {
                            Value::Ref(owner) => owner.path.len(),
                            _ => 0,
                        };
                        (inherited + place.path.len()) * size_of::<usize>()
                    })
                    .sum();
                if self.stack + function.size + path_bytes > STACK {
                    return Err(panic(PANIC_STACK, span));
                }
                if let Some(ran) = self.ran.get_mut(target) {
                    *ran = true;
                }
                let callee_base = self.enter(function, dst);
                self.stack += path_bytes;
                // Arguments are already lowered operands. Read caller slots
                // even when growing the shared vector relocated it.
                for (index, arg) in args.iter().enumerate() {
                    let caller = Slots {
                        locals: &self.locals[..callee_base],
                        base: caller_base,
                        strings,
                    };
                    self.locals[callee_base + index] = match arg {
                        Argument::Value(value) => {
                            consume(&mut self.locals, caller_base, strings, *value)
                        }
                        Argument::Borrow { place, .. } => {
                            let slot = caller_base + place.root;
                            let (root, prefix) = match &caller.locals[slot] {
                                Value::Ref(owner) => (owner.root, owner.path.as_slice()),
                                _ => (slot, &[][..]),
                            };
                            let path = [prefix, &place.path].concat();
                            Value::Ref(Place { root, path })
                        }
                    };
                }
            }
            Callee::Host(host) => {
                let caller = Slots {
                    locals: &self.locals,
                    base: caller_base,
                    strings,
                };
                let args = args.iter().map(|arg| read(caller, arg.value())).collect();
                let result = (self.env.host)(*host, args).map_err(|message| Trap::Host {
                    host: *host,
                    message,
                    span,
                })?;
                if let Some(dst) = dst {
                    *slot_mut(&mut self.locals, dst) =
                        result.expect("the host returns its declared type");
                }
            }
        }
        Ok(())
    }
}

/// Charges one unit of fuel, failing when none is left.
fn spend(fuel: &mut Option<u64>) -> Result<(), Trap> {
    match fuel {
        None => Ok(()),
        Some(0) => Err(Trap::OutOfFuel),
        Some(left) => {
            *left -= 1;
            Ok(())
        }
    }
}

fn rvalue(locals: Slots, rvalue: &Rvalue, origin: Span) -> Result<Value, Trap> {
    Ok(match rvalue {
        Rvalue::Use(_) | Rvalue::Struct { .. } => unreachable!("assignments consume their inputs"),
        Rvalue::Field(place) => locals.get(place.root).project(&place.path).clone(),
        Rvalue::Binary { op, lhs, rhs, span } => binary(
            *op,
            &read(locals, *lhs),
            &read(locals, *rhs),
            span.at(origin),
        )?,
        Rvalue::Neg { operand, span } => {
            let n = int(&read(locals, *operand));
            Value::Int(
                n.checked_neg()
                    .ok_or_else(|| panic(PANIC_OVERFLOW, span.at(origin)))?,
            )
        }
        Rvalue::Not(operand) => Value::Bool(read(locals, *operand) != Value::Bool(true)),
        Rvalue::Call { .. } => unreachable!("calls suspend in the execution loop"),
    })
}

fn binary(op: BinOp, lhs: &Value, rhs: &Value, span: Span) -> Result<Value, Trap> {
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

/// What an operand can name: the active call's locals and its module's
/// string literals.
#[derive(Clone, Copy)]
struct Slots<'s> {
    locals: &'s [Value],
    base: usize,
    strings: &'s [Rc<str>],
}

impl Value {
    fn project(&self, path: &[usize]) -> &Self {
        let mut value = self;
        for &index in path {
            let Value::Struct(fields) = value else {
                unreachable!("validated field path")
            };
            value = &fields[index];
        }
        value
    }

    fn project_mut(&mut self, path: &[usize]) -> &mut Self {
        let mut value = self;
        for &index in path {
            let Value::Struct(fields) = value else {
                unreachable!("validated field path")
            };
            value = &mut fields[index];
        }
        value
    }
}

impl Slots<'_> {
    fn get(&self, id: LocalId) -> &Value {
        match &self.locals[self.base + id] {
            Value::Ref(owner) => self.locals[owner.root].project(&owner.path),
            value => value,
        }
    }
}

fn slot_mut(locals: &mut [Value], id: usize) -> &mut Value {
    // A reference always points into an earlier frame.
    let (owners, slots) = locals.split_at_mut(id);
    match &mut slots[0] {
        Value::Ref(owner) => owners[owner.root].project_mut(&owner.path),
        value => value,
    }
}

/// Take the owner's actual allocation instead of cloning its fields.
fn consume(locals: &mut [Value], base: usize, strings: &[Rc<str>], operand: Operand) -> Value {
    if let Operand::Take(id) = operand {
        let value = std::mem::replace(&mut locals[base + id], Value::Moved);
        assert!(
            !matches!(value, Value::Moved | Value::Ref(_)),
            "invalid move"
        );
        return value;
    }
    read(
        Slots {
            locals,
            base,
            strings,
        },
        operand,
    )
}

fn read(slots: Slots, operand: Operand) -> Value {
    match operand {
        Operand::Take(_) => unreachable!("move in a read-only operation"),
        Operand::Local(id) => slots.get(id).clone(),
        Operand::Int(n) => Value::Int(n),
        Operand::Bool(b) => Value::Bool(b),
        Operand::Str(id) => Value::Str(Rc::clone(&slots.strings[id])),
    }
}

fn int(value: &Value) -> i32 {
    match value {
        Value::Int(n) => *n,
        Value::Bool(_) | Value::Str(_) | Value::Struct(_) | Value::Ref(_) | Value::Moved => {
            unreachable!("the validator checks operand types")
        }
    }
}

fn panic(message: &'static str, span: Span) -> Trap {
    Trap::Panic { message, span }
}
