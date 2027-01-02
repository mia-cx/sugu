//! A directory is a package. Discover files, publish their interfaces, then
//! check bodies in any order. No import needs another module's implementation.

use crate::gather::Gather;
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::cache::{Digest, sha256};
use crate::emit_c;
use crate::incremental::{self, Checks, Entry, Kind};
use crate::interface::{Interface, public_imports};
use crate::ir::{HostSig, Module, Program, Services, Symbol};
use crate::native::{Inputs, Unit};
use crate::repeat::Index;
use crate::{
    Code, CompileError, Diagnostic, Span, ast, fmt, lexer, library, lower, parser, validate,
};

/// Everything wrong with a program, or a compiler bug.
#[derive(Debug)]
pub enum Error {
    Program(Vec<Problem>),
    Internal(String),
}

#[derive(Debug)]
pub enum Problem {
    /// About a whole file, such as one that can't be read.
    File {
        code: Code,
        path: PathBuf,
        message: String,
    },
    Source(PathBuf, Vec<Diagnostic>),
}

impl Problem {
    fn path(&self) -> &Path {
        match self {
            Problem::File { path, .. } | Problem::Source(path, _) => path,
        }
    }
}

impl From<Problem> for Error {
    fn from(problem: Problem) -> Self {
        Error::Program(vec![problem])
    }
}

/// Converts a canonical module name back to the file the user supplied.
pub fn source_path(root: &Path, module: &str) -> PathBuf {
    if module.is_empty() {
        return root.to_owned();
    }
    if library::owns(module) {
        return module.into();
    }
    let mut path = root.to_owned();
    path.extend(module.split("::"));
    path.set_extension("sg");
    path
}

/// A cached interface omits private operations and implicit releases.
/// Inspect the complete IR when the target has no allocator.
fn require_no_alloc(root: &Path, program: &Program) -> Result<(), Error> {
    let mut problems = Vec::new();
    for (name, module) in &program.modules {
        let errors: Vec<_> = module
            .functions
            .iter()
            // What a list function makes belongs to its caller, which then needs one itself.
            .filter(|(name, _)| lower::test_in(name).is_none() && !lower::built_in(name))
            .filter_map(|(_, f)| {
                let span = f.allocation()?;
                Some(Diagnostic::new(
                    Code::NeedsAllocator,
                    span,
                    "creating text or owning, growing or freeing an array or map requires an allocator",
                ))
            })
            .collect();
        if !errors.is_empty() {
            problems.push(Problem::Source(source_path(root, name), errors));
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(Error::Program(problems))
    }
}

/// The interface file for each `host::` module that a page or another caller supplies.
/// Without any, a library still has the exports of main.sg as its entry points.
pub type Hosts = [(String, PathBuf)];

#[derive(Clone, Copy)]
pub(crate) enum Target<'a> {
    Program,
    Library(&'a Hosts),
    Interfaces,
}

impl Target<'_> {
    /// Without the app, errors about the entry point and services would be misleading.
    pub(crate) fn missing_app(self, file: &ast::File) -> Option<Diagnostic> {
        if matches!(self, Self::Interfaces) {
            return None;
        }
        for import in &file.imports {
            let [root, name] = import.path.as_slice() else {
                continue;
            };
            let message = match (root.as_str(), name.as_str(), self) {
                ("host", _, Self::Library(hosts)) => {
                    if hosts.iter().any(|(given, _)| given == name) {
                        continue;
                    }
                    format!("for `host::{name}`, give its interface with `--host {name}=FILE`")
                }
                ("host", _, _) | ("std", "jobs", _) => format!(
                    "only an app offers `{root}::{name}`, so this command can't check a plugin that uses it"
                ),
                _ => continue,
            };
            return Some(Diagnostic::new(Code::UnknownModule, import.span, message));
        }
        None
    }
}

/// Checks even files the entry point doesn't use yet. A library must also fit JavaScript.
pub fn check(
    path: &Path,
    library: Option<&Hosts>,
    reuse: bool,
    no_alloc: bool,
) -> Result<Vec<String>, Error> {
    let (program, repeats) = if path.is_dir() || library.is_some() {
        // The cache doesn't know what the caller supplies.
        let checks = (reuse && !no_alloc && library.is_none()).then(Checks::open);
        let compiled = package(path, Purpose::Check, library, checks.flatten().as_ref())?;
        if library.is_some() {
            javascript(path, library)?;
        }
        (compiled.program, compiled.repeats)
    } else {
        let mut repeats = Index::default();
        let file = file_with_tests(path, true, Some(&mut repeats))?;
        (file.program, repeats)
    };
    if no_alloc {
        require_no_alloc(path, &program)?;
    }
    Ok(repeats.warnings(path))
}

/// Compiles a file or a whole package, with its tests. Neither needs a `main`.
pub fn compile_tests(path: &Path, library: Option<&Hosts>) -> Result<Program, Error> {
    Ok(parts(path, library)?.program)
}

/// A program with its tests, and what is needed to compile a module of it again.
pub struct Parts {
    pub program: Program,
    pub interfaces: lower::Interfaces,
}

pub fn parts(path: &Path, library: Option<&Hosts>) -> Result<Parts, Error> {
    if path.is_dir() || library.is_some() {
        let Compiled {
            program,
            interfaces,
            ..
        } = package(path, Purpose::Test, library, None)?;
        return Ok(Parts {
            program,
            interfaces,
        });
    }
    file_with_tests(path, false, None)
}

/// The text of one module of the program at `root`.
pub fn source(root: &Path, module: &str) -> Result<String, Error> {
    Ok(read(&source_path(root, module))?)
}

fn file_with_tests(
    path: &Path,
    require_main: bool,
    repeats: Option<&mut Index>,
) -> Result<Parts, Error> {
    let compiled = crate::compile_tests(&read(path)?, require_main, repeats);
    let (program, interfaces) = compiled.map_err(|error| in_file(path, error))?;
    Ok(Parts {
        program,
        interfaces,
    })
}

/// Compiles a single file or the modules reachable from a package's main.sg.
pub fn compile(path: &Path) -> Result<Program, Error> {
    if path.is_dir() {
        Ok(package(path, Purpose::Run, None, None)?.program)
    } else {
        compile_file(path)
    }
}

/// Generates the JavaScript module for a program or a library.
pub fn javascript(path: &Path, library: Option<&Hosts>) -> Result<String, Error> {
    let program = match library {
        Some(_) => package(path, Purpose::Run, library, None)?.program,
        None => compile(path)?,
    };
    let file = |module: &str| source_path(path, module);
    crate::emit_js::emit(&program, |module| {
        file(module).to_string_lossy().into_owned()
    })
    .map_err(|missing| {
        let message = format!(
            "`{}` needs {}, which JavaScript output can't do yet",
            missing.function, missing.what
        );
        let problem = Diagnostic::new(Code::UnsupportedFeature, missing.origin, message);
        Problem::Source(file(&missing.module), vec![problem]).into()
    })
}

