//! Reference interpreter over validated IR.
//!
//! Execution keeps calls, locals, and block cursors in heap vectors, so Sugu
//! call and block nesting never consumes the host thread's stack. Each call
//! into the interpreter starts with fresh stacks, fuel, and call depth.

#[cfg(unix)]
mod disk;
mod files;
mod held;
mod input;
mod map;
#[cfg(unix)]
mod processes;
mod programs;
mod text;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(unix)]
pub use disk::Folder;
pub use files::{
    Entry, EntryKind, FileError, LARGEST_FILE, ListError, WriteError, WriteMode, listing, too_large,
};
use files::{Expected, ExpectedCall, Provided};
pub use held::Held;
pub use input::{Input, ReadError, text as valid_text};
use map::Map;
#[cfg(unix)]
pub use processes::{
    Programs, find as find_program, lies_in, remember_endings, runs as is_program,
};
pub use programs::{LARGEST_OUTPUT, MOST_ARGUMENTS, Ran, RunError};
use text::Text;
pub use text::{encode, longest_text};

use crate::diag::Span;
use crate::ir::{
    Argument, BinOp, Callee, FloatOp, Function, HostId, HostSig, LocalId, MAX_CALL_DEPTH,
    MatchMode, Mode, Module, Operand, PANIC_CALL_DEPTH, PANIC_DIVIDE_BY_ZERO, PANIC_FLOAT,
    PANIC_INDEX, PANIC_INPUT, PANIC_MEMORY, PANIC_OVERFLOW, PANIC_ROOT, PANIC_STACK, PANIC_STATUS,
    Place, Program, Rvalue, Step, Stmt, Ty,
};

/// The direct backend stores values in a separate buffer indexed by tree slot.
#[cfg(feature = "direct")]
pub type MapSlots = Map<usize, ()>;

/// Why a run stopped early.
pub enum Trap {
    Panic {
        message: &'static str,
        span: Span,
    },
    /// The run used up its fuel before finishing.
    OutOfFuel,
    /// The embedding host asked the call to stop.
    Cancelled,
    /// A host function returned an error from the call at `span`.
    Host {
        host: HostId,
        message: String,
        span: Span,
    },
    Output(io::Error),
}

/// A binary64 number. In a script it is neither infinite nor "not a number".
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Finite(f64);

impl Finite {
    /// Zero loses its sign, since a program has no way to see one.
    pub fn new(value: f64) -> Option<Self> {
        value.is_finite().then_some(Self(value + 0.0))
    }

    /// What a host gives. [`Value::finite`] tells whether a script may have it.
    pub fn unchecked(value: f64) -> Self {
        Self(value + 0.0)
    }

    pub fn get(self) -> f64 {
        self.0
    }
}

/// A runtime value. Strings are shared rather than indexed, so a string
/// outlives the program whose literal or host call produced it.
#[derive(Clone, PartialEq)]
pub enum Value {
    Int(i32),
    Float(Finite),
    Bool(bool),
    Str(Text),
    Struct(Box<[Value]>),
    Variant {
        tag: usize,
        value: Option<Box<Value>>,
    },
    Array(Box<Array>),
    Map(Box<Map>),
    /// Belongs to the host. Only a call to the host has a second reference for its time.
    Held(Rc<Held>),
    /// Only in parameter slots. Points directly to the owning frame.
    Ref(Place),
    /// A transfer emptied this local. A later assignment can fill it again.
    Moved,
}

impl Value {
    /// Whether a script may have this value of a host.
    pub fn finite(&self) -> bool {
        match self {
            Self::Float(n) => n.0.is_finite(),
            Self::Variant { value, .. } => value.as_deref().is_none_or(Self::finite),
            _ => true,
        }
    }
}

/// Default budget for arrays, maps and computed text per call, separate from the stack.
pub const DEFAULT_HEAP_LIMIT: usize = 64 << 20;

/// Bytes charged in addition to the UTF-8 data of each nonempty computed string.
pub const TEXT_BUFFER_OVERHEAD: usize = text::BUFFER_OVERHEAD;

#[derive(PartialEq)]
pub struct Array {
    items: Vec<Value>,
    remaining: Rc<Cell<usize>>,
    item_bytes: usize,
}

impl Clone for Array {
    fn clone(&self) -> Self {
        unreachable!("an array has only one owner")
    }
}

impl Drop for Array {
    fn drop(&mut self) {
        self.remaining
            .set(self.remaining.get() + self.items.capacity() * self.item_bytes);
    }
}

impl Array {
    fn new(item: &Ty, remaining: &Rc<Cell<usize>>) -> Self {
        Self {
            items: Vec::new(),
            remaining: remaining.clone(),
            item_bytes: memory(item),
        }
    }

    /// The caller has checked that the returned array contains only integers.
    pub(crate) fn integers(&self) -> Vec<i32> {
        self.items.iter().map(int).collect()
    }

    /// Both representations are live during transfer. The receiver builds an
    /// array of exactly this length under the same limit, so that fits too.
    pub(crate) fn transfer(&self, span: Span) -> Result<Vec<i32>, Trap> {
        if self.items.len() > self.remaining.get() / size_of::<i32>() {
            return Err(panic(PANIC_MEMORY, span));
        }
        Ok(self.integers())
    }

    /// Both growth and an explicit copy start with a full buffer.
    fn reserve(&mut self, next: usize, span: Span) -> Result<(), Trap> {
        let cap = self.items.capacity();
        let failed = || panic(PANIC_MEMORY, span);
        if cap >= next || next - cap > self.remaining.get() / self.item_bytes {
            return Err(failed());
        }
        self.items
            .try_reserve_exact(next - cap)
            .map_err(|_| failed())?;
        self.remaining
            .set(self.remaining.get() - (self.items.capacity() - cap) * self.item_bytes);
        Ok(())
    }

    fn push(&mut self, value: Value, span: Span) -> Result<(), Trap> {
        if self.items.len() == self.items.capacity() {
            self.reserve(
                (self.items.capacity() * 2).clamp(1, i32::MAX as usize),
                span,
            )?;
        }
        self.items.push(value);
        Ok(())
    }

    fn duplicate(&self, fuel: &mut Option<u64>, span: Span) -> Result<Self, Trap> {
        let mut copy = Self {
            items: Vec::new(),
            remaining: self.remaining.clone(),
            item_bytes: self.item_bytes,
        };
        if !self.items.is_empty() {
            // Copyable structs clone every field, including nested fields.
            let values = self.items.len() * (self.item_bytes / size_of::<Value>());
            spend(fuel, values as u64)?;
            copy.reserve(self.items.len(), span)?;
            copy.items.extend_from_slice(&self.items);
        }
        Ok(copy)
    }
}

/// Gives the text of a file by its name.
pub type ReadFile<'f> = dyn FnMut(&str) -> Result<String, FileError> + 'f;

/// Gives the file with this name a text.
pub type WriteFile<'f> = dyn FnMut(&str, &str, WriteMode) -> Result<(), WriteError> + 'f;

/// Runs a program to its end.
pub type RunProgram<'f> = dyn FnMut(&str, &[&str]) -> Result<Ran, RunError> + 'f;

/// Runs a host function. Arguments match its signature; the result must too.
pub type HostCall<'h> = dyn FnMut(HostId, Vec<Value>) -> Result<Option<Value>, String> + 'h;

