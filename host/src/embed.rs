//! Embedding API: compile Sugu source in memory, register host functions,
//! and call Sugu functions from Rust. `docs/embedding.md` is the guide.

use std::any::TypeId;
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::diag::{Diagnostic, Span};
use crate::interp::{
    self, Entry, Env, FileError, Finite, ListError, Ran, RunError, Trap, WriteError, WriteMode,
};
use crate::ir::{HostSig, Mode, Services, Ty};
use crate::lexer::is_identifier;

mod jobs;
use jobs::Limits;
pub use jobs::{Done, Job, Running};
mod module;
pub use module::{Arguments, Binds, Crosses, HostKind, HostType, Module, Receives, Returns, Stop};

/// Fuel for each call unless the host sets a budget.
const DEFAULT_FUEL: u64 = 1_000_000;

static NEXT_RUNTIME: AtomicU64 = AtomicU64::new(0);

/// A scalar crossing between Rust and Sugu: `Int`, `Float`, `Bool`, or `String`.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Int(i32),
    /// Always finite in a value from a script.
    Float(f64),
    Bool(bool),
    String(String),
}

impl Value {
    fn ty(&self) -> Ty {
        match self {
            Value::Int(_) => Ty::Int,
            Value::Float(_) => Ty::Float,
            Value::Bool(_) => Ty::Bool,
            Value::String(_) => Ty::String,
        }
    }

    fn into_interp(self) -> interp::Value {
        match self {
            Value::Int(n) => interp::Value::Int(n),
            Value::Float(n) => interp::Value::Float(Finite::unchecked(n)),
            Value::Bool(b) => interp::Value::Bool(b),
            Value::String(text) => interp::Value::Str(text.into()),
        }
    }

    fn from_interp(value: interp::Value) -> Self {
        match value {
            interp::Value::Moved
            | interp::Value::Struct(_)
            | interp::Value::Variant { .. }
            | interp::Value::Array(_)
            | interp::Value::Map(_)
            | interp::Value::Held(_)
            | interp::Value::Ref(_) => {
                unreachable!("the embedding boundary accepts only scalars")
            }
            interp::Value::Int(n) => Value::Int(n),
            interp::Value::Float(n) => Value::Float(n.get()),
            interp::Value::Bool(b) => Value::Bool(b),
            interp::Value::Str(text) => Value::String(text.to_string()),
        }
    }
}

impl From<i32> for Value {
    fn from(n: i32) -> Self {
        Value::Int(n)
    }
}

impl From<f64> for Value {
    fn from(n: f64) -> Self {
        Value::Float(n)
    }
}

impl From<bool> for Value {
    fn from(b: bool) -> Self {
        Value::Bool(b)
    }
}

impl From<String> for Value {
    fn from(text: String) -> Self {
        Value::String(text)
    }
}

impl From<&str> for Value {
    fn from(text: &str) -> Self {
        Value::String(text.into())
    }
}

type ListFolder = dyn FnMut(&str) -> Result<Vec<Entry>, ListError>;

/// Compiles Sugu source and calls its functions, with the host functions
/// registered on it.
///
/// A runtime keeps no execution state between calls. Each call starts with
/// a fresh fuel budget and call stack, so a call that fails leaves the
/// runtime ready for the next one. Host callbacks run on the calling thread
/// and are trusted: fuel does not interrupt them, and a callback panic
/// unwinds out of [`Runtime::call`].
pub struct Runtime {
    id: u64,
    /// Append-only, so a compiled script's host indices stay valid.
    hosts: Vec<Host>,
    modules: crate::lower::Interfaces,
    /// The module in which a Rust type has its name.
    types: HashMap<TypeId, Rc<str>>,
    output: Vec<u8>,
    errors: Vec<u8>,
    input: Option<interp::Input>,
    files: Option<Box<interp::ReadFile<'static>>>,
    lister: Option<Box<ListFolder>>,
    writer: Option<Box<interp::WriteFile<'static>>>,
    programs: Option<Box<interp::RunProgram<'static>>>,
    fuel: u64,
    stop: Option<Arc<AtomicBool>>,
    heap_limit: usize,
}