fn js_hosts(files: &Hosts, interfaces: &mut lower::Interfaces) -> Result<Vec<HostSig>, Error> {
    let mut hosts = Vec::new();
    for (name, path) in files {
        let module = format!("{}{name}", library::HOST);
        let problem = |code, message| Problem::File {
            code,
            path: path.clone(),
            message,
        };
        if !lexer::is_identifier(name) {
            return Err(problem(
                Code::InvalidModulePath,
                format!("invalid host module name `{name}`"),
            )
            .into());
        }
        if interfaces.contains_key(module.as_str()) {
            return Err(problem(
                Code::DuplicateName,
                format!("host module `{module}` given twice"),
            )
            .into());
        }
        let interface = Interface::parse(&module, &read(path)?)
            .map_err(|errors| Problem::Source(path.clone(), errors))?;
        crate::emit_js::boundary(&interface).map_err(|d| Problem::Source(path.clone(), vec![d]))?;
        for export in &interface.exports {
            let full = lower::host_function(&module, &export.name);
            hosts.push(export.signature.host(full));
        }
        interfaces.insert(module.into(), Some(interface));
    }
    Ok(hosts)
}

/// A checked program. Whoever runs it asks for its modules one by one, and only for those
/// that it has no result for yet.
pub struct Plan {
    main: Symbol,
    entry: Entry,
    program: Program,
    /// Modules that passed an earlier check and are only lowered if someone asks.
    unchanged: BTreeMap<Rc<str>, (Hit, OnceCell<Module>)>,
    interfaces: lower::Interfaces,
    identities: BTreeMap<Rc<str>, Digest>,
}

/// Checks a single file or the modules reachable from a package's main.sg. With `reuse`,
/// what passed before isn't parsed again, and each module of a package gets an identity.
/// A file on its own is compiled faster than its results are found.
pub fn plan(path: &Path, reuse: bool) -> Result<Plan, Error> {
    let reuse = reuse && path.is_dir();
    plan_with(path, reuse.then(Checks::open).flatten().as_ref(), reuse)
}

fn plan_with(path: &Path, checks: Option<&Checks>, reuse: bool) -> Result<Plan, Error> {
    if !path.is_dir() {
        let program = compile_file(path)?;
        let main = program.main.clone().expect("a program has `main`");
        return Ok(Plan {
            entry: Entry::new(&program.modules[&main.module]),
            main,
            program,
            unchanged: BTreeMap::new(),
            interfaces: lower::Interfaces::new(),
            identities: BTreeMap::new(),
        });
    }
    let Compiled {
        program,
        interfaces,
        sources,
        unchanged,
        ..
    } = package(path, Purpose::Run, None, checks)?;
    let mut identities = BTreeMap::new();
    if let Some(compiler) = reuse.then(|| incremental::compiler("run-v1")).flatten() {
        let mut identify = |name: &Rc<str>, used: &[Digest]| {
            let identity = incremental::identity(&compiler, name, &sources[name], used);
            identities.insert(name.clone(), identity);
        };
        for (name, module) in &program.modules {
            let used: Vec<_> = incremental::used(name, module, &interfaces)
                .into_iter()
                .collect();
            identify(name, &used);
        }
        for hit in &unchanged {
            identify(&hit.name, &hit.record.used);
        }
    }
    let entry = match program.modules.get("main") {
        Some(module) => Entry::new(module),
        None => {
            let main = unchanged.iter().find(|hit| hit.name.as_ref() == "main");
            main.and_then(|hit| hit.record.entry)
                .expect("a program has `main`")
        }
    };
    let unchanged = unchanged
        .into_iter()
        .map(|hit| (hit.name.clone(), (hit, OnceCell::new())));
    Ok(Plan {
        main: Symbol {
            module: "main".into(),
            name: entry.function.into(),
        },
        entry,
        program,
        unchanged: unchanged.gather(),
        interfaces,
        identities,
    })
}

impl Plan {
    pub fn main(&self) -> &Symbol {
        &self.main
    }

    /// Where `main` stands.
    pub fn origin(&self) -> Span {
        self.entry.origin
    }

    pub fn takes_arguments(&self) -> bool {
        self.entry.takes_arguments
    }

    pub fn needs(&self) -> Services {
        self.entry.needs
    }

    /// Stands for the compiler, the name and source of a module, and the declarations that it
    /// uses from others. Results with the same identity are the same. `None` if results of
    /// this module must not be kept.
    pub fn identity(&self, module: &str) -> Option<&Digest> {
        self.identities.get(module)
    }

    /// The IR of one module, from the very source that was checked. An error is a mistake
    /// of the compiler or a damaged cache.
    pub fn module(&self, name: &str) -> Result<&Module, Error> {
        if let Some(module) = self.program.modules.get(name) {
            return Ok(module);
        }
        let (hit, lowered) = &self.unchanged[name];
        if let Some(module) = lowered.get() {
            return Ok(module);
        }
        let module = self.lower(hit)?;
        Ok(lowered.get_or_init(|| module))
    }

    fn lower(&self, hit: &Hit) -> Result<Module, Error> {
        let name = &hit.name;
        let wrong = || Error::Internal(format!("cannot compile the checked module `{name}`"));
        let file = parser::parse(lexer::lex(&hit.source)).map_err(|_| wrong())?;
        let mut interfaces = lower::Interfaces::new();
        let imports = file.imports.iter().map(|import| import.path.join("::"));
        for name in imports.map(Rc::from).chain([name.clone()]) {
            let interface = match (self.interfaces.get(&name), self.unchanged.get(&name)) {
                (Some(Some(interface)), _) => interface.clone(),
                (_, Some((hit, _))) => {
                    Interface::parse(&name, &hit.record.interface).map_err(|_| wrong())?
                }
                _ => return Err(wrong()),
            };
            interfaces.insert(name, Some(interface));
        }
        let main = *name == self.main.module;
        let module =
            lower::module(name, &file, &interfaces, &[], main, false).map_err(|_| wrong())?;
        let mut program = Program {
            main: None,
            modules: BTreeMap::from([(name.clone(), module)]),
            hosts: Vec::new(),
        };
        validate::partial(&program, &interfaces, None)
            .map_err(|error| Error::Internal(format!("invalid IR {error}")))?;
        Ok(program.modules.remove(name).expect("just inserted"))
    }

    /// All of it, for the interpreter.
    pub fn program(mut self) -> Result<Program, Error> {
        for name in self.unchanged.keys() {
            self.module(name)?;
        }
        for (name, (_, lowered)) in self.unchanged {
            let module = lowered.into_inner().expect("lowered above");
            self.program.modules.insert(name, module);
        }
        self.program.main = Some(self.main);
        Ok(self.program)
    }
}