/// Everything a run reaches outside the program.
pub struct Env<'e> {
    /// Receives `print` output.
    pub out: &'e mut dyn Write,
    /// Receives `printError` output. Without it, that goes to `out` as well.
    pub err: Option<&'e mut dyn Write>,
    /// What `std::input` reads. Whoever starts a function that needs input has it.
    pub input: Option<&'e mut Input>,
    /// What `files#read()` asks for the text of a file, after it has checked the name.
    pub files: Option<&'e mut ReadFile<'e>>,
    /// Who writes a file for `files#create()` and `files#overwrite()`.
    pub writer: Option<&'e mut WriteFile<'e>>,
    /// Who starts the programs for `process#run()`.
    pub programs: Option<&'e mut RunProgram<'e>>,
    pub host: &'e mut HostCall<'e>,
    /// Work budget for statements, loops, text, array copies and shifts
    /// during removal. `None` is unlimited.
    pub fuel: Option<u64>,
    pub stop: Option<&'e AtomicBool>,
    pub heap_limit: usize,
}

/// What to tell a host that gives an infinity or "not a number".
pub const NOT_FINITE: &str = "gave a number that isn't finite";

impl Env<'_> {
    fn check_stop(&self) -> Result<(), Trap> {
        if self.stop.is_some_and(|s| s.load(Ordering::Relaxed)) {
            return Err(Trap::Cancelled);
        }
        Ok(())
    }

    /// Test assertions and embedded calls both send values to the host.
    fn send(&mut self, host: HostId, args: Vec<Value>, span: Span) -> Result<Option<Value>, Trap> {
        for arg in &args {
            text::charge(&mut self.fuel, longest_text(arg))?;
        }
        self.check_stop()?;
        let result = (self.host)(host, args);
        self.check_stop()?;
        let result = result.and_then(|value| {
            let fine = value.as_ref().is_none_or(Value::finite);
            fine.then_some(value).ok_or_else(|| NOT_FINITE.into())
        });
        result.map_err(|message| Trap::Host {
            host,
            message,
            span,
        })
    }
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
pub const STACK: usize = 64 << 20;

/// The memory a value takes here, which is much more than its native layout.
pub fn memory(ty: &Ty) -> usize {
    let inside = match ty {
        // The same named type can occur in many alternatives at each level.
        Ty::Named(def) => *def.interpreter_bytes.get_or_init(|| {
            let sizes = def.members.contents().map(memory);
            if def.is_foreign() {
                size_of::<Held>()
            } else if def.members.cases().is_empty() {
                sizes.sum()
            } else {
                sizes.max().unwrap_or(0)
            }
        }),
        Ty::Array(_) => size_of::<Array>(),
        Ty::Map(_) => size_of::<Map>(),
        Ty::Variant(types) => types.payloads().map(memory).max().unwrap_or(0),
        Ty::Int | Ty::Float | Ty::Bool | Ty::String => 0,
    };
    size_of::<Value>() + inside
}

/// The memory one call of a function takes.
pub fn call_memory(code: &Function) -> usize {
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

    /// Puts the code that a changed module has for one function in the place of the old code
    /// with the same signature. The text literals of the new code are its own, and so are the
    /// functions that the compiler made for its calls, which stand behind all others. `None`
    /// if the module has no such function.
    pub fn replace(&mut self, path: &str, name: &str, module: Module) -> Option<LinkedFunction> {
        let mut code = None;
        let mut names = Vec::new();
        let mut made = Vec::new();
        for (key, function) in module.functions {
            if key.as_ref() == name {
                code = Some(function);
            } else if crate::lower::built_in(&key) {
                names.push(key);
                made.push(function);
            }
        }
        let code = code?;
        let first = self.functions.len();
        let strings: Rc<[Rc<str>]> = module.strings.into();
        let mut link = |mut code: Function| {
            let targets = std::mem::take(&mut code.callees).into_iter().map(|symbol| {
                let own = names.iter().position(|name| *name == symbol.name);
                match own.filter(|_| *symbol.module == *path) {
                    Some(index) => first + index,
                    None => self.names[&symbol.module][&symbol.name],
                }
            });
            LinkedFunction {
                targets: targets.collect(),
                size: call_memory(&code),
                code,
                path: path.into(),
                strings: strings.clone(),
            }
        };
        let function = link(code);
        let made: Vec<_> = made.into_iter().map(&mut link).collect();
        self.functions.extend(made);
        let id = self.names[path][name];
        Some(std::mem::replace(&mut self.functions[id], function))
    }

    /// Puts back what `replace` returned.
    pub fn restore(&mut self, module: &str, name: &str, function: LinkedFunction) {
        let id = self.names[module][name];
        self.functions[id] = function;
        let linked = self.names.values().map(BTreeMap::len).sum();
        self.functions.truncate(linked);
    }

    pub fn function(&self, module: &str, name: &str) -> Option<&LinkedFunction> {
        self.names[module].get(name).map(|id| &self.functions[*id])
    }
}

/// What whoever starts a program lets it use, and where its output goes.
pub struct World<'a> {
    pub arguments: &'a [Rc<str>],
    pub input: &'a mut Input,
    pub files: Option<&'a mut ReadFile<'a>>,
    pub writer: Option<&'a mut WriteFile<'a>>,
    pub programs: Option<&'a mut RunProgram<'a>>,
    pub out: &'a mut dyn Write,
    pub err: &'a mut dyn Write,
    /// The most bytes that arrays, maps and computed text may take together.
    pub memory: usize,
}

/// Runs `main` with unlimited fuel and no hosts, and gives its exit status. A failure
/// identifies the active module so the caller can report the correct source file.
/// A `main` without parameters gets no `arguments`.
pub fn run(mut program: Program, world: World) -> Result<u8, (Rc<str>, Trap)> {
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
        out: world.out,
        err: Some(world.err),
        input: Some(world.input),
        files: world.files.map(|files| files as _),
        writer: world.writer.map(|writer| writer as _),
        programs: world.programs.map(|programs| programs as _),
        host: &mut no_hosts,
        fuel: None,
        stop: None,
        heap_limit: world.memory,
    };
    let origin = entry.code.origin;
    let status = trace_with(&program, entry, env, false, |remaining, _| {
        if entry.code.param_modes.is_empty() {
            return Ok(Vec::new());
        }
        let mut array = Array::new(&Ty::String, remaining);
        for argument in world.arguments {
            array.push(Value::Str(Text::Shared(argument.clone())), origin)?;
        }
        Ok(vec![Value::Array(Box::new(array))])
    });
    match status.returned? {
        None => Ok(0),
        Some(status) => {
            u8::try_from(int(&status)).map_err(|_| (main.module, panic(PANIC_STATUS, origin)))
        }
    }
}

/// What a call returns, or why it stopped and in which module.
pub(crate) type Returned = Result<Option<Value>, (Rc<str>, Trap)>;

/// Arguments from the embedding API, before charging for the interpreter's storage.
pub enum Incoming {
    Value(Value),
    Integers(Vec<i32>),
}

/// The input stays in the submitting call's heap until the call has succeeded.
pub(crate) struct Pending {
    pub run: String,
    pub then: String,
    pub input: Value,
    pub span: Span,
}

/// How a call went.
pub(crate) struct Traced {
    pub returned: Returned,
    pub pending: Option<Box<Pending>>,
    /// The fuel that is left.
    pub fuel: Option<u64>,
    /// Which functions ran, by their number in the program. Empty unless asked for.
    pub ran: Vec<bool>,
}

pub(crate) fn trace(
    program: &Executable,
    func: &LinkedFunction,
    args: Vec<Incoming>,
    env: Env,
    watch: bool,
) -> Traced {
    trace_with(program, func, env, watch, |remaining, fuel| {
        let mut held = Vec::new();
        let mut values = Vec::with_capacity(args.len());
        for arg in args {
            values.push(match arg {
                Incoming::Value(value) => {
                    held::collect(&value, &mut held);
                    value
                }
                Incoming::Integers(items) => {
                    spend(fuel, items.len() as u64)?;
                    let mut array = Array::new(&Ty::Int, remaining);
                    if !items.is_empty() {
                        array.reserve(items.len(), func.code.origin)?;
                        array.items.extend(items.into_iter().map(Value::Int));
                    }
                    Value::Array(Box::new(array))
                }
            });
        }
        match held::settle(remaining, &held) {
            true => Ok(values),
            false => Err(panic(PANIC_MEMORY, func.code.origin)),
        }
    })
}