type Callback = Box<dyn FnMut(Vec<interp::Value>) -> Result<Option<interp::Value>, String>>;

struct Host {
    sig: HostSig,
    callback: Callback,
}

/// Checked source, ready to call. Calls to host functions are bound when the
/// script compiles, so it runs only on the runtime that compiled it.
pub struct Script {
    runtime: u64,
    program: interp::Executable,
    worker: Option<Arc<jobs::Source>>,
    /// The function that has machine code, if any does.
    generated: Option<crate::direct::Entry>,
}

impl Script {
    /// Whether [`Runtime::compile_entry`] could make machine code for its function. Without
    /// it, the script works the same and takes longer. For a job, see [`Done::generated`].
    pub fn generated(&self) -> bool {
        self.generated.is_some()
    }
}

impl Default for Runtime {
    fn default() -> Self {
        Runtime {
            id: NEXT_RUNTIME.fetch_add(1, Ordering::Relaxed),
            hosts: Vec::new(),
            modules: Default::default(),
            types: HashMap::new(),
            output: Vec::new(),
            errors: Vec::new(),
            input: None,
            files: None,
            lister: None,
            writer: None,
            programs: None,
            fuel: DEFAULT_FUEL,
            stop: None,
            heap_limit: interp::DEFAULT_HEAP_LIMIT,
        }
    }
}

impl Runtime {
    /// A runtime with no host functions and the default fuel budget.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the fuel each later call starts with. A call fails with
    /// [`CallError::OutOfFuel`] before a step it cannot afford. Each IR
    /// statement and loop iteration costs one unit. Removing an element
    /// costs one more per group of up to 64 elements shifted. Copying an
    /// array costs one more per element and per field, including nested fields.
    /// Sending or receiving a `Vec<i32>` with [`Runtime::call_as`] costs one per item.
    /// Copying a struct of more than 8 values costs one more per 8 further ones,
    /// and so does a constructor, call or `print` with more than 8 of them.
    /// Building, comparing, printing or exporting text costs one per started
    /// 64 bytes. Joining strings also costs one per part. Map searches cost
    /// one per key compared, plus the text cost for equal-length strings.
    pub fn set_fuel(&mut self, fuel: u64) {
        self.fuel = fuel;
    }

    /// Stop later calls with [`CallError::Cancelled`] when the host sets the flag.
    /// The runtime only reads it. Give each job its own flag, or pass `None` to
    /// stop checking. A callback already running returns before the script stops.
    ///
    /// Set the flag on the runtime before [`Self::compile_entry`] for machine code
    /// that can stop during a loop.
    pub fn set_stop(&mut self, stop: Option<Arc<AtomicBool>>) {
        self.stop = stop;
    }

    /// Offers `input` to later calls through `input#line()` and `input#all()`. Without it, a
    /// call to a function that needs input fails before it runs. Every call goes on
    /// where the last one stopped reading.
    pub fn set_input(&mut self, input: impl std::io::Read + 'static) {
        self.input = Some(interp::Input::new(input));
    }

    /// Offers files to later calls, which read them with `files#read(name)`. `read` gets
    /// names with parts between `/`, none of them empty, `.`, `..` or longer than 255 bytes. `Folder::read` is
    /// one for a folder on disk that it never leaves:
    ///
    /// ```no_run
    /// let mut runtime = sugu::Runtime::new();
    /// let folder = sugu::Folder::open("logs")?;
    /// runtime.set_files(move |name| folder.read(name));
    /// # Ok::<(), std::io::Error>(())
    /// ```
    pub fn set_files(&mut self, read: impl FnMut(&str) -> Result<String, FileError> + 'static) {
        self.files = Some(Box::new(read));
    }