/// Prepares all reachable modules in link order. A checked module still
/// needs lowering if its object is missing for this C compiler.
pub fn build_inputs(path: &Path, reuse: bool, no_alloc: bool) -> Result<Inputs, Error> {
    if no_alloc || !path.is_dir() {
        let program = compile(path)?;
        if no_alloc {
            require_no_alloc(path, &program)?;
        }
        let counted = program
            .modules
            .values()
            .any(crate::ir::Module::computes_text);
        let units = program.modules.iter().map(|(name, module)| {
            let path = source_path(path, name);
            let interfaces = Default::default();
            let c = emit_c::unit(
                &program,
                &interfaces,
                name,
                module,
                &path.to_string_lossy(),
                counted,
            );
            (path, Unit::Source(c))
        });
        return Ok(Inputs {
            units: units.collect(),
            counted,
        });
    }
    let checks = reuse.then(Checks::open).flatten();
    let compiled = package(path, Purpose::Build, None, checks.as_ref())?;
    Ok(compiled.into_inputs(path))
}

/// Formats a file, or every file of a package, and with `write` saves it. Returns
/// the files whose layout changes, and what is wrong with files left as they are.
pub fn format(path: &Path, write: bool) -> Result<(Vec<PathBuf>, Vec<Problem>), Error> {
    let mut problems = Vec::new();
    let files = if path.is_dir() {
        sources(path, &mut problems)?
    } else {
        vec![path.to_owned()]
    };
    let mut changed = Vec::new();
    for file in files {
        let source = match read(&file) {
            Ok(source) => source,
            Err(problem) => {
                problems.push(problem);
                continue;
            }
        };
        if let Err(error) = parser::parse_either(&source) {
            problems.push(Problem::Source(file, vec![*error]));
            continue;
        }
        let Some(formatted) = fmt::format(&source) else {
            let message = format!("formatting would change what `{}` means", file.display());
            return Err(Error::Internal(message));
        };
        if formatted == source {
            continue;
        }
        if write && let Err(error) = replace(&file, &source, &formatted) {
            problems.push(Problem::File {
                code: Code::UnreadableFile,
                message: format!("cannot write `{}`: {error}", file.display()),
                path: file,
            });
            continue;
        }
        changed.push(file);
    }
    Ok((changed, problems))
}

/// Swaps `old` for the new text in one step, so an interruption can't leave half
/// a file. Leaves a file alone that somebody saved in the meantime.
fn replace(path: &Path, old: &str, text: &str) -> std::io::Result<()> {
    // Through links, so a link stays one.
    let path = fs::canonicalize(path)?;
    let name = path
        .file_name()
        .expect("a file has a name")
        .to_string_lossy();
    let unfinished = path.with_file_name(format!(".{name}.{}", std::process::id()));
    // Fails if the name is taken, by a file or by a link to somewhere else.
    let mut file = fs::File::create_new(&unfinished)?;
    let mut write = || {
        file.write_all(text.as_bytes())?;
        // A script stays executable.
        file.set_permissions(fs::metadata(&path)?.permissions())?;
        if fs::read(&path)? != old.as_bytes() {
            return Err(std::io::Error::other("it changed while it was formatted"));
        }
        fs::rename(&unfinished, &path)
    };
    write().inspect_err(|_| {
        let _ = fs::remove_file(&unfinished);
    })
}

/// What a command works on. A `main.sg` that imports its neighbours or exports anything
/// stands for its folder. Any other file stands for itself.
pub fn entry(path: PathBuf) -> PathBuf {
    // As in a package, a link isn't the entry module.
    let is_main = path.file_name().is_some_and(|name| name == "main.sg")
        && path.symlink_metadata().is_ok_and(|about| about.is_file());
    if !is_main || !read(&path).is_ok_and(|source| crate::needs_package(&source)) {
        return path;
    }
    match path.parent() {
        Some(folder) if folder != Path::new("") => folder.to_owned(),
        _ => ".".into(),
    }
}

/// Like `entry`, for commands that look at a whole program without running it. There, a file
/// that only works as part of a program stands for that program.
pub fn owner(path: PathBuf) -> PathBuf {
    let entry = entry(path);
    let regular = entry.symlink_metadata().is_ok_and(|about| about.is_file());
    if !regular || !read(&entry).is_ok_and(|source| crate::needs_package(&source)) {
        return entry;
    }
    let Some((root, name)) = enclosing_module(&entry) else {
        return entry;
    };
    // Keep the spelling of the path in messages if it leads to the same folder. It doesn't
    // through a link, or when the program starts further up.
    let folder = match entry.ancestors().nth(name.split("::").count()) {
        Some(folder) if folder == Path::new("") => Path::new("."),
        Some(folder) => folder,
        None => return root,
    };
    if folder.canonicalize().is_ok_and(|actual| actual == root) {
        folder.to_owned()
    } else {
        root
    }
}

/// Compiles a standalone file, which may import from the standard library.
pub fn compile_file(path: &Path) -> Result<Program, Error> {
    crate::compile(&read(path)?, &[], true).map_err(|error| in_file(path, error))
}

/// What a file, or every module of a package that exports anything, publishes.
/// A file can use public types from the nearest package with a `main.sg`.
/// Also takes the name of a library module, or `std` for all of them.
pub fn interfaces(path: &Path) -> Result<Vec<(PathBuf, Interface)>, Error> {
    if let Some(name) = path.to_str()
        && library::owns(name)
        && !path.exists()
    {
        let modules = library::interfaces(name);
        if !modules.is_empty() {
            let named = modules.into_iter().map(|(name, i)| (name.into(), i));
            return Ok(named.collect());
        }
    }
    if !path.is_dir() {
        if let Some((root, name)) = enclosing_module(path)
            && let Some(interface) = package_interfaces(&root, Scope::Interface(&name))?
                .remove(name.as_str())
                .flatten()
        {
            return Ok(vec![(path.to_owned(), interface)]);
        }
        let interface = crate::publish("", &read(path)?).map_err(|error| in_file(path, error))?;
        return Ok(vec![(path.to_owned(), interface)]);
    }
    Ok(package_interfaces(path, Scope::All)?
        .into_iter()
        .filter(|(name, _)| !library::owns(name))
        .filter_map(|(name, interface)| Some((source_path(path, &name), interface?)))
        .filter(|(_, interface)| !interface.exports.is_empty() || !interface.types.is_empty())
        .gather())
}

fn enclosing_module(path: &Path) -> Option<(PathBuf, String)> {
    let file = fs::canonicalize(path).ok()?;
    let root = file.parent()?.ancestors().find(|dir| {
        // A link or a differently capitalized file isn't the entry module.
        let main = dir.join("main.sg");
        main.is_file() && main.canonicalize().is_ok_and(|actual| actual == main)
    })?;
    let name = module_name(root, &file).ok()?;
    Some((root.to_owned(), name))
}