/// Like `trace`, for arguments that count toward the memory limit.
fn trace_with(
    program: &Executable,
    func: &LinkedFunction,
    env: Env,
    watch: bool,
    args: impl FnOnce(&Rc<Cell<usize>>, &mut Option<u64>) -> Result<Vec<Value>, Trap>,
) -> Traced {
    let mut interp = Interp {
        program,
        pending: None,
        remaining: Rc::new(Cell::new(env.heap_limit)),
        env,
        locals: Vec::new(),
        calls: Vec::new(),
        control: Vec::new(),
        provided: Vec::new(),
        wrote: Default::default(),
        ran: vec![false; if watch { program.functions.len() } else { 0 }],
        stack: 0,
    };
    if func.size > STACK {
        // Not even one call fits, so nothing runs.
        let error = panic(PANIC_STACK, func.code.origin);
        return Traced {
            pending: None,
            returned: Err((func.path.clone(), error)),
            fuel: interp.env.fuel,
            ran: interp.ran,
        };
    }
    let args = match args(&interp.remaining, &mut interp.env.fuel) {
        Ok(args) => args,
        Err(error) => {
            return Traced {
                pending: None,
                returned: Err((func.path.clone(), error)),
                fuel: interp.env.fuel,
                ran: interp.ran,
            };
        }
    };
    let base = interp.enter(func, None);
    for (slot, arg) in interp.locals[base..].iter_mut().zip(args) {
        *slot = arg;
    }
    let returned = interp.execute().map_err(|mut error| {
        let active = interp.calls.last().expect("a trap has an active call");
        if let Trap::Panic { span, .. } = &mut error
            && span.line == 0
        {
            let mut calls = interp.calls.iter().rev();
            let caller = calls.find(|call| call.function.code.stands_for_readers);
            *span = caller
                .expect("only a decoder calls them")
                .function
                .code
                .origin;
        }
        (active.function.path.clone(), error)
    });
    interp.locals.clear();
    // A panic leaves the blocks around it open.
    interp.provided.clear();
    // A queued array, like a return value, can outlive the stack.
    let queued = match interp.pending.as_deref().map(|job| &job.input) {
        Some(Value::Array(array)) => array.items.capacity() * array.item_bytes,
        _ => 0,
    };
    let returned_bytes = match &returned {
        Ok(Some(Value::Array(array))) => array.items.capacity() * array.item_bytes,
        Ok(Some(value)) => text::charged(value) + held::charged(value),
        _ => 0,
    };
    debug_assert_eq!(
        interp.remaining.get() + returned_bytes + queued,
        interp.env.heap_limit
    );
    Traced {
        pending: interp.pending,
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
    pending: Option<Box<Pending>>,
    remaining: Rc<Cell<usize>>,
    program: &'a Executable,
    env: Env<'e>,
    /// Contiguous local slots for active calls, reclaimed on return.
    locals: Vec<Value>,
    /// Active calls, counting the entry call; no tail-call elision at the
    /// depth limit.
    calls: Vec<Call<'a>>,
    control: Vec<Block<'a>>,
    /// What `provide` blocks around the current statement give, innermost last.
    provided: Vec<Provided>,
    /// What the last program wrote to both its outputs, until the library takes it.
    wrote: [String; 2],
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
                Ty::Float => Value::Float(Finite(0.0)),
                Ty::Bool => Value::Bool(false),
                Ty::String => Value::Str(Text::Empty),
                Ty::Named(_) => Value::Struct(Box::default()),
                Ty::Array(_) | Ty::Map(_) | Ty::Variant(_) => Value::Moved,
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
        self.end_provided();
        self.locals.truncate(call.locals_base);
        let Some(dst) = call.dst else {
            return value;
        };
        *slot_mut(&mut self.locals, dst) = value.expect("the validator requires a return value");
        None
    }

    fn execute(&mut self) -> Result<Option<Value>, Trap> {
        // The host may have cancelled while we imported the arguments.
        self.env.check_stop()?;
        loop {
            let call = self.calls.last().expect("an active call");
            let base = call.locals_base;
            let control_base = call.control_base;
            let block = self.control.last_mut().expect("an active block");
            let Some(stmt) = block.stmts.get(block.next) else {
                if block.repeat {
                    // Reuse the loop cursor: iterations do not grow the stack.
                    // Charging the iteration bounds even a loop with no body.
                    self.env.check_stop()?;
                    spend(&mut self.env.fuel, 1)?;
                    block.next = 0;
                } else {
                    all_started(&self.provided, self.control.len() - 1)?;
                    self.control.pop();
                    self.end_provided();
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
            spend(&mut self.env.fuel, 1)?;
            let locals = Slots {
                locals: &self.locals,
                base,
                strings: &call.function.strings,
            };
            let origin = call.function.code.origin;
            match stmt {
                Stmt::CheckBorrow(place) => {
                    locals.project(place, origin)?;
                }
                Stmt::Match { source, mode, arms } => {
                    let Value::Variant { tag, value } = locals.project(source, origin)? else {
                        unreachable!()
                    };
                    let selected = arms
                        .iter()
                        .position(|arm| arm.tag.is_none_or(|i| i == *tag))
                        .expect("exhaustive match");
                    spend(&mut self.env.fuel, selected as u64)?;
                    let arm = &arms[selected];
                    match mode {
                        MatchMode::Borrow => {}
                        MatchMode::Copy => {
                            if let Some(id) = arm.binding {
                                let payload = value.as_deref().expect("validated payload");
                                spend(&mut self.env.fuel, price(payload))?;
                                self.locals[base + id] = payload.clone();
                            }
                        }
                        MatchMode::Take => {
                            let slot = &mut self.locals[base + source.root];
                            let Value::Variant { value, .. } =
                                std::mem::replace(slot, Value::Moved)
                            else {
                                unreachable!()
                            };
                            if let Some(id) = arm.binding {
                                self.locals[base + id] = *value.expect("validated payload");
                            }
                        }
                    }
                    self.control.push(Block {
                        stmts: &arm.body,
                        next: 0,
                        repeat: false,
                    });
                }
                Stmt::Unpack {
                    value,
                    tag,
                    payloads,
                } => {
                    copying(locals, [value], &mut self.env.fuel)?;
                    let Value::Variant { tag: index, value } =
                        consume(&mut self.locals, base, &call.function.strings, *value)
                    else {
                        unreachable!("only a tagged value can be unpacked")
                    };
                    self.locals[base + tag] = Value::Bool(index == 0);
                    if let Some(value) = value {
                        let dst = payloads[index].expect("validated payload");
                        self.locals[base + dst] = *value;
                    }
                }
                Stmt::Drop(id) => self.locals[base + id] = Value::Moved,
                Stmt::Provide {
                    text,
                    files,
                    written,
                    calls,
                    body,
                    span,
                } => {
                    let input = text.map(|text| {
                        let Value::Str(text) = read(locals, text) else {
                            unreachable!("validated text")
                        };
                        input::Provided { text, at: 0 }
                    });
                    let owner = |files: &Option<Place>| {
                        let files = files.as_ref();
                        files
                            .map(|files| locals.absolute(files, origin))
                            .transpose()
                    };
                    let (files, written) = (owner(files)?, owner(written)?);
                    let calls = calls.as_ref().map(|list| {
                        let Value::Array(list) = locals.project(list, origin)? else {
                            unreachable!("validated list")
                        };
                        Ok(Expected {
                            calls: list.items.iter().map(expected_call).collect(),
                            started: 0,
                            span: span.at(origin),
                        })
                    });
                    let calls = calls.transpose()?;
                    self.control.push(Block {
                        stmts: body,
                        next: 0,
                        repeat: false,
                    });
                    self.provided.push(Provided {
                        blocks: self.control.len(),
                        input,
                        files,
                        written,
                        calls,
                    });
                }
                Stmt::CompareOwned {
                    values: [a, b],
                    ty,
                    field,
                    span,
                } => {
                    let a = locals.project(a, origin)?;
                    let b = locals.project(b, origin)?;
                    compare(a, b, ty, field, &mut self.env, span.at(origin))?;
                }
                Stmt::Fail { error, span } => {
                    let mut message = String::from("`try` got ");
                    if let Some(id) = *error {
                        let ty = &call.function.code.locals[id].ty;
                        let mut got = String::from("Err(");
                        describe(locals.get(id), ty, &mut got);
                        if got.len() > DESCRIBED {
                            got.truncate(got.floor_char_boundary(DESCRIBED));
                            got.push('…');
                        } else {
                            got.push(')');
                        }
                        message.push_str(&got);
                    } else {
                        message.push_str("None");
                    }
                    return Err(unexpected(message, span.at(origin)));
                }
                Stmt::Swap { place, a, b, span } => {
                    let index = |operand| match read(locals, operand) {
                        Value::Int(index) => index as usize,
                        _ => unreachable!("validated index"),
                    };
                    let (a, b) = (index(*a), index(*b));
                    let path = locals.indices(place, origin)?;
                    let root = slot_mut(&mut self.locals, base + place.root);
                    let Value::Array(array) = root.project_mut(&path) else {
                        unreachable!()
                    };
                    if a.max(b) >= array.items.len() {
                        return Err(panic(PANIC_INDEX, span.at(origin)));
                    }
                    array.items.swap(a, b);
                }
                Stmt::Push { place, value, span } => {
                    copying(locals, [value], &mut self.env.fuel)?;
                    let path = locals.indices(place, origin)?;
                    let value = consume(&mut self.locals, base, &call.function.strings, *value);
                    let root = slot_mut(&mut self.locals, base + place.root);
                    let Value::Array(array) = root.project_mut(&path) else {
                        unreachable!()
                    };
                    array.push(value, span.at(origin))?;
                }
                Stmt::Insert {
                    place,
                    key,
                    value,
                    span,
                } => {
                    copying(locals, [key, value], &mut self.env.fuel)?;
                    let path = locals.indices(place, origin)?;
                    let strings = &call.function.strings;
                    let key = consume(&mut self.locals, base, strings, *key);
                    let value = consume(&mut self.locals, base, strings, *value);
                    let root = slot_mut(&mut self.locals, base + place.root);
                    let Value::Map(map) = root.project_mut(&path) else {
                        unreachable!()
                    };
                    map.insert(key, value, &mut self.env.fuel, span.at(origin))?;
                }
                Stmt::Assign {
                    dst,
                    value:
                        Rvalue::Call {
                            callee, args, span, ..
                        },
                } => self.invoke(callee, args, span.at(origin), Some(*dst))?,
                Stmt::Assign { dst, value } => {
                    let result = match value {
                        Rvalue::Text(op, span) => text::evaluate(
                            op,
                            locals,
                            origin,
                            span.at(origin),
                            &mut self.env.fuel,
                            &self.remaining,
                        )?,
                        Rvalue::RunProgram { name, args, span } => {
                            let Value::Str(name) = read(locals, *name) else {
                                unreachable!("validated text")
                            };
                            let Value::Array(args) = locals.project(args, origin)? else {
                                unreachable!("validated list")
                            };
                            let args = args.items.iter().map(|arg| match arg {
                                Value::Str(text) => text.clone(),
                                _ => unreachable!("validated text"),
                            });
                            let args: Vec<Text> = args.collect();
                            let (tag, number) =
                                match self.run_program(&name, &args, span.at(origin))? {
                                    Ok(ran) => {
                                        self.wrote = [ran.stdout, ran.stderr];
                                        (0, ran.status)
                                    }
                                    Err(error) => (1, error as i32),
                                };
                            Value::Variant {
                                tag,
                                value: Some(Box::new(Value::Int(number))),
                            }
                        }
                        Rvalue::ProgramText { errors, span } => {
                            let text = std::mem::take(&mut self.wrote[usize::from(*errors)]);
                            let (fuel, span) = (&mut self.env.fuel, span.at(origin));
                            Value::Str(text::received(text, span, fuel, &self.remaining)?)
                        }
                        Rvalue::WriteFile {
                            name,
                            text,
                            overwrite,
                            span,
                        } => {
                            let (Value::Str(name), Value::Str(text)) =
                                (read(locals, *name), read(locals, *text))
                            else {
                                unreachable!("validated text")
                            };
                            let mode = match overwrite {
                                true => WriteMode::Overwrite,
                                false => WriteMode::Create,
                            };
                            let done = self.write_file(name, text, mode, span.at(origin))?;
                            Value::Variant {
                                tag: usize::from(done.is_err()),
                                value: done.err().map(|error| Box::new(Value::Int(error as i32))),
                            }
                        }
                        Rvalue::ReadFloat(text, _) => {
                            let Value::Str(text) = read(locals, *text) else {
                                unreachable!("validated text")
                            };
                            text::charge(&mut self.env.fuel, text.len())?;
                            let (tag, value) = match crate::float::read(&text) {
                                Ok(n) => (0, Value::Float(Finite::new(n).expect("checked"))),
                                Err(error) => (1, Value::Int(error as i32)),
                            };
                            let value = Some(Box::new(value));
                            Value::Variant { tag, value }
                        }
                        Rvalue::ReadFile(name, span) => {
                            let Value::Str(name) = read(locals, *name) else {
                                unreachable!("validated text")
                            };
                            let (tag, value) = match self.read_file(&name, span.at(origin))? {
                                Ok(text) => (0, Value::Str(text)),
                                Err(error) => (1, Value::Int(error as i32)),
                            };
                            Value::Variant {
                                tag,
                                value: Some(Box::new(value)),
                            }
                        }
                        Rvalue::ReadInput { all, span } => {
                            let line = self.read_input(*all, span.at(origin))?;
                            Value::Variant {
                                tag: usize::from(line.is_none()),
                                value: line.map(|line| Box::new(Value::Str(line))),
                            }
                        }
                        Rvalue::EmptyArray(item, _) => {
                            Value::Array(Box::new(Array::new(item, &self.remaining)))
                        }
                        Rvalue::EmptyMap(types, _) => Value::Map(Box::new(Map::new(
                            memory(&types.key) + memory(&types.value),
                            self.remaining.clone(),
                        ))),
                        Rvalue::Map { place, op, span } => {
                            let path = locals.indices(place, origin)?;
                            map::evaluate(
                                *op,
                                Place {
                                    root: place.root,
                                    path: path.into_owned(),
                                },
                                &mut self.locals,
                                base,
                                &call.function.strings,
                                span.at(origin),
                                &mut self.env.fuel,
                            )?
                        }
                        Rvalue::CopyArray { place, span } => {
                            let Value::Array(array) = locals.project(place, origin)? else {
                                unreachable!()
                            };
                            Value::Array(Box::new(
                                array.duplicate(&mut self.env.fuel, span.at(origin))?,
                            ))
                        }
                        Rvalue::Remove { place, index, span } => {
                            let index = int(&read(locals, *index)) as usize;
                            let path = locals.indices(place, origin)?;
                            let root = slot_mut(&mut self.locals, base + place.root);
                            let Value::Array(array) = root.project_mut(&path) else {
                                unreachable!()
                            };
                            if index >= array.items.len() {
                                return Err(panic(PANIC_INDEX, span.at(origin)));
                            }
                            // Repeated removal at the front otherwise buys quadratic
                            // work with a linear fuel budget. Charge before shifting.
                            let shifted = array.items.len() - index - 1;
                            spend(&mut self.env.fuel, shifted.div_ceil(64) as u64)?;
                            array.items.remove(index)
                        }
                        Rvalue::Use(op) => {
                            copying(locals, [op], &mut self.env.fuel)?;
                            consume(&mut self.locals, base, &call.function.strings, *op)
                        }
                        Rvalue::Field(place) => {
                            let value = locals.project(place, origin)?;
                            spend(&mut self.env.fuel, price(value))?;
                            value.clone()
                        }
                        Rvalue::Variant { tag, value, .. } => {
                            copying(locals, value, &mut self.env.fuel)?;
                            Value::Variant {
                                tag: *tag,
                                value: value.map(|op| {
                                    Box::new(consume(
                                        &mut self.locals,
                                        base,
                                        &call.function.strings,
                                        op,
                                    ))
                                }),
                            }
                        }
                        Rvalue::Struct { fields, .. } => {
                            passing(fields.len(), &mut self.env.fuel)?;
                            copying(locals, fields, &mut self.env.fuel)?;
                            Value::Struct(
                                fields
                                    .iter()
                                    .map(|op| {
                                        consume(&mut self.locals, base, &call.function.strings, *op)
                                    })
                                    .collect(),
                            )
                        }
                        _ => rvalue(locals, value, origin)?,
                    };
                    *slot_mut(&mut self.locals, base + *dst) = result;
                }
                Stmt::SetField { place, value } => {
                    copying(locals, [value], &mut self.env.fuel)?;
                    let path = locals.indices(place, origin)?;
                    let value = consume(&mut self.locals, base, &call.function.strings, *value);
                    let root = slot_mut(&mut self.locals, base + place.root);
                    *root.project_mut(&path) = value;
                }
                Stmt::Replace { dst, place, next } => {
                    copying(locals, [next], &mut self.env.fuel)?;
                    let path = locals.indices(place, origin)?;
                    let value = consume(&mut self.locals, base, &call.function.strings, *next);
                    let root = slot_mut(&mut self.locals, base + place.root);
                    let old = std::mem::replace(root.project_mut(&path), value);
                    self.locals[base + dst] = old;
                }
                Stmt::Call { callee, args, span } => {
                    self.invoke(callee, args, span.at(origin), None)?
                }
                Stmt::Print { values, error } => {
                    passing(values.len(), &mut self.env.fuel)?;
                    for op in values {
                        if let Value::Str(s) = read(locals, *op) {
                            text::charge(&mut self.env.fuel, s.len())?;
                        }
                    }
                    let out: &mut dyn Write = match &mut self.env.err {
                        Some(err) if *error => {
                            self.env.out.flush().map_err(Trap::Output)?;
                            err
                        }
                        _ => self.env.out,
                    };
                    for (i, operand) in values.iter().enumerate() {
                        if i > 0 {
                            out.write_all(b" ").map_err(Trap::Output)?;
                        }
                        match read(locals, *operand) {
                            Value::Moved
                            | Value::Array(_)
                            | Value::Map(_)
                            | Value::Held(_)
                            | Value::Struct(_)
                            | Value::Variant { .. }
                            | Value::Ref(_) => {
                                unreachable!("only scalars reach print")
                            }
                            Value::Int(n) => write!(out, "{n}"),
                            Value::Float(n) => out.write_all(crate::float::text(n.0).as_bytes()),
                            Value::Bool(b) => write!(out, "{b}"),
                            Value::Str(text) => out.write_all(text.as_bytes()),
                        }
                        .map_err(Trap::Output)?;
                    }
                    out.write_all(b"\n").map_err(Trap::Output)?;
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
                    self.env.check_stop()?;
                    spend(&mut self.env.fuel, 1)?;
                    self.control.push(Block {
                        stmts,
                        next: 0,
                        repeat: true,
                    });
                }
                Stmt::Break | Stmt::Continue => {
                    let innermost = self.control[control_base..]
                        .iter()
                        .rposition(|block| block.repeat)
                        .expect("the validator rejects both outside a loop");
                    let left = control_base + innermost + 1;
                    all_started(&self.provided, left)?;
                    self.control.truncate(left);
                    self.end_provided();
                    if matches!(stmt, Stmt::Break) {
                        self.control.pop();
                        self.end_provided();
                    } else {
                        // The end of the body starts the next round and charges it.
                        let block = self.control.last_mut().expect("the loop");
                        block.next = block.stmts.len();
                    }
                }
                Stmt::Return(value) => {
                    all_started(&self.provided, control_base)?;
                    copying(locals, value, &mut self.env.fuel)?;
                    let value = value.map(|operand| {
                        consume(&mut self.locals, base, &call.function.strings, operand)
                    });
                    if self.calls.len() == 1
                        && let Some(value) = &value
                    {
                        text::charge(&mut self.env.fuel, longest_text(value))?;
                        if let Value::Array(array) = value {
                            spend(&mut self.env.fuel, array.items.len() as u64)?;
                        }
                    }
                    let value = self.leave(value);
                    if self.calls.is_empty() {
                        return Ok(value);
                    }
                }
            }
        }
    }

    /// Forgets what a block that was left had provided.
    #[inline]
    fn end_provided(&mut self) {
        while self
            .provided
            .last()
            .is_some_and(|p| p.blocks > self.control.len())
        {
            self.provided.pop();
        }
    }

    fn read_input(&mut self, all: bool, span: Span) -> Result<Option<Text>, Trap> {
        let mut provided = self.provided.iter_mut().rev();
        let line = if let Some(provided) = provided.find_map(|p| p.input.as_mut()) {
            provided.read(all)
        } else {
            self.env.check_stop()?;
            let input = self.env.input.as_mut();
            let input = input.expect("the caller checked what the function needs");
            let most = text::longest(&self.remaining);
            let line = input.read(all, most, || self.env.out.flush());
            self.env.check_stop()?;
            line.map_err(|error| match error {
                ReadError::Unwritten(error) => Trap::Output(error),
                ReadError::Failed => panic(PANIC_INPUT, span),
                ReadError::TooLong => panic(PANIC_MEMORY, span),
            })?
        };
        line.map(|line| text::received(line, span, &mut self.env.fuel, &self.remaining))
            .transpose()
    }

    fn read_file(&mut self, name: &Text, span: Span) -> Result<Result<Text, FileError>, Trap> {
        let provided = self.provided.iter().rev();
        if let Some(files) = provided.filter_map(|p| p.files.as_ref()).next() {
            let Value::Map(map) = self.locals[files.root].project(&files.path) else {
                unreachable!("validated map")
            };
            if let Some(folder) = name.strip_suffix('/') {
                let listed = listing(list_provided(map, folder, &mut self.env.fuel)?);
                let (fuel, room) = (&mut self.env.fuel, &self.remaining);
                return match listed {
                    Ok(text) => text::received(text, span, fuel, room).map(Ok),
                    Err(error) => Ok(Err(error)),
                };
            }
            let key = Value::Str(name.clone());
            let Some(at) = map.find(&key, &mut self.env.fuel)? else {
                return Ok(Err(FileError::Missing));
            };
            let Value::Str(text) = map.value(at) else {
                unreachable!("validated map")
            };
            return Ok(match text.len() > LARGEST_FILE {
                true => Err(FileError::TooLarge),
                false => Ok(text.clone()),
            });
        }
        self.env.check_stop()?;
        let files = self.env.files.as_mut();
        let files = files.expect("the caller checked what the function needs");
        let result = files(name);
        self.env.check_stop()?;
        match result {
            Ok(text) if too_large(name, &text) => Ok(Err(FileError::TooLarge)),
            Ok(text) => text::received(text, span, &mut self.env.fuel, &self.remaining).map(Ok),
            Err(error) => Ok(Err(error)),
        }
    }

    fn run_program(
        &mut self,
        name: &Text,
        args: &[Text],
        span: Span,
    ) -> Result<Result<Ran, RunError>, Trap> {
        for arg in args {
            text::charge(&mut self.env.fuel, arg.len())?;
        }
        if args.iter().any(|arg| arg.contains('\0')) {
            return Ok(Err(RunError::BadArgument));
        }
        if name.contains('\0') {
            return Ok(Err(RunError::NotAllowed));
        }
        let mut provided = self.provided.iter_mut().rev();
        if let Some(expected) = provided.find_map(|p| p.calls.as_mut()) {
            let Some(call) = expected.calls.get(expected.started) else {
                let given = shown(name, args);
                let message = format!("no more programs were expected, got {given}");
                return Err(unexpected(message, span));
            };
            if (&call.name, &call.args[..]) != (name, args) {
                let (wanted, given) = (shown(&call.name, &call.args), shown(name, args));
                let message = format!("expected the program {wanted}, got {given}");
                return Err(unexpected(message, span));
            }
            expected.started += 1;
            return Ok(match &call.result {
                Ok((status, [stdout, stderr])) => Ok(Ran {
                    status: *status,
                    stdout: stdout.to_string(),
                    stderr: stderr.to_string(),
                }),
                Err(error) => Err(*error),
            });
        }
        // Whoever watches sees what was printed before the program does anything.
        self.env.out.flush().map_err(Trap::Output)?;
        if let Some(err) = &mut self.env.err {
            err.flush().map_err(Trap::Output)?;
        }
        let args: Vec<&str> = args.iter().map(|arg| &**arg).collect();
        self.env.check_stop()?;
        let programs = self.env.programs.as_mut();
        let programs = programs.expect("the caller checked what the function needs");
        let result = programs(name, &args);
        self.env.check_stop()?;
        Ok(result)
    }

    fn write_file(
        &mut self,
        name: Text,
        text: Text,
        mode: WriteMode,
        span: Span,
    ) -> Result<Result<(), WriteError>, Trap> {
        text::charge(&mut self.env.fuel, text.len())?;
        if text.len() > LARGEST_FILE {
            return Ok(Err(WriteError::TooLarge));
        }
        let provided = self.provided.iter().rev();
        if let Some(files) = provided.filter_map(|p| p.written.as_ref()).next() {
            let Value::Map(map) = self.locals[files.root].project_mut(&files.path) else {
                unreachable!("validated map")
            };
            let key = Value::Str(name);
            let exists = map.find(&key, &mut self.env.fuel)?.is_some();
            if exists && mode == WriteMode::Create {
                return Ok(Err(WriteError::AlreadyExists));
            }
            map.insert(key, Value::Str(text), &mut self.env.fuel, span)?;
            return Ok(Ok(()));
        }
        self.env.check_stop()?;
        let writer = self.env.writer.as_mut();
        let writer = writer.expect("the caller checked what the function needs");
        let result = writer(&name, &text, mode);
        self.env.check_stop()?;
        Ok(result)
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
        passing(args.len(), &mut self.env.fuel)?;
        let caller = self.calls.last().expect("an active caller");
        let caller_origin = caller.function.code.origin;
        let caller_base = caller.locals_base;
        let strings = &caller.function.strings;
        let dst = dst.map(|dst| caller_base + dst);
        match callee {
            Callee::Fn(index) => {
                self.env.check_stop()?;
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
                        (inherited + place.path.len()) * size_of::<Step>()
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
                            copying(caller, [value], &mut self.env.fuel)?;
                            consume(&mut self.locals, caller_base, strings, *value)
                        }
                        Argument::Borrow { place, .. } => {
                            Value::Ref(caller.absolute(place, caller_origin)?)
                        }
                    };
                }
            }
            Callee::Host(host) => {
                // What the host may have changed, or gives to the script.
                let mut held = Vec::new();
                let mut values = Vec::with_capacity(args.len());
                for arg in args {
                    values.push(match arg {
                        Argument::Value(value) => {
                            consume(&mut self.locals, caller_base, strings, *value)
                        }
                        Argument::Borrow { place, mutable } => {
                            let caller = Slots {
                                locals: &self.locals,
                                base: caller_base,
                                strings,
                            };
                            let owner = caller.absolute(place, caller_origin)?;
                            let value = self.locals[owner.root].project(&owner.path).clone();
                            if *mutable {
                                held::collect(&value, &mut held);
                            }
                            value
                        }
                    });
                }
                if self.program.hosts[*host].name == crate::lower::jobs::START {
                    self.env.check_stop()?;
                    if self.pending.is_some() {
                        return Err(Trap::Host {
                            host: *host,
                            message: "only one job per submission".into(),
                            span,
                        });
                    }
                    let input = values.pop().unwrap();
                    // Charge the queued value the same as a return to the host.
                    if let Value::Array(array) = &input {
                        spend(&mut self.env.fuel, array.items.len() as u64)?;
                    }
                    let [Value::Str(run), Value::Str(then)] = values.as_slice() else {
                        unreachable!("checked job")
                    };
                    self.pending = Some(Box::new(Pending {
                        run: run.to_string(),
                        then: then.to_string(),
                        input,
                        span,
                    }));
                    return Ok(());
                }
                let result = self.env.send(*host, values, span)?;
                if let Some(result) = &result {
                    held::collect(result, &mut held);
                }
                if !held::settle(&self.remaining, &held) {
                    return Err(panic(PANIC_MEMORY, span));
                }
                if let Some(dst) = dst {
                    *slot_mut(&mut self.locals, dst) =
                        result.expect("the host returns its declared type");
                }
            }
        }
        Ok(())
    }
}