    /// Lets later calls list folders with `files#list(name)`, beside [`Runtime::set_files`].
    /// `list` gets `"."` or a name as there, and gives the entries in any order. Without it,
    /// `files#list` gives `Failed`.
    ///
    /// ```no_run
    /// let mut runtime = sugu::Runtime::new();
    /// let folder = std::rc::Rc::new(sugu::Folder::open("logs")?);
    /// let same = folder.clone();
    /// runtime.set_files(move |name| folder.read(name));
    /// runtime.set_lister(move |name| same.list(name));
    /// # Ok::<(), std::io::Error>(())
    /// ```
    pub fn set_lister(
        &mut self,
        list: impl FnMut(&str) -> Result<Vec<Entry>, ListError> + 'static,
    ) {
        self.lister = Some(Box::new(list));
    }

    /// Lets later calls write files, with `files#create` and `files#overwrite`. `write` gets
    /// a name as [`Runtime::set_files`] does, a text of at most 67,108,864 bytes, and what to
    /// do with a file that is there. `Folder::write` is one for a folder on disk:
    ///
    /// ```no_run
    /// let mut runtime = sugu::Runtime::new();
    /// let folder = sugu::Folder::open("reports")?;
    /// runtime.set_writer(move |name, text, mode| folder.write(name, text, mode));
    /// # Ok::<(), std::io::Error>(())
    /// ```
    pub fn set_writer(
        &mut self,
        write: impl FnMut(&str, &str, WriteMode) -> Result<(), WriteError> + 'static,
    ) {
        self.writer = Some(Box::new(write));
    }

    /// Lets later calls start programs with `process#run`. `run` gets a name and the
    /// arguments, and decides itself what they mean. None of them contains a NUL character.
    /// **A real program can do everything that your app can**, so offer one only to scripts
    /// that you trust as much as the app itself.
    ///
    /// `Programs` waits for each program. If your app ignores the signal `SIGCHLD`, the
    /// system forgets how a program ended, and one that ran gives `RunError::Failed`.
    ///
    /// ```no_run
    /// let mut runtime = sugu::Runtime::new();
    /// let mut programs = sugu::Programs::default();
    /// programs.allow("git", "/usr/bin/git".into());
    /// runtime.set_programs(move |name, args| programs.run(name, args));
    /// ```
    pub fn set_programs(
        &mut self,
        run: impl FnMut(&str, &[&str]) -> Result<Ran, RunError> + 'static,
    ) {
        self.programs = Some(Box::new(run));
    }

    /// Bounds live arrays, maps and computed text in each subsequent call.
    pub fn set_heap_limit(&mut self, bytes: usize) {
        self.heap_limit = bytes;
    }

    /// Makes `function` callable by `name` from scripts compiled afterwards.
    /// Its Rust signature sets its Sugu one: parameters and the `Ok` value
    /// are `i32` (Int), `bool` (Bool), or `String`; `()` returns no value.
    /// An `Err` stops the script with [`CallError::Host`].
    ///
    /// ```
    /// let mut runtime = sugu::Runtime::new();
    /// runtime
    ///     .register("double", |n: i32| -> Result<i32, String> {
    ///         n.checked_mul(2).ok_or_else(|| "too large".into())
    ///     })
    ///     .unwrap();
    /// ```
    pub fn register<F, Args>(&mut self, name: &str, mut function: F) -> Result<(), RegisterError>
    where
        F: HostFn<Args>,
    {
        if !is_identifier(name) {
            return Err(RegisterError::InvalidName(name.into()));
        }
        if crate::lower::PRELUDE.contains(&name)
            || self.hosts.iter().any(|host| host.sig.name == name)
        {
            return Err(RegisterError::Taken(name.into()));
        }
        let (params, ret) = F::signature();
        self.hosts.push(Host {
            sig: HostSig {
                name: name.into(),
                params: params.into_iter().map(|ty| (ty, Mode::Value)).collect(),
                ret,
            },
            callback: Box::new(move |args| {
                let result = function.call(args)?;
                if matches!(&result, Some(interp::Value::Str(s)) if s.len() > i32::MAX as usize) {
                    return Err("returned string exceeds 2147483647 bytes".into());
                }
                Ok(result)
            }),
        });
        Ok(())
    }