fn package_interfaces(root: &Path, scope: Scope) -> Result<lower::Interfaces, Error> {
    let mut loaded = load(root, scope, Target::Interfaces, None)?;
    other_programs(root, &mut loaded, true)?;
    // The full checker diagnoses missing imports when checking each body.
    // Here only the imports used in public declarations matter.
    for (name, file) in &loaded.files {
        for import in public_imports(file) {
            let target = import.path.join("::");
            if !loaded.interfaces.contains_key(target.as_str()) {
                let mut message = format!("no module named `{target}`");
                if matches!(scope, Scope::Interface(_)) {
                    message.push_str(&format!(" in package `{}`", root.display()));
                }
                let error = Diagnostic::new(Code::UnknownModule, import.span, message);
                loaded
                    .problems
                    .push(Problem::Source(source_path(root, name), vec![error]));
            }
        }
    }
    if !loaded.problems.is_empty() {
        return Err(Error::Program(loaded.problems));
    }
    Ok(loaded.interfaces)
}

fn in_file(path: &Path, error: CompileError) -> Error {
    match error {
        CompileError::Source(mut errors) => {
            if let [error] = errors.as_mut_slice()
                && error.code == Code::NeedsPackage
                && let Some((root, _)) = enclosing_module(path)
            {
                error.message = format!(
                    "for local imports and exports, pass the folder `{}`",
                    root.display()
                );
            }
            Problem::Source(path.into(), errors).into()
        }
        CompileError::Internal(message) => Error::Internal(message),
    }
}

/// Keep every parsed file so its imports can be checked even if one of its
/// exports prevents publication.
#[derive(Default)]
struct Loaded {
    repeats: Index,
    cached_text: bool,
    hosts: Vec<HostSig>,
    files: BTreeMap<Rc<str>, ast::File>,
    interfaces: lower::Interfaces,
    keys: BTreeMap<Rc<str>, Digest>,
    /// What each source hashes to.
    sources: BTreeMap<Rc<str>, Digest>,
    units: BTreeMap<Rc<str>, Unit>,
    /// What passed before, for a run, which may not need its IR.
    unchanged: Vec<Hit>,
    problems: Vec<Problem>,
}

struct Hit {
    name: Rc<str>,
    source: String,
    record: incremental::Record,
}

struct Input {
    name: String,
    path: PathBuf,
    source: String,
    checked: Option<Checked>,
}

struct Checked {
    // Machine code can move between packages. Only the check key includes the path.
    source: Digest,
    key: Digest,
    record: Option<incremental::Record>,
}

/// Reading and hashing the whole package costs most of a warm check. Use a
/// few workers for independent lookups, leaving small batches on this thread.
fn lookup(checks: &Checks, inputs: &mut [Input], kind: Kind) {
    let fill = |chunk: &mut [Input]| {
        for input in chunk {
            let source = sha256(&[input.source.as_bytes()]);
            let key = checks.key(&input.path, &input.name, &source, kind);
            input.checked = Some(Checked {
                source,
                key,
                record: checks.load(&key),
            });
        }
    };
    if inputs.len() < 8 {
        return fill(inputs);
    }
    let workers = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(4);
    let per_worker = inputs.len().div_ceil(workers);
    std::thread::scope(|scope| {
        let mut chunks = inputs.chunks_mut(per_worker);
        let first = chunks.next().unwrap();
        for chunk in chunks {
            scope.spawn(|| fill(chunk));
        }
        fill(first);
    });
}

#[derive(Clone, Copy)]
enum Scope<'a> {
    All,
    /// What `main` reaches, to build it.
    Main,
    /// The same, to run it.
    Run,
    /// Just the named module and imports used in public declarations.
    Interface(&'a str),
}

fn load(
    root: &Path,
    scope: Scope,
    target: Target<'_>,
    checks: Option<&Checks>,
) -> Result<Loaded, Error> {
    let all = matches!(scope, Scope::All);
    let mut pending = BTreeSet::new();
    let mut cached = Vec::new();
    let mut loaded = Loaded::default();
    if all {
        for path in sources(root, &mut loaded.problems)? {
            match module_name(root, &path) {
                Ok(name) => {
                    pending.insert(name);
                }
                Err(problem) => loaded.problems.push(problem),
            }
        }
    } else if let Scope::Interface(name) = scope {
        pending.insert(name.to_owned());
    } else {
        pending.insert("main".to_owned());
    }
    let mut directories = BTreeMap::new();
    while !pending.is_empty() {
        let mut inputs = Vec::new();
        for name in std::mem::take(&mut pending) {
            // A missing import is diagnosed at the import itself by the checker.
            let path = source_path(root, &name);
            if library::owns(&name) {
                // `all` has found such files already.
                if !all && has_module(root, &name, &mut directories)? {
                    let mut file = root.join(name.replace("::", "/"));
                    file.set_extension("sg");
                    loaded.problems.push(reserved(&name, &file));
                }
                if let Some(source) = library::source(&name) {
                    inputs.push(Input {
                        name,
                        path,
                        source: source.into(),
                        checked: None,
                    });
                }
                continue;
            }
            let requested = matches!(scope, Scope::Interface(target) if target == name);
            if !all && !requested && !has_module(root, &name, &mut directories)? {
                continue;
            }
            match read(&path) {
                Ok(source) => inputs.push(Input {
                    name,
                    path,
                    source,
                    checked: None,
                }),
                Err(problem) => {
                    loaded.interfaces.insert(name.into(), None);
                    loaded.problems.push(problem);
                }
            }
        }
        if let Some(checks) = checks {
            let kind = match scope {
                Scope::All => Kind::Check,
                Scope::Run => Kind::Run,
                Scope::Main | Scope::Interface(_) => Kind::Build,
            };
            lookup(checks, &mut inputs, kind);
        }
        for input in inputs {
            let name: Rc<str> = input.name.into();
            if matches!(scope, Scope::Run) {
                let digest = input.checked.as_ref().map_or_else(
                    || sha256(&[input.source.as_bytes()]),
                    |checked| checked.source,
                );
                loaded.sources.insert(name.clone(), digest);
            }
            if let Some(Checked { key, record, .. }) = input.checked {
                loaded.keys.insert(name.clone(), key);
                if let Some(record) = record
                    .filter(|record| !matches!(scope, Scope::Main) || record.c_digest.is_some())
                {
                    let imports = record.imports.iter().cloned();
                    pending.extend(imports.filter(|name| !all || library::owns(name)));
                    // Reserve its name until we know who needs the interface.
                    loaded.interfaces.insert(name.clone(), None);
                    cached.push(Hit {
                        name,
                        source: input.source,
                        record,
                    });
                    continue;
                }
            }
            let file = match parser::parse(lexer::lex(&input.source)) {
                Ok(file) => file,
                Err(error) => {
                    loaded.interfaces.insert(name, None);
                    loaded
                        .problems
                        .push(Problem::Source(input.path, vec![*error]));
                    continue;
                }
            };
            loaded.interfaces.insert(name.clone(), None);
            if let Some(error) = target.missing_app(&file) {
                loaded
                    .problems
                    .push(Problem::Source(input.path, vec![error]));
                continue;
            }
            if matches!(scope, Scope::Interface(_)) {
                pending.extend(public_imports(&file).map(|import| import.path.join("::")));
            } else {
                // The files of a package are all known when `all` is set.
                let imports = file.imports.iter().map(|import| import.path.join("::"));
                pending.extend(imports.filter(|name| !all || library::owns(name)));
            }
            loaded.files.insert(name, file);
        }
        pending.retain(|name| !loaded.interfaces.contains_key(name.as_str()));
    }
    // A public signature can name a host type. Resolve it before deciding whether
    // JavaScript can pass it.
    if let Target::Library(hosts) = target {
        loaded.hosts = js_hosts(hosts, &mut loaded.interfaces)?;
    }
    if publish(root, &mut loaded, &cached).is_none()
        || (!cached.is_empty() && reuse(&mut loaded, cached, scope).is_none())
    {
        // An unreadable cached interface is a miss, never a source error.
        return load(root, scope, target, None);
    }
    // A folder that can't be listed may well hold what is imported from it.
    let imports = loaded.files.values().flat_map(|file| &file.imports);
    let hidden: Vec<Rc<str>> = imports
        .map(|import| Rc::from(import.path.join("::")))
        .filter(|name| !loaded.interfaces.contains_key(name))
        .filter(|name| {
            let source = source_path(root, name);
            loaded.problems.iter().any(|problem| {
                matches!(problem, Problem::File { code: Code::UnreadableFile, path, .. }
                    if source.starts_with(path))
            })
        })
        .collect();
    loaded
        .interfaces
        .extend(hidden.into_iter().map(|name| (name, None)));
    Ok(loaded)
}