/// Charge the full cost before starting an operation.
fn spend(fuel: &mut Option<u64>, cost: u64) -> Result<(), Trap> {
    if let Some(left) = fuel {
        *left = left.checked_sub(cost).ok_or(Trap::OutOfFuel)?;
    }
    Ok(())
}

/// What a test's map of files has in a folder. A name in the map is a file, and what stands
/// before a `/` in one is a folder.
fn list_provided(
    files: &Map,
    folder: &str,
    fuel: &mut Option<u64>,
) -> Result<Result<Vec<Entry>, ListError>, Trap> {
    let mut found = BTreeMap::new();
    let (mut exists, mut is_file) = (folder == ".", false);
    let mut at = files.next(None);
    while let Some(slot) = at {
        let Value::Str(name) = files.key(slot) else {
            unreachable!("validated map")
        };
        text::charge(fuel, name.len())?;
        at = files.next(Some(slot));
        if !files::allowed(name) {
            continue;
        }
        is_file |= **name == *folder;
        let below = match folder {
            "." => Some(&**name),
            _ => name
                .strip_prefix(folder)
                .and_then(|rest| rest.strip_prefix('/')),
        };
        let Some(below) = below else { continue };
        exists = true;
        match below.split_once('/') {
            None => {
                found.insert(below, EntryKind::File);
            }
            Some((part, _)) => {
                found.entry(part).or_insert(EntryKind::Folder);
            }
        }
    }
    let entries = found.into_iter().map(|(name, kind)| Entry {
        name: name.into(),
        kind,
    });
    Ok(match (is_file, exists) {
        (true, _) => Err(ListError::NotAFolder),
        (_, true) => Ok(entries.collect()),
        _ => Err(ListError::Missing),
    })
}