    /// Checks `source` as a library: a list of functions, with no `main`
    /// required. It may call the host functions and import the modules registered so far.
    pub fn compile(&self, source: &str) -> Result<Script, CompileError> {
        self.prepare(source, None)
    }

    fn prepare(&self, source: &str, entry: Option<&str>) -> Result<Script, CompileError> {
        let hosts: Vec<HostSig> = self.hosts.iter().map(|host| host.sig.clone()).collect();
        let program = crate::compile_embedded(source, &hosts, &self.modules)?;
        Ok(Script {
            runtime: self.id,
            worker: program.modules[""]
                .functions
                .values()
                .any(|f| f.needs.has(Services::JOBS))
                .then(|| Arc::new(jobs::Source::new(self, source, entry))),
            generated: entry.and_then(|name| {
                crate::direct::Entry::prepare(&program, name, self.stop.is_some())
            }),
            program: interp::Executable::link(program),
        })
    }

    /// Like [`Runtime::compile`], and also prepares machine code for calls of the function
    /// `entry`, where this build and system can. Results, limits and errors are the same
    /// either way. [`Script::generated`] says whether the code was generated.
    ///
    /// When `entry` submits a job, the worker can generate its calculation instead.
    /// Check [`Done::generated`] after joining. A worker always checks for cancellation.
    ///
    /// To cancel a running entry, call [`Self::set_stop`] with a flag before compiling.
    /// Each call reads the current flag. If the first flag arrives after compilation,
    /// calls with a flag use the slower interpreter until you recompile.
    ///
    /// Use it for scripts that you trust not to be hostile. A mistake in the interpreter is
    /// a wrong result, and one in generated code can damage the memory of your app.
    ///
    /// ```
    /// let mut runtime = sugu::Runtime::new();
    /// let source = "fn half(row: Array<Int>) -> Array<Int> {
    ///     for x in &mut row { x /= 2 }
    ///     return move row
    /// }";
    /// let script = runtime.compile_entry(source, "half")?;
    /// let row: Vec<i32> = runtime.call_as(&script, "half", (vec![8, 6],))?;
    /// assert_eq!(row, [4, 3]);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn compile_entry(&self, source: &str, entry: &str) -> Result<Script, CompileError> {
        self.prepare(source, Some(entry))
    }

    /// Calls the script function `name` and returns its result, or `None`
    /// when it returns no value. Arguments are checked against its
    /// parameters before anything runs.
    pub fn call(
        &mut self,
        script: &Script,
        name: &str,
        args: &[Value],
    ) -> Result<Option<Value>, CallError> {
        let func = self.find(script, name)?;
        let aggregate = match &func.code.ret {
            Some(Ty::Array(_)) => Some("an array"),
            Some(Ty::Map(_)) => Some("a map"),
            Some(Ty::Named(def)) if !def.members.cases().is_empty() => Some("an enum"),
            Some(Ty::Named(def)) if def.is_foreign() => Some("a type of the host"),
            Some(Ty::Named(_)) => Some("a struct"),
            Some(Ty::Variant(types)) if types.error.is_some() => Some("a Result"),
            Some(Ty::Variant(_)) => Some("an Option"),
            _ => None,
        };
        if let Some(kind) = aggregate {
            return Err(CallError::Arguments(format!(
                "`{name}` returns {kind}, but `call` accepts only scalar results"
            )));
        }
        if func
            .code
            .param_modes
            .iter()
            .any(|mode| *mode != Mode::Value)
        {
            return Err(CallError::Arguments(format!(
                "`{name}` takes a borrow, but the host passes only values"
            )));
        }
        let params = &func.code.locals[..func.code.param_modes.len()];
        if args.len() != params.len() {
            return Err(CallError::Arguments(format!(
                "`{name}` takes {} argument(s), but {} were given",
                params.len(),
                args.len()
            )));
        }
        for (arg, param) in args.iter().zip(params) {
            if arg.ty() != param.ty {
                return Err(CallError::Arguments(format!(
                    "argument `{}` of `{name}` expects {}, found {}",
                    param.name,
                    param.ty.name(),
                    arg.ty().name()
                )));
            }
        }

        let args = args
            .iter()
            .cloned()
            .map(Value::into_interp)
            .map(interp::Incoming::Value)
            .collect::<Vec<_>>();
        Self::validate(func, name, &args)?;
        let result = self.run(script, func, name, args)?;
        Ok(result.map(Value::from_interp))
    }

    /// Like [`Runtime::call`], with Rust types on both sides. They can include a
    /// [`HostType`], an `Option` or a `Result`, and `()` stands for no result. A whole
    /// argument or result can also be a `Vec<i32>` for `Array<Int>`. A type that doesn't match the script's
    /// function gives [`CallError::Arguments`], and nothing runs.
    pub fn call_as<R: Receives>(
        &mut self,
        script: &Script,
        name: &str,
        args: impl Arguments,
    ) -> Result<R, CallError> {
        let func = self.find(script, name)?;
        self.compare(func, name, args.shapes(), R::shape())?;
        let args = args.into_values();
        Self::validate(func, name, &args)?;
        #[cfg(generator)]
        if let Some(entry) = &script.generated
            && entry.name.as_ref() == name
            && (entry.cancellable || self.stop.is_none())
        {
            return entry
                .call(
                    &func.code,
                    args,
                    self.fuel,
                    self.heap_limit,
                    self.stop.as_deref(),
                    false,
                )
                .map(|(items, _)| R::integers(items));
        }
        let result = self.run(script, func, name, args)?;
        Ok(R::receive(result))
    }

    fn find<'s>(
        &self,
        script: &'s Script,
        name: &str,
    ) -> Result<&'s interp::LinkedFunction, CallError> {
        if script.runtime != self.id {
            return Err(CallError::ForeignScript);
        }
        if self
            .stop
            .as_ref()
            .is_some_and(|s| s.load(Ordering::Relaxed))
        {
            return Err(CallError::Cancelled);
        }
        // The compiler's own functions begin with a digit, which no source can write.
        let hidden = name.starts_with(|c: char| c.is_ascii_digit());
        let found = script.program.function("", name).filter(|_| !hidden);
        found.ok_or_else(|| CallError::UnknownFunction(name.into()))
    }

    fn compare(
        &self,
        func: &interp::LinkedFunction,
        name: &str,
        args: Vec<module::Shape>,
        result: Option<module::Shape>,
    ) -> Result<(), CallError> {
        let modes = &func.code.param_modes;
        let params = func.code.locals.iter().zip(modes);
        let same = args.len() == modes.len()
            && params.zip(&args).all(|((param, mode), arg)| {
                *mode == Mode::Value && self.stands_for(arg, &param.ty)
            });
        let returns = match (&func.code.ret, &result) {
            (None, None) => true,
            (Some(ty), Some(shape)) => self.stands_for(shape, ty),
            _ => false,
        };
        if same && returns {
            return Ok(());
        }
        let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
        let result = result.map_or(String::new(), |result| format!(" -> {result}"));
        Err(CallError::Arguments(format!(
            "the script's `{name}` isn't a `{name}({}){result}`",
            args.join(", ")
        )))
    }

    fn validate(
        func: &interp::LinkedFunction,
        name: &str,
        args: &[interp::Incoming],
    ) -> Result<(), CallError> {
        for (arg, param) in args.iter().zip(&func.code.locals) {
            let arg = match arg {
                interp::Incoming::Value(arg) => arg,
                interp::Incoming::Integers(items) => {
                    if items.len() > i32::MAX as usize {
                        return Err(CallError::Arguments(format!(
                            "argument `{}` of `{name}` exceeds 2147483647 items",
                            param.name
                        )));
                    }
                    continue;
                }
            };
            if interp::longest_text(arg) > i32::MAX as usize {
                return Err(CallError::Arguments(format!(
                    "argument `{}` of `{name}` exceeds 2147483647 bytes",
                    param.name
                )));
            }
            if !arg.finite() {
                return Err(CallError::Arguments(format!(
                    "argument `{}` of `{name}` has a number that isn't finite",
                    param.name
                )));
            }
        }
        Ok(())
    }

    /// Runs a function whose arguments and result were compared.
    fn run(
        &mut self,
        script: &Script,
        func: &interp::LinkedFunction,
        name: &str,
        args: Vec<interp::Incoming>,
    ) -> Result<Option<interp::Value>, CallError> {
        let mut limits = Limits::new(self);
        self.execute(&script.program, func, name, args, &mut limits, false)
            .map(|(value, _)| value)
    }

    fn execute(
        &mut self,
        program: &interp::Executable,
        func: &interp::LinkedFunction,
        name: &str,
        args: Vec<interp::Incoming>,
        limits: &mut Limits,
        submit: bool,
    ) -> Result<(Option<interp::Value>, Option<Box<interp::Pending>>), CallError> {
        limits.check()?;
        let mut missing = func.code.needs;
        if submit {
            missing = missing.without(Services::JOBS);
        }
        if self.input.is_some() {
            missing = missing.without(Services::INPUT);
        }
        if self.files.is_some() {
            missing = missing.without(Services::FILE_READ);
        }
        if self.writer.is_some() {
            missing = missing.without(Services::FILE_WRITE);
        }
        if self.programs.is_some() {
            missing = missing.without(Services::PROGRAMS);
        }
        if !missing.is_empty() {
            return Err(CallError::MissingService {
                function: name.into(),
                service: missing.to_string(),
            });
        }

        let hosts = &mut self.hosts;
        let mut host = |id: usize, args| (hosts[id].callback)(args);
        let mut lister = self.lister.as_deref_mut();
        let mut read = self.files.as_deref_mut().map(|read| {
            move |name: &str| match name.strip_suffix('/') {
                Some(name) => interp::listing(match &mut lister {
                    Some(list) => list(name),
                    None => Err(ListError::Failed),
                }),
                None => read(name),
            }
        });
        let env = Env {
            out: &mut self.output,
            err: Some(&mut self.errors),
            input: self.input.as_mut(),
            files: read.as_mut().map(|read| read as _),
            writer: self.writer.as_deref_mut().map(|writer| writer as _),
            programs: self.programs.as_deref_mut().map(|programs| programs as _),
            host: &mut host,
            fuel: Some(limits.fuel),
            stop: limits.stop.as_deref(),
            heap_limit: limits.heap,
        };
        let traced = interp::trace(program, func, args, env, false);
        limits.fuel = traced.fuel.unwrap();
        let value = traced
            .returned
            .map_err(|(module, trap)| Self::failure(program, &module, trap))?;
        Ok((value, traced.pending))
    }

    fn failure(program: &interp::Executable, module: &str, trap: Trap) -> CallError {
        match trap {
            Trap::Panic { message, span } => CallError::Panic {
                message,
                span,
                module: module.to_string(),
            },
            Trap::OutOfFuel => CallError::OutOfFuel,
            Trap::Cancelled => CallError::Cancelled,
            Trap::Host {
                host,
                message,
                span,
            } => CallError::Host {
                function: program.hosts[host].name.clone(),
                message,
                span,
            },
            Trap::Output(_) => unreachable!("writing to a Vec cannot fail"),
        }
    }

    /// Returns the text `print` has written since the last call to this
    /// method, including output from calls that failed.
    pub fn take_output(&mut self) -> String {
        String::from_utf8(std::mem::take(&mut self.output)).expect("`print` writes UTF-8 text")
    }

    /// Like [`Runtime::take_output`], for what `printError` has written.
    pub fn take_errors(&mut self) -> String {
        String::from_utf8(std::mem::take(&mut self.errors)).expect("`printError` writes UTF-8 text")
    }
}

