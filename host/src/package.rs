//! A directory is a package. Discover files, publish their interfaces, then
//! check bodies in any order. No import needs another module's implementation.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::interface::Interface;
use crate::ir::{Program, Symbol};
use crate::{Code, CompileError, Diagnostic, Span, ast, lexer, lower, parser, validate};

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
    let mut path = root.to_owned();
    path.extend(module.split("::"));
    path.set_extension("sg");
    path
}

/// Checks even files the entry point doesn't use yet.
pub fn check(path: &Path) -> Result<(), Error> {
    if path.is_dir() {
        package(path, true)?;
    } else {
        compile_file(path)?;
    }
    Ok(())
}

/// Compiles a single file or the modules reachable from a package's main.sg.
pub fn compile(path: &Path) -> Result<Program, Error> {
    if path.is_dir() {
        package(path, false)
    } else {
        compile_file(path)
    }
}

/// Compiles a standalone file without resolving any imports.
pub fn compile_file(path: &Path) -> Result<Program, Error> {
    crate::compile(&read(path)?, &[], true).map_err(|error| in_file(path, error))
}

/// What a file, or every module of a package that exports anything, publishes.
pub fn interfaces(path: &Path) -> Result<Vec<(PathBuf, Interface)>, Error> {
    if !path.is_dir() {
        let interface = crate::publish("", &read(path)?).map_err(|error| in_file(path, error))?;
        return Ok(vec![(path.to_owned(), interface)]);
    }
    let loaded = load(path, true)?;
    if !loaded.problems.is_empty() {
        return Err(Error::Program(loaded.problems));
    }
    let published = loaded.interfaces.into_iter();
    Ok(published
        .filter_map(|(name, interface)| Some((source_path(path, &name), interface?)))
        .filter(|(_, interface)| !interface.exports.is_empty() || !interface.structs.is_empty())
        .collect())
}

fn in_file(path: &Path, error: CompileError) -> Error {
    match error {
        CompileError::Source(errors) => Problem::Source(path.into(), errors).into(),
        CompileError::Internal(message) => Error::Internal(message),
    }
}

/// Keep every parsed file so its imports can be checked even if one of its
/// exports prevents publication.
#[derive(Default)]
struct Loaded {
    files: BTreeMap<Rc<str>, ast::File>,
    interfaces: lower::Interfaces,
    problems: Vec<Problem>,
}

fn load(root: &Path, all: bool) -> Result<Loaded, Error> {
    let mut pending = BTreeSet::new();
    let mut loaded = Loaded::default();
    if all {
        for path in sources(root, &mut loaded.problems)? {
            match module_name(root, &path) {
                Ok(name) => {
                    pending.insert(Rc::<str>::from(name));
                }
                Err(problem) => loaded.problems.push(problem),
            }
        }
    } else {
        pending.insert(Rc::from("main"));
    }
    let mut directories = BTreeMap::new();
    while let Some(name) = pending.pop_first() {
        // A missing import is diagnosed at the import itself by the checker.
        if !all && !has_module(root, &name, &mut directories)? {
            continue;
        }
        let path = source_path(root, &name);
        let parsed = read(&path).and_then(|source| {
            parser::parse(lexer::lex(&source))
                .map_err(|error| Problem::Source(path.clone(), vec![*error]))
        });
        let file = match parsed {
            Ok(file) => file,
            Err(problem) => {
                loaded.interfaces.insert(name, None);
                loaded.problems.push(problem);
                continue;
            }
        };
        let interface = match Interface::publish(&name, &file) {
            Ok(interface) => Some(interface),
            Err(errors) => {
                loaded.problems.push(Problem::Source(path, errors));
                None
            }
        };
        loaded.interfaces.insert(name.clone(), interface);
        if !all {
            for import in &file.imports {
                let target = import.path.join("::");
                if !loaded.interfaces.contains_key(target.as_str()) {
                    pending.insert(target.into());
                }
            }
        }
        loaded.files.insert(name, file);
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

fn package(root: &Path, check_all: bool) -> Result<Program, Error> {
    let Loaded {
        files,
        interfaces,
        mut problems,
    } = load(root, check_all)?;
    if !interfaces.contains_key("main") {
        problems.push(Problem::File {
            code: Code::MissingMainFile,
            path: source_path(root, "main"),
            message: format!("package `{}` has no `main.sg`", root.display()),
        });
    }

    let mut modules = BTreeMap::new();
    for (name, file) in files {
        match lower::module(&name, &file, &interfaces, &[], name.as_ref() == "main") {
            Ok(module) => {
                modules.insert(name, module);
            }
            Err(errors) if errors.is_empty() => {}
            Err(errors) => problems.push(Problem::Source(source_path(root, &name), errors)),
        }
    }
    if !problems.is_empty() {
        // By path, so the order doesn't depend on what kind of error comes first.
        problems.sort_by(|a, b| a.path().cmp(b.path()));
        return Err(Error::Program(problems));
    }
    let program = Program {
        modules,
        main: Some(Symbol {
            module: "main".into(),
            name: "main".into(),
        }),
        hosts: Vec::new(),
    };
    validate::validate(&program).map_err(Error::Internal)?;
    Ok(program)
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

/// Look up each segment by exact spelling even on case-insensitive disks.
/// Only list directories on an import path, and list each at most once.
fn has_module(
    root: &Path,
    name: &str,
    dirs: &mut BTreeMap<PathBuf, Directory>,
) -> Result<bool, Error> {
    let mut dir = root.to_owned();
    let mut parts = name.split("::").peekable();
    while let Some(part) = parts.next() {
        if !dirs.contains_key(&dir) {
            dirs.insert(dir.clone(), entries(&dir)?);
        }
        let children = &dirs[&dir];
        if parts.peek().is_none() {
            return Ok(children
                .get(&OsString::from(format!("{part}.sg")))
                .is_some_and(fs::FileType::is_file));
        }
        if !children
            .get(std::ffi::OsStr::new(part))
            .is_some_and(fs::FileType::is_dir)
        {
            return Ok(false);
        }
        dir.push(part);
    }
    unreachable!("a module path always has a final name")
}

/// All source files, imported or not. Names that start with a dot belong to
/// tools, not to the package. Fails only when `root` itself can't be listed.
fn sources(root: &Path, problems: &mut Vec<Problem>) -> Result<Vec<PathBuf>, Problem> {
    let mut files = Vec::new();
    let mut dirs = vec![(root.to_owned(), entries(root)?)];
    while let Some((dir, children)) = dirs.pop() {
        for (name, kind) in children {
            if name.as_encoded_bytes().starts_with(b".") {
                continue;
            }
            let path = dir.join(name);
            // Only regular files belong to a package. Never follow directory links.
            if kind.is_dir() {
                match entries(&path) {
                    Ok(children) => dirs.push((path, children)),
                    Err(problem) => problems.push(problem),
                }
            } else if kind.is_file() && path.extension().is_some_and(|ext| ext == "sg") {
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

/// Converts a source under `root` to its canonical, case-sensitive name.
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
    Ok(parts.join("::"))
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