/// A call as a test would write it.
fn shown(name: &Text, args: &[Text]) -> String {
    let written = |text: &Text| crate::testing::written(&Value::Str(text.clone()));
    let args: Vec<String> = args.iter().map(written).collect();
    format!("{} [{}]", written(name), args.join(", "))
}

/// What a `process::Call` expects, and what it gives. The library declares its fields.
fn expected_call(call: &Value) -> ExpectedCall {
    let Value::Struct(fields) = call else {
        unreachable!("validated call")
    };
    let [
        Value::Str(name),
        Value::Array(args),
        Value::Variant { value: result, .. },
    ] = &**fields
    else {
        unreachable!("declared in `std::process`")
    };
    let result = match result.as_deref() {
        Some(Value::Struct(output)) => {
            let [Value::Int(status), Value::Str(stdout), Value::Str(stderr)] = &**output else {
                unreachable!("declared in `std::process`")
            };
            Ok((*status, [stdout.clone(), stderr.clone()]))
        }
        Some(Value::Variant { tag, .. }) => Err(match tag {
            0 => RunError::NotAllowed,
            1 => RunError::BadArgument,
            2 => RunError::TooLarge,
            _ => RunError::Failed,
        }),
        _ => unreachable!("declared in `std::process`"),
    };
    let args = args.items.iter().map(|arg| match arg {
        Value::Str(text) => text.clone(),
        _ => unreachable!("declared in `std::process`"),
    });
    ExpectedCall {
        name: name.clone(),
        args: args.collect(),
        result,
    }
}