mod sealed {
    pub trait Sealed {}
    pub trait Callable<Args> {}
    impl Sealed for i32 {}
    impl Sealed for f64 {}
    impl Sealed for bool {}
    impl Sealed for String {}
    impl Sealed for () {}
}

/// A Rust type that stands for a Sugu type in a host function signature:
/// `i32` is Int, `f64` is Float, `bool` is Bool, `String` is String.
pub trait ScriptType: sealed::Sealed + Sized {
    #[doc(hidden)]
    const TY: Ty;
    #[doc(hidden)]
    fn from_value(value: interp::Value) -> Self;
    #[doc(hidden)]
    fn into_value(self) -> interp::Value;
}

impl ScriptType for i32 {
    const TY: Ty = Ty::Int;
    fn from_value(value: interp::Value) -> Self {
        match value {
            interp::Value::Int(n) => n,
            _ => unreachable!("the checker matched the argument types"),
        }
    }
    fn into_value(self) -> interp::Value {
        interp::Value::Int(self)
    }
}

impl ScriptType for f64 {
    const TY: Ty = Ty::Float;
    fn from_value(value: interp::Value) -> Self {
        match value {
            interp::Value::Float(n) => n.get(),
            _ => unreachable!("the checker matched the argument types"),
        }
    }
    fn into_value(self) -> interp::Value {
        interp::Value::Float(Finite::unchecked(self))
    }
}