/// An import can't lead into a folder that is a program of its own. With `public`, looks
/// only at what public declarations import, and opens no other folder.
fn other_programs(root: &Path, loaded: &mut Loaded, public: bool) -> Result<(), Error> {
    let mut dirs = BTreeMap::new();
    let mut found = Vec::new();
    for (name, file) in &loaded.files {
        let imports: Vec<_> = if public {
            public_imports(file).collect()
        } else {
            file.imports.iter().collect()
        };
        for import in imports {
            let target = import.path.join("::");
            // What an earlier error names is known by now, as `None`.
            if loaded.interfaces.contains_key(target.as_str()) {
                continue;
            }
            if let Lookup::Elsewhere(other) = find_module(root, &target, &mut dirs)? {
                let message = format!(
                    "no module named `{target}` here, because `{0}` has a `main.sg` and is a program of its own. Check that one with `sugu check {0}`",
                    other.display()
                );
                let error = Diagnostic::new(Code::UnknownModule, import.span, message);
                let path = source_path(root, name);
                loaded.problems.push(Problem::Source(path, vec![error]));
                found.push(target);
            }
        }
    }
    // Calls into them add nothing to these errors.
    for name in found {
        loaded.interfaces.insert(name.into(), None);
    }
    Ok(())
}

/// A cached signature can refer to a type whose layout changed in another
/// module. Resolve those signatures before deciding which callers are current.
fn publish(root: &Path, loaded: &mut Loaded, cached: &[Hit]) -> Option<()> {
    let mut external = BTreeMap::new();
    for hit in cached {
        if hit.record.interface.starts_with("import ") {
            let file = parser::parse_interface(lexer::lex(&hit.record.interface)).ok()?;
            external.insert(hit.name.clone(), file);
        }
    }
    let needed: BTreeSet<_> = loaded
        .files
        .values()
        .chain(external.values())
        .flat_map(public_imports)
        .map(|import| import.path.join("::"))
        .gather();
    for hit in cached {
        if needed.contains(hit.name.as_ref()) && !external.contains_key(&hit.name) {
            let file = parser::parse_interface(lexer::lex(&hit.record.interface)).ok()?;
            external.insert(hit.name.clone(), file);
        }
    }
    // Function signatures may cycle. Only the graph of fields has to be acyclic.
    let files = loaded.files.iter().chain(&external);
    let mut definitions = crate::structs::resolve(files.clone(), &loaded.interfaces, true, &[]);
    let mut declarations: lower::Interfaces = needed
        .into_iter()
        .map(|name| {
            let host = loaded.interfaces.get(name.as_str()).cloned().flatten();
            (name.into(), host)
        })
        .gather();
    for (name, file) in files.clone() {
        let local = definitions[name].as_ref().ok();
        if declarations.contains_key(name) {
            declarations.insert(
                name.clone(),
                local.map(|defs| Interface::declarations(name, file, defs)),
            );
        }
    }
    for (name, file) in files {
        let local = definitions.remove(name).unwrap();
        let interface =
            local.and_then(|local| Interface::signatures(name, file, &declarations, local));
        match interface {
            Ok(interface) => {
                loaded.interfaces.insert(name.clone(), Some(interface));
            }
            // A stale interface is a cache miss. Check its source for real errors.
            Err(_) if external.contains_key(name) => return None,
            Err(errors) if errors.is_empty() => {}
            Err(errors) => loaded
                .problems
                .push(Problem::Source(source_path(root, name), errors)),
        }
    }
    Some(())
}

/// Compare dependencies once the whole graph is known. Only direct imports
/// and public type references need their cached interface text.
fn reuse(loaded: &mut Loaded, cached: Vec<Hit>, scope: Scope) -> Option<()> {
    let mut available: BTreeSet<_> = loaded
        .interfaces
        .values()
        .flatten()
        .flat_map(incremental::published)
        .gather();
    for hit in &cached {
        if loaded.interfaces[&hit.name].is_none() {
            available.extend(&hit.record.exports);
        }
    }
    for hit in &cached {
        if !hit.record.current(&loaded.interfaces, &available) {
            // Use the very bytes that matched the key, even during an edit.
            let file = parser::parse(lexer::lex(&hit.source)).ok()?;
            loaded.files.insert(hit.name.clone(), file);
        }
    }
    let needed: BTreeSet<_> = loaded
        .files
        .values()
        .flat_map(|file| &file.imports)
        .map(|import| import.path.join("::"))
        .gather();
    for hit in cached {
        let stale = loaded.files.contains_key(&hit.name);
        if matches!(scope, Scope::Main) && !stale {
            loaded.cached_text |= hit.record.computes_text;
            loaded
                .units
                .insert(hit.name.clone(), Unit::Cached(hit.record.c_digest?));
        }
        if (stale || needed.contains(hit.name.as_ref())) && loaded.interfaces[&hit.name].is_none() {
            let interface = Interface::parse(&hit.name, &hit.record.interface).ok()?;
            loaded.interfaces.insert(hit.name.clone(), Some(interface));
        }
        if !stale && matches!(scope, Scope::Run) {
            loaded.unchanged.push(hit);
        } else if !stale && matches!(scope, Scope::All) && !library::owns(&hit.name) {
            loaded
                .repeats
                .cached(hit.name, hit.record.imports, hit.record.summaries);
        }
    }
    Some(())
}