/// Fails a test like an `expect` does.
fn unexpected(message: String, span: Span) -> Trap {
    Trap::Host {
        host: 0,
        message,
        span,
    }
}

/// Fails if a `provide` block that ends expected programs which never started. `left` is
/// how many blocks stay open.
#[inline]
fn all_started(provided: &[Provided], left: usize) -> Result<(), Trap> {
    let ending = provided.iter().rev().take_while(|p| p.blocks > left);
    for expected in ending.filter_map(|p| p.calls.as_ref()) {
        if let Some(call) = expected.calls.get(expected.started) {
            let wanted = shown(&call.name, &call.args);
            let message = format!("the program {wanted} never started");
            return Err(unexpected(message, expected.span));
        }
    }
    Ok(())
}

/// How many values one unit of fuel copies or passes on. The statement itself pays for the
/// first group, so small structs and short lists of arguments cost nothing extra.
pub(crate) const COPIED: u64 = 8;

fn beyond_first(values: u64) -> u64 {
    values.saturating_sub(1) / COPIED
}

/// Charges for a statement that takes this many operands.
#[inline]
fn passing(operands: usize, fuel: &mut Option<u64>) -> Result<(), Trap> {
    match beyond_first(operands as u64) {
        0 => Ok(()),
        extra => spend(fuel, extra),
    }
}