impl ScriptType for bool {
    const TY: Ty = Ty::Bool;
    fn from_value(value: interp::Value) -> Self {
        match value {
            interp::Value::Bool(b) => b,
            _ => unreachable!("the checker matched the argument types"),
        }
    }
    fn into_value(self) -> interp::Value {
        interp::Value::Bool(self)
    }
}

impl ScriptType for String {
    const TY: Ty = Ty::String;
    fn from_value(value: interp::Value) -> Self {
        match value {
            interp::Value::Str(text) => text.to_string(),
            _ => unreachable!("the checker matched the argument types"),
        }
    }
    fn into_value(self) -> interp::Value {
        interp::Value::Str(self.into())
    }
}

/// The `Ok` type of a host function: a [`ScriptType`], or `()` for a
/// function that returns no value.
pub trait HostReturn: sealed::Sealed {
    #[doc(hidden)]
    const TY: Option<Ty>;
    #[doc(hidden)]
    fn into_value(self) -> Option<interp::Value>;
}

impl<T: ScriptType> HostReturn for T {
    const TY: Option<Ty> = Some(T::TY);
    fn into_value(self) -> Option<interp::Value> {
        Some(ScriptType::into_value(self))
    }
}

impl HostReturn for () {
    const TY: Option<Ty> = None;
    fn into_value(self) -> Option<interp::Value> {
        None
    }
}