struct Compiled {
    repeats: Index,
    counted: bool,
    program: Program,
    interfaces: lower::Interfaces,
    sources: BTreeMap<Rc<str>, Digest>,
    units: BTreeMap<Rc<str>, Unit>,
    unchanged: Vec<Hit>,
}

impl Compiled {
    fn into_inputs(self, root: &Path) -> Inputs {
        let units = self
            .units
            .into_iter()
            .map(|(name, unit)| (source_path(root, &name), unit))
            .gather();
        Inputs {
            units,
            counted: self.counted,
        }
    }
}

/// What a package is compiled for.
#[derive(Clone, Copy, PartialEq)]
enum Purpose {
    /// Every file, with its tests.
    Check,
    /// The same, but a package of functions alone will do.
    Test,
    /// What `main` can reach, without tests.
    Run,
    Build,
}

/// The entry point is `main`, or the exports of main.sg if this is a `library`.
fn package(
    root: &Path,
    purpose: Purpose,
    library: Option<&Hosts>,
    checks: Option<&Checks>,
) -> Result<Compiled, Error> {
    // Tests are checked with everything else, and left out of what runs.
    let tests = matches!(purpose, Purpose::Check | Purpose::Test);
    let scope = match purpose {
        Purpose::Check | Purpose::Test => Scope::All,
        Purpose::Run => Scope::Run,
        Purpose::Build => Scope::Main,
    };
    let target = library.map_or(Target::Program, Target::Library);
    let mut loaded = load(root, scope, target, checks)?;
    other_programs(root, &mut loaded, false)?;
    let Loaded {
        mut repeats,
        cached_text,
        files,
        interfaces,
        hosts: supplied,
        keys,
        sources,
        unchanged,
        mut units,
        mut problems,
    } = loaded;
    if purpose != Purpose::Test && !interfaces.contains_key("main") {
        problems.push(Problem::File {
            code: Code::MissingMainFile,
            path: source_path(root, "main"),
            message: format!("package `{}` has no `main.sg`", root.display()),
        });
    }

    let require_main = purpose != Purpose::Test && library.is_none();
    let mut hosts = Vec::new();
    if tests {
        hosts = lower::expectations();
    }
    hosts.extend(supplied);
    if library.is_some()
        && let Some(Some(interface)) = interfaces.get("main")
    {
        crate::emit_js::boundary(interface)
            .map_err(|d| Problem::Source(source_path(root, "main"), vec![d]))?;
    }
    let mut modules = BTreeMap::new();
    let mut entries = Vec::new();
    for (name, file) in files {
        let main = require_main && name.as_ref() == "main";
        // The library is tested with the compiler.
        let tests = tests && !library::owns(&name);
        let index = (purpose == Purpose::Check && tests).then_some(&mut repeats);
        match lower::checked(&name, &file, &interfaces, &hosts, main, tests, index) {
            Ok(module) => {
                // Drop each syntax tree as its IR takes its place.
                if let Some(key) = keys.get(&name) {
                    entries.push((name.clone(), key, file.imports));
                }
                modules.insert(name, module);
            }
            Err(errors) if errors.is_empty() => {}
            Err(errors) => problems.push(Problem::Source(source_path(root, &name), errors)),
        }
    }
    let program = Program {
        main: match modules.get("main") {
            Some(main) if require_main => Some(Symbol {
                module: "main".into(),
                name: lower::entry(&main.functions).into(),
            }),
            _ => None,
        },
        modules,
        hosts,
    };
    validate::partial(
        &program,
        &interfaces,
        (purpose == Purpose::Check).then_some(&repeats),
    )
    .map_err(|error| Error::Internal(format!("invalid IR {error}")))?;
    let mut counted = cached_text;
    if purpose == Purpose::Build && problems.is_empty() {
        for (name, module) in &program.modules {
            counted |= module.computes_text();
            let path = source_path(root, name);
            // A cached neighbour can start returning computed text without
            // changing its public signature. Keep the same ownership rules.
            let c = emit_c::unit(
                &program,
                &interfaces,
                name,
                module,
                &path.to_string_lossy(),
                true,
            );
            units.insert(name.clone(), Unit::Source(c));
        }
    }
    if let Some(checks) = checks {
        for (name, key, imports) in entries {
            let digest = match units.get(&name) {
                Some(Unit::Source(c)) => Some(sha256(&[c.as_bytes()])),
                _ => None,
            };
            checks.store(
                key,
                &name,
                (&imports, repeats.summaries(&name)),
                &program.modules[&name],
                &interfaces,
                digest,
            );
        }
        checks.trim();
    }
    if !problems.is_empty() {
        // Keep successful checks even when another module needs fixing.
        crate::gather::sort_by(&mut problems, &|a, b| a.path().cmp(b.path()));
        return Err(Error::Program(problems));
    }
    Ok(Compiled {
        repeats,
        counted,
        program,
        interfaces,
        sources,
        unchanged,
        units,
    })
}

type Directory = BTreeMap<OsString, fs::FileType>;

fn entries(dir: &Path) -> Result<Directory, Problem> {
    let problem = |error| unreadable(dir, error);
    let mut entries = BTreeMap::new();
    for entry in fs::read_dir(dir).map_err(problem)? {
        let entry = entry.map_err(problem)?;
        let kind = entry
            .file_type()
            .map_err(|error| unreadable(&entry.path(), error))?;
        entries.insert(entry.file_name(), kind);
    }
    Ok(entries)
}

enum Lookup {
    Found,
    Missing,
    /// This folder on the way has a `main.sg`, so what's in it belongs to another program.
    Elsewhere(PathBuf),
}

/// A folder with a `main.sg` is a program. A link isn't the entry module.
fn is_program(children: &Directory) -> bool {
    let main = children.get(std::ffi::OsStr::new("main.sg"));
    main.is_some_and(fs::FileType::is_file)
}

fn has_module(
    root: &Path,
    name: &str,
    dirs: &mut BTreeMap<PathBuf, Directory>,
) -> Result<bool, Error> {
    Ok(matches!(find_module(root, name, dirs)?, Lookup::Found))
}

/// Look up each segment by exact spelling even on case-insensitive disks.
/// Only list directories on an import path, and list each at most once.
fn find_module(
    root: &Path,
    name: &str,
    dirs: &mut BTreeMap<PathBuf, Directory>,
) -> Result<Lookup, Error> {
    let mut dir = root.to_owned();
    let mut parts = name.split("::").peekable();
    while let Some(part) = parts.next() {
        if !dirs.contains_key(&dir) {
            dirs.insert(dir.clone(), entries(&dir)?);
        }
        let children = &dirs[&dir];
        if dir != root && is_program(children) {
            return Ok(Lookup::Elsewhere(dir));
        }
        if parts.peek().is_none() {
            let file = children.get(&OsString::from(format!("{part}.sg")));
            return Ok(if file.is_some_and(fs::FileType::is_file) {
                Lookup::Found
            } else {
                Lookup::Missing
            });
        }
        if !children
            .get(std::ffi::OsStr::new(part))
            .is_some_and(fs::FileType::is_dir)
        {
            return Ok(Lookup::Missing);
        }
        dir.push(part);
    }
    unreachable!("a module path always has a final name")
}