/// What copying a value costs on top of its statement. A struct is one value per field,
/// and a struct inside it is one value plus its own fields.
#[inline]
fn price(value: &Value) -> u64 {
    fn nests(value: &Value) -> bool {
        matches!(value, Value::Struct(_) | Value::Variant { .. })
    }
    fn count(value: &Value) -> u64 {
        match value {
            Value::Struct(fields) => 1 + fields.iter().map(count).sum::<u64>(),
            Value::Variant { value, .. } => 1 + value.as_deref().map_or(0, count),
            _ => 1,
        }
    }
    match value {
        // Most structs are small and flat, so they skip the count.
        Value::Struct(fields) if !fields.iter().any(nests) => beyond_first(fields.len() as u64),
        Value::Struct(_) => beyond_first(count(value) - 1),
        Value::Variant { .. } => beyond_first(count(value)),
        _ => 0,
    }
}

/// Charges for the operands that a statement is about to copy. A move is free.
fn copying<'a>(
    locals: Slots,
    operands: impl IntoIterator<Item = &'a Operand>,
    fuel: &mut Option<u64>,
) -> Result<(), Trap> {
    for operand in operands {
        if let Operand::Local(id) = operand {
            let extra = price(locals.get(*id));
            if extra > 0 {
                spend(fuel, extra)?;
            }
        }
    }
    Ok(())
}

fn rvalue(locals: Slots, rvalue: &Rvalue, origin: Span) -> Result<Value, Trap> {
    Ok(match rvalue {
        Rvalue::Use(_) | Rvalue::Field(_) | Rvalue::Struct { .. } | Rvalue::Variant { .. } => {
            unreachable!("assignments consume their inputs")
        }
        Rvalue::Text(..)
        | Rvalue::ReadInput { .. }
        | Rvalue::ReadFloat(..)
        | Rvalue::ReadFile(..)
        | Rvalue::WriteFile { .. }
        | Rvalue::RunProgram { .. }
        | Rvalue::ProgramText { .. }
        | Rvalue::EmptyArray(..)
        | Rvalue::EmptyMap(..)
        | Rvalue::Map { .. }
        | Rvalue::CopyArray { .. }
        | Rvalue::Remove { .. } => {
            unreachable!("handled during assignment")
        }
        Rvalue::Len(place) => {
            let len = match locals.project(place, origin)? {
                Value::Array(array) => array.items.len(),
                Value::Map(map) => map.len(),
                _ => unreachable!(),
            };
            Value::Int(len as i32)
        }
        Rvalue::Binary { op, lhs, rhs, span } => binary(
            *op,
            &read(locals, *lhs),
            &read(locals, *rhs),
            span.at(origin),
        )?,
        Rvalue::Float(op, value, span) => {
            let whole = |value: f64| {
                let fits = value >= f64::from(i32::MIN) && value <= f64::from(i32::MAX);
                let overflow = || panic(PANIC_OVERFLOW, span.at(origin));
                fits.then_some(Value::Int(value as i32))
                    .ok_or_else(overflow)
            };
            match (op, read(locals, *value)) {
                (FloatOp::FromInt, value) => finite(f64::from(int(&value)), span.at(origin))?,
                (FloatOp::Round, Value::Float(n)) => whole(n.0.round())?,
                (FloatOp::Floor, Value::Float(n)) => whole(n.0.floor())?,
                (FloatOp::Ceil, Value::Float(n)) => whole(n.0.ceil())?,
                (FloatOp::Sqrt, Value::Float(n)) if n.0 < 0.0 => {
                    return Err(panic(PANIC_ROOT, span.at(origin)));
                }
                (FloatOp::Sqrt, Value::Float(n)) => finite(n.0.sqrt(), span.at(origin))?,
                _ => unreachable!("the validator checks operand types"),
            }
        }
        Rvalue::Neg { operand, .. } if let Value::Float(n) = read(locals, *operand) => {
            Value::Float(Finite(0.0 - n.0))
        }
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

fn finite(value: f64, span: Span) -> Result<Value, Trap> {
    let value = Finite::new(value).ok_or_else(|| panic(PANIC_FLOAT, span))?;
    Ok(Value::Float(value))
}

fn float(op: BinOp, a: f64, b: f64, span: Span) -> Result<Value, Trap> {
    let result = match op {
        BinOp::Add => a + b,
        BinOp::Sub => a - b,
        BinOp::Mul => a * b,
        BinOp::Div | BinOp::Rem if b == 0.0 => return Err(panic(PANIC_DIVIDE_BY_ZERO, span)),
        BinOp::Div => a / b,
        BinOp::Rem => a % b,
        BinOp::Lt => return Ok(Value::Bool(a < b)),
        BinOp::Le => return Ok(Value::Bool(a <= b)),
        BinOp::Gt => return Ok(Value::Bool(a > b)),
        BinOp::Ge => return Ok(Value::Bool(a >= b)),
        BinOp::Eq => return Ok(Value::Bool(a == b)),
        BinOp::Ne => return Ok(Value::Bool(a != b)),
    };
    finite(result, span)
}

fn binary(op: BinOp, lhs: &Value, rhs: &Value, span: Span) -> Result<Value, Trap> {
    if let (Value::Float(a), Value::Float(b)) = (lhs, rhs) {
        return float(op, a.0, b.0, span);
    }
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
    fn project(&self, path: &[Step]) -> &Self {
        let mut value = self;
        for &step in path {
            value = match (value, step) {
                (
                    Value::Variant {
                        tag,
                        value: Some(value),
                    },
                    Step::Payload(i),
                ) if *tag == i => value,
                (Value::Struct(fields), Step::Field(i)) => &fields[i],
                (Value::Array(a), Step::Index(Operand::Int(i), _)) => &a.items[i as usize],
                (Value::Map(m), Step::Index(Operand::Int(i), _)) => m.value(i as u32),
                _ => unreachable!("validated selector"),
            };
        }
        value
    }

    fn project_mut(&mut self, path: &[Step]) -> &mut Self {
        let mut value = self;
        for &step in path {
            value = match (value, step) {
                (Value::Struct(fields), Step::Field(i)) => &mut fields[i],
                (Value::Array(a), Step::Index(Operand::Int(i), _)) => &mut a.items[i as usize],
                (Value::Map(m), Step::Index(Operand::Int(i), _)) => m.value_mut(i as u32),
                _ => unreachable!("validated selector"),
            };
        }
        value
    }
}

impl Slots<'_> {
    fn project(&self, place: &Place, origin: Span) -> Result<&Value, Trap> {
        Ok(self.get(place.root).project(&self.indices(place, origin)?))
    }

    /// Resolve and check indices before taking a mutable reference into the frame.
    fn indices<'p>(
        &self,
        place: &'p Place,
        origin: Span,
    ) -> Result<std::borrow::Cow<'p, [Step]>, Trap> {
        let mut path = std::borrow::Cow::Borrowed(place.path.as_slice());
        let mut start = 0;
        let mut value = self.get(place.root);
        for (n, &step) in place.path.iter().enumerate() {
            if let Step::Index(op, at) = step {
                let i = int(&read(*self, op));
                value = match value.project(&place.path[start..n]) {
                    Value::Array(a) => a
                        .items
                        .get(i as usize)
                        .ok_or_else(|| panic(PANIC_INDEX, at.at(origin)))?,
                    // `MapOp::Index` has found this entry already.
                    Value::Map(m) => m.value(i as u32),
                    _ => unreachable!(),
                };
                start = n + 1;
                path.to_mut()[n] = Step::Index(Operand::Int(i), at);
            }
        }
        Ok(path)
    }

    /// The same place, starting from its owner among the locals of all calls.
    fn absolute(&self, place: &Place, origin: Span) -> Result<Place, Trap> {
        let slot = self.base + place.root;
        let (root, prefix) = match &self.locals[slot] {
            Value::Ref(owner) => (owner.root, owner.path.as_slice()),
            _ => (slot, &[][..]),
        };
        let indices = self.indices(place, origin)?;
        let path = [prefix, indices.as_ref()].concat();
        Ok(Place { root, path })
    }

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
        Operand::Float(bits) => Value::Float(Finite::new(f64::from_bits(bits)).expect("validated")),
        Operand::Bool(b) => Value::Bool(b),
        Operand::Str(id) => Value::Str(Text::Shared(Rc::clone(&slots.strings[id]))),
    }
}