/// A Rust closure or function that [`Runtime::register`] accepts: up to four
/// [`ScriptType`] parameters, returning `Result<R, String>` where `R` is a
/// [`HostReturn`]. `Args` is the parameter tuple; Rust infers it.
/// This trait is sealed so a registration cannot supply a signature that
/// disagrees with its argument or return conversions.
pub trait HostFn<Args>: sealed::Callable<Args> + 'static {
    #[doc(hidden)]
    fn signature() -> (Vec<Ty>, Option<Ty>);
    #[doc(hidden)]
    fn call(&mut self, args: Vec<interp::Value>) -> Result<Option<interp::Value>, String>;
}

macro_rules! host_fn {
    ($($arg:ident),*) => {
        impl<F, R, $($arg),*> sealed::Callable<($($arg,)*)> for F
        where
            F: FnMut($($arg),*) -> Result<R, String> + 'static,
            R: HostReturn,
            $($arg: ScriptType,)*
        {}

        impl<F, R, $($arg),*> HostFn<($($arg,)*)> for F
        where
            F: FnMut($($arg),*) -> Result<R, String> + 'static,
            R: HostReturn,
            $($arg: ScriptType,)*
        {
            fn signature() -> (Vec<Ty>, Option<Ty>) {
                (vec![$($arg::TY),*], R::TY)
            }

            #[allow(non_snake_case, unused_mut, unused_variables)]
            fn call(&mut self, args: Vec<interp::Value>) -> Result<Option<interp::Value>, String> {
                let mut args = args.into_iter();
                $(let $arg = $arg::from_value(args.next().expect("the checker matched the arity"));)*
                self($($arg),*).map(HostReturn::into_value)
            }
        }
    };
}