/// All source files, imported or not. Names that start with a dot belong to
/// tools, not to the package. Inside a program, a folder with a `main.sg` is another
/// one. Fails only when `root` itself can't be listed.
fn sources(root: &Path, problems: &mut Vec<Problem>) -> Result<Vec<PathBuf>, Problem> {
    let mut files = Vec::new();
    let top = entries(root)?;
    let within = is_program(&top);
    let mut dirs = vec![(root.to_owned(), top)];
    while let Some((dir, children)) = dirs.pop() {
        for (name, kind) in children {
            if name.as_encoded_bytes().starts_with(b".") {
                continue;
            }
            let path = dir.join(name);
            // Only regular files belong to a package. Never follow directory links.
            if kind.is_dir() {
                match entries(&path) {
                    Ok(children) if within && is_program(&children) => {}
                    Ok(children) => dirs.push((path, children)),
                    Err(problem) => problems.push(problem),
                }
            } else if kind.is_file() && path.extension().is_some_and(|ext| ext == "sg") {
                files.push(path);
            }
        }
    }
    crate::gather::sort_by(&mut files, &Ord::cmp);
    Ok(files)
}

/// Converts a source under `root` to its canonical, case-sensitive name.
fn reserved(name: &str, path: &Path) -> Problem {
    let owner = if name.starts_with(library::HOST) {
        "an app that runs scripts"
    } else {
        "the standard library"
    };
    Problem::File {
        code: Code::ReservedModule,
        path: path.to_owned(),
        message: format!(
            "`{name}` belongs to {owner}, so `{}` can't be a module",
            path.display()
        ),
    }
}

fn module_name(root: &Path, path: &Path) -> Result<String, Problem> {
    let invalid = || Problem::File {
        code: Code::InvalidModulePath,
        path: path.to_owned(),
        message: format!(
            "invalid module path `{}`: each directory and file name before `.sg` must be a Sugu identifier",
            path.display()
        ),
    };
    let relative = path.strip_prefix(root).map_err(|_| invalid())?;
    if relative.extension().is_none_or(|ext| ext != "sg") {
        return Err(invalid());
    }
    let stem = relative.file_stem().ok_or_else(invalid)?;
    let mut parts = Vec::new();
    for part in relative.parent().unwrap().iter().chain([stem]) {
        let Some(name) = part.to_str().filter(|name| lexer::is_identifier(name)) else {
            return Err(invalid());
        };
        parts.push(name);
    }
    let name = parts.join("::");
    if library::owns(&name) {
        return Err(reserved(&name, path));
    }
    Ok(name)
}

fn unreadable(path: &Path, error: std::io::Error) -> Problem {
    Problem::File {
        code: Code::UnreadableFile,
        path: path.to_owned(),
        message: format!("cannot read `{}`: {error}", path.display()),
    }
}