fn int(value: &Value) -> i32 {
    match value {
        Value::Int(n) => *n,
        Value::Float(_)
        | Value::Bool(_)
        | Value::Str(_)
        | Value::Struct(_)
        | Value::Variant { .. }
        | Value::Array(_)
        | Value::Map(_)
        | Value::Held(_)
        | Value::Ref(_)
        | Value::Moved => {
            unreachable!("the validator checks operand types")
        }
    }
}

/// Tests compare lengths before looking at elements. Only scalar data
/// crosses the host boundary, so neither array is cloned.
fn compare(
    a: &Value,
    b: &Value,
    ty: &Ty,
    path: &str,
    env: &mut Env<'_>,
    span: Span,
) -> Result<(), Trap> {
    let field = |name: &str| {
        if path.is_empty() {
            name.to_owned()
        } else {
            format!("{path}.{name}")
        }
    };
    match (a, b, ty) {
        (Value::Array(a), Value::Array(b), Ty::Array(item)) => {
            let len = |array: &Array| Value::Int(array.items.len() as i32);
            env.send(
                crate::lower::EXPECT_LENGTH,
                vec![len(a), len(b), Value::Str(path.into())],
                span,
            )?;
            for (i, (a, b)) in a.items.iter().zip(&b.items).enumerate() {
                compare(a, b, item, &format!("{path}[{i}]"), env, span)?;
            }
        }
        (
            Value::Variant {
                tag: left,
                value: a,
            },
            Value::Variant {
                tag: right,
                value: b,
            },
            ty,
        ) => {
            if left == right
                && let (Some(a), Some(b)) = (a, b)
            {
                compare(
                    a,
                    b,
                    ty.case(*left).1.expect("validated payload"),
                    &field(ty.case(*left).0),
                    env,
                    span,
                )?;
            } else {
                // Equal None values still count as an executed assertion.
                env.send(
                    2,
                    vec![
                        Value::Str(ty.case(*left).0.into()),
                        Value::Str(ty.case(*right).0.into()),
                        Value::Str(path.into()),
                    ],
                    span,
                )?;
            }
        }
        (Value::Struct(a), Value::Struct(b), Ty::Named(def)) => {
            for ((a, b), (name, ty)) in a.iter().zip(b).zip(def.members.fields()) {
                compare(a, b, ty, &field(name), env, span)?;
            }
        }
        _ => {
            let id = match ty {
                Ty::Int => 0,
                Ty::Bool => 1,
                Ty::Float => 4,
                Ty::String => 2,
                _ => unreachable!(),
            };
            env.send(
                id,
                vec![a.clone(), b.clone(), Value::Str(path.into())],
                span,
            )?;
        }
    }
    Ok(())
}

/// How much of an error the message of a test shows.
const DESCRIBED: usize = 1000;

/// Any value for the message of a test, with the names of its type. It stops when `out` is
/// full, because a small value can hold the same long text many times.
fn describe(value: &Value, ty: &Ty, out: &mut String) {
    if out.len() > DESCRIBED {
        return;
    }
    match (value, ty) {
        (Value::Array(array), Ty::Array(item)) => {
            out.push('[');
            for (at, value) in array.items.iter().enumerate() {
                if out.len() > DESCRIBED {
                    return;
                }
                out.push_str(if at > 0 { ", " } else { "" });
                describe(value, item, out);
            }
            out.push(']');
        }
        (Value::Struct(values), Ty::Named(def)) => {
            out.push_str(&format!("{ty}("));
            for (at, (value, (name, ty))) in values.iter().zip(def.members.fields()).enumerate() {
                out.push_str(if at > 0 { ", " } else { "" });
                out.push_str(name);
                out.push_str(": ");
                describe(value, ty, out);
            }
            out.push(')');
        }
        (Value::Variant { tag, value }, ty) => {
            let (name, ty) = ty.case(*tag);
            out.push_str(name);
            if let (Some(value), Some(ty)) = (value, ty) {
                out.push('(');
                describe(value, ty, out);
                out.push(')');
            }
        }
        (Value::Map(_), _) => out.push_str("a map"),
        (Value::Str(text), _) if text.len() > DESCRIBED => {
            let start = text[..text.floor_char_boundary(DESCRIBED)].into();
            out.push_str(&crate::testing::written(&Value::Str(start)));
        }
        (value, _) => out.push_str(&crate::testing::written(value)),
    }
}

fn panic(message: &'static str, span: Span) -> Trap {
    Trap::Panic { message, span }
}