host_fn!();
host_fn!(A);
host_fn!(A, B);
host_fn!(A, B, C);
host_fn!(A, B, C, D);

/// Source that failed to compile.
#[derive(Debug)]
pub enum CompileError {
    /// The source is invalid. Diagnostics follow the order `docs/alpha.md`
    /// describes.
    Source(Vec<Diagnostic>),
    /// The compiler rejected its own output: a compiler bug, not a source
    /// error.
    Internal(String),
}

/// A call that did not finish. Effects that happened before the failure,
/// such as host callbacks and `print` output, are not rolled back.
#[derive(Debug)]
pub enum CallError {
    /// The script has no function by this name. Nothing ran.
    UnknownFunction(String),
    /// Arguments do not match, or the host cannot receive the result. Nothing ran.
    Arguments(String),
    /// The script was compiled by a different runtime. Nothing ran.
    ForeignScript,
    /// The function needs a service that the host doesn't offer, such as
    /// [`Runtime::set_input`], [`Runtime::set_files`], [`Runtime::set_writer`] or [`Runtime::set_programs`]. Nothing ran.
    MissingService { function: String, service: String },
    /// A Sugu panic at the operation or call that caused it, including
    /// an index out of range or a request beyond the heap limit.
    Panic {
        message: &'static str,
        span: Span,
        /// The library module that `span` belongs to, such as `std::math`. Empty
        /// for the script itself.
        module: String,
    },
    /// The call used up its fuel.
    OutOfFuel,
    /// The host asked the call to stop through [`Runtime::set_stop`].
    Cancelled,
    /// The host function called at `span` returned an error.
    Host {
        function: String,
        message: String,
        span: Span,
    },
}

/// A name or module that [`Runtime::register`] or [`Module::register`] refused.
#[derive(Debug, PartialEq, Eq)]
pub enum RegisterError {
    /// Scripts cannot call this name: it is not an identifier, or it is a
    /// keyword or reserved word.
    InvalidName(String),
    /// `print` or an already registered host function has this name.
    Taken(String),
    /// The interface of a host module has mistakes, or what was bound doesn't match it.
    /// Each problem names the function or type.
    Module {
        module: String,
        problems: Vec<String>,
    },
}

impl fmt::Display for CompileError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            CompileError::Source(diagnostics) => {
                let lines: Vec<String> = diagnostics.iter().map(|d| d.to_string()).collect();
                f.write_str(&lines.join("\n"))
            }
            CompileError::Internal(error) => {
                write!(f, "internal compiler error: {error}")
            }
        }
    }
}

impl fmt::Display for CallError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            CallError::UnknownFunction(name) => write!(f, "the script has no function `{name}`"),
            CallError::Arguments(message) => f.write_str(message),
            CallError::ForeignScript => f.write_str("the script was compiled by another runtime"),
            CallError::MissingService { function, service } => {
                write!(
                    f,
                    "`{function}` needs {service}, which the host doesn't offer"
                )
            }
            CallError::Panic {
                message,
                span,
                module,
            } => {
                let place = if module.is_empty() { "" } else { ":" };
                let (line, col) = (span.line, span.col);
                write!(f, "panic: {message} at {module}{place}{line}:{col}")
            }
            CallError::OutOfFuel => f.write_str("the call ran out of fuel"),
            CallError::Cancelled => f.write_str("the call was cancelled"),
            CallError::Host {
                function,
                message,
                span,
            } => write!(
                f,
                "host function `{function}` failed at {}:{}: {message}",
                span.line, span.col
            ),
        }
    }
}

impl fmt::Display for RegisterError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            RegisterError::InvalidName(name) => {
                write!(f, "`{name}` is not a name scripts can call")
            }
            RegisterError::Taken(name) => write!(f, "`{name}` already exists"),
            RegisterError::Module { module, problems } => {
                write!(f, "`{module}` can't be registered")?;
                problems
                    .iter()
                    .try_for_each(|problem| write!(f, "\n  {problem}"))
            }
        }
    }
}

impl std::error::Error for CompileError {}
impl std::error::Error for CallError {}
impl std::error::Error for RegisterError {}