fn read(path: &Path) -> Result<String, Problem> {
    let bytes = fs::read(path).map_err(|error| unreadable(path, error))?;
    String::from_utf8(bytes).map_err(|error| {
        let prefix = &error.as_bytes()[..error.utf8_error().valid_up_to()];
        let prefix = std::str::from_utf8(prefix).expect("UTF-8 error identifies a valid prefix");
        let span = prefix.chars().fold(Span { line: 1, col: 1 }, |span, c| {
            if c == '\n' {
                Span {
                    line: span.line + 1,
                    col: 1,
                }
            } else {
                Span {
                    col: span.col + 1,
                    ..span
                }
            }
        });
        let error = Diagnostic::new(Code::InvalidUtf8, span, "source is not valid UTF-8 text");
        Problem::Source(path.into(), vec![error])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatting_never_replaces_a_newer_version() {
        let root = std::env::temp_dir().join(format!("sugu-newer-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let file = root.join("main.sg");
        fs::write(&file, "newer").unwrap();
        assert!(replace(&file, "older", "formatted").is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "newer");
        replace(&file, "newer", "formatted").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "formatted");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_private_edit_only_needs_ir_and_c_for_the_changed_module() {
        let root = std::env::temp_dir().join(format!("sugu-units-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let cache = crate::cache::Cache::at(root.join(".checks"), 1 << 20).unwrap();
        let checks = Checks::new(cache).unwrap();
        let prepare = || package(&root, Purpose::Build, None, Some(&checks)).unwrap();
        fs::write(
            root.join("main.sg"),
            "import lib\nfn main() { print(lib#f()) }",
        )
        .unwrap();
        let lib = root.join("lib.sg");
        fs::write(&lib, "export fn f() -> Int { return 1 }").unwrap();
        let first = prepare();
        assert_eq!(first.program.modules.len(), 2);
        let warm = prepare();
        assert!(warm.program.modules.is_empty());
        assert_eq!(warm.units.len(), 2);
        assert!(
            warm.units
                .values()
                .all(|unit| matches!(unit, Unit::Cached(_)))
        );
        fs::write(&lib, "export fn f() -> Int { return 2 }").unwrap();
        let edited = prepare();
        assert_eq!(edited.program.modules.len(), 1);
        assert!(matches!(edited.units["lib"], Unit::Source(_)));
        assert!(matches!(edited.units["main"], Unit::Cached(_)));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_cached_signature_tracks_its_types_through_an_alias() {
        let root = std::env::temp_dir().join(format!("sugu-layout-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let cache = crate::cache::Cache::at(root.join(".cache"), 1 << 20).unwrap();
        let checks = Checks::new(cache).unwrap();
        let checked = || {
            let program = package(&root, Purpose::Check, None, Some(&checks))
                .unwrap()
                .program;
            program
                .modules
                .keys()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
        };
        fs::write(
            root.join("main.sg"),
            "import plugin\nfn main() { plugin#make() }",
        )
        .unwrap();
        let plugin = "import color as c\nexport fn make() -> c::P { return c::P(x: 1, y: 2) }";
        fs::write(root.join("plugin.sg"), plugin).unwrap();
        let color = root.join("color.sg");
        let layout = "export struct P { x: Int\ny: Int }";
        fs::write(&color, layout).unwrap();
        assert_eq!(checked(), ["color", "main", "plugin"]);
        fs::write(&color, format!("{layout}\nfn private() {{}}")).unwrap();
        assert_eq!(checked(), ["color"]);
        fs::write(
            root.join("plugin.sg"),
            plugin.replace("as c", "as paint").replace("c::", "paint::"),
        )
        .unwrap();
        assert_eq!(checked(), ["plugin"]);
        // Even a discarded result needs the right calling convention.
        fs::write(&color, "export struct P { y: Int\nx: Int }").unwrap();
        assert_eq!(checked(), ["color", "main", "plugin"]);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_changed_export_rechecks_only_its_callers() {
        let root = std::env::temp_dir().join(format!("sugu-callers-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let cache = crate::cache::Cache::at(root.join(".cache"), 1 << 20).unwrap();
        let checks = Checks::new(cache).unwrap();
        let checked = || {
            let program = package(&root, Purpose::Check, None, Some(&checks))
                .unwrap()
                .program;
            program
                .modules
                .keys()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
        };
        fs::write(root.join("main.sg"), "import lib\nfn main() { lib#f(1) }").unwrap();
        fs::write(root.join("other.sg"), "import lib\nfn use_g() { lib#g() }").unwrap();
        let library = root.join("lib.sg");
        let original = "export fn f(x: Int) {}\nexport fn g() {}";
        fs::write(&library, original).unwrap();
        assert_eq!(checked(), ["lib", "main", "other"]);
        assert!(checked().is_empty());
        fs::write(&library, format!("{original}\nfn private() {{}}")).unwrap();
        assert_eq!(checked(), ["lib"]);
        fs::write(&library, original.replace("x: Int", "y: Int")).unwrap();
        assert_eq!(checked(), ["lib", "main"]);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_broken_main_still_caches_its_correct_neighbors() {
        let root = std::env::temp_dir().join(format!("sugu-broken-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let cache = crate::cache::Cache::at(root.join(".cache"), 1 << 20).unwrap();
        let checks = Checks::new(cache).unwrap();
        fs::write(
            root.join("main.sg"),
            "export fn f() {}\nfn main() { missing() }",
        )
        .unwrap();
        for name in ["a", "b", "c", "d"] {
            fs::write(
                root.join(format!("{name}.sg")),
                "import main\nfn test() { main#f() }",
            )
            .unwrap();
        }
        assert!(matches!(
            package(&root, Purpose::Check, None, Some(&checks)),
            Err(Error::Program(_))
        ));
        let loaded = load(&root, Scope::All, Target::Program, Some(&checks)).unwrap();
        assert_eq!(
            loaded
                .files
                .keys()
                .map(AsRef::as_ref)
                .collect::<Vec<&str>>(),
            ["main"]
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn an_identity_changes_exactly_when_the_result_can() {
        let root = std::env::temp_dir().join(format!("sugu-plan-{}", std::process::id()));
        let identities = |folder: &str, lib: &str| {
            let root = root.join(folder);
            fs::create_dir_all(&root).unwrap();
            let main = "import lib\nimport std::math\nfn main(args: Array<String>) {\n\
                 print(lib#used(math#abs(-1)))\n}\n";
            fs::write(root.join("main.sg"), main).unwrap();
            fs::write(root.join("lib.sg"), lib).unwrap();
            let plan = plan(&root, true).unwrap();
            assert!(plan.takes_arguments());
            assert_eq!(plan.origin().line, 3);
            ["main", "lib", "std::math"].map(|name| *plan.identity(name).unwrap())
        };
        let lib = "export fn used(n: Int) -> Int { return n }\n\
                   export fn other(n: Int) -> Int { return n }\n";
        let before = identities("a", lib);
        assert_eq!(identities("a", lib), before);
        assert_eq!(identities("b", lib), before, "the place on disk");
        for (what, lib, main_too) in [
            ("a body", lib.replacen("return n", "return n + 1", 1), false),
            ("a comment", format!("// new\n{lib}"), false),
            (
                "an export that nobody uses",
                lib.replace("other(n: Int)", "other()")
                    .replace("other() -> Int { return n }", "other() -> Int { return 1 }"),
                false,
            ),
            (
                "the name of a parameter",
                lib.replacen(
                    "n: Int) -> Int { return n }",
                    "m: Int) -> Int { return m }",
                    1,
                ),
                true,
            ),
        ] {
            let after = identities("a", &lib);
            assert_eq!(after[0] != before[0], main_too, "{what}");
            assert_ne!(after[1], before[1], "{what}");
            assert_eq!(after[2], before[2], "{what}");
        }
        assert!(
            plan(&root.join("a"), false)
                .unwrap()
                .identity("main")
                .is_none()
        );
        // Nothing of a file on its own is kept.
        let file = root.join("one.sg");
        fs::write(&file, "import std::math\nfn main() { print(math#abs(-1)) }").unwrap();
        let one = plan(&file, true).unwrap();
        assert!(one.identity("").is_none() && one.identity("std::math").is_none());
        assert!(!one.takes_arguments());
        assert_eq!(one.origin().line, 2);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_plan_only_lowers_what_changed_or_is_asked_for() {
        let root = std::env::temp_dir().join(format!("sugu-lazy-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let cache = crate::cache::Cache::at(root.join(".checks"), 1 << 20).unwrap();
        let checks = Checks::new(cache).unwrap();
        let write = |name: &str, text: &str| fs::write(root.join(name), text).unwrap();
        write(
            "main.sg",
            "import lib\nimport std::math\nfn main(args: Array<String>) {\n\
             print(lib#f(math#abs(Array#len(&args))))\n}\n",
        );
        write("lib.sg", "export fn f(n: Int) -> Int { return n }\n");
        let prepare = || plan_with(&root, Some(&checks), true).unwrap();
        let lowered = |plan: &Plan| -> Vec<String> {
            let names = plan.program.modules.keys();
            names.map(|name| name.to_string()).collect()
        };
        let first = prepare();
        assert_eq!(lowered(&first), ["lib", "main", "std::math"]);
        let warm = prepare();
        assert!(lowered(&warm).is_empty());
        assert_eq!(warm.identities, first.identities);
        assert_eq!(warm.entry, first.entry);
        for name in ["main", "lib", "std::math"] {
            let [again, before] = [&warm, &first].map(|plan| plan.module(name).unwrap());
            assert_eq!(format!("{again:?}"), format!("{before:?}"), "{name}");
        }
        assert_eq!(warm.program().unwrap().modules.len(), 3);
        write("lib.sg", "export fn f(n: Int) -> Int { return n + 1 }\n");
        assert_eq!(lowered(&prepare()), ["lib"]);
        // Its caller goes along when the signature changes.
        write("lib.sg", "export fn f(m: Int) -> Int { return m }\n");
        assert_eq!(lowered(&prepare()), ["lib", "main"]);
        // A build keeps results of its own.
        let build = || package(&root, Purpose::Build, None, Some(&checks)).unwrap();
        assert_eq!(build().program.modules.len(), 3);
        assert!(build().program.modules.is_empty());
        assert!(lowered(&prepare()).is_empty());
        fs::remove_dir_all(root).unwrap();
    }
}
