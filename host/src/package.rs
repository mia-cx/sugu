//! A directory is a package. Discover files, publish their interfaces, then
//! check bodies in any order. No import needs another module's implementation.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::interface::Interface;
use crate::ir::{Program, Symbol};
use crate::{CompileError, Diagnostic, Span, lexer, lower, parser, validate};

/// A command-line input failure, a source diagnostic, or a compiler bug.
#[derive(Debug)]
pub enum Error {
    Input(String),
    Source(PathBuf, Vec<Diagnostic>),
    Internal(String),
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
    crate::compile(&read(path)?, &[], true).map_err(|error| match error {
        CompileError::Source(errors) => Error::Source(path.into(), errors),
        CompileError::Internal(message) => Error::Internal(message),
    })
}

fn package(root: &Path, check_all: bool) -> Result<Program, Error> {
    let mut names = BTreeSet::new();
    for path in sources(root)? {
        match module_name(root, &path) {
            Ok(name) => {
                names.insert(Rc::<str>::from(name));
            }
            Err(error) if check_all => return Err(error),
            Err(_) => continue, // An import cannot spell an invalid name.
        }
    }
    if !names.contains("main") {
        return Err(Error::Input(format!(
            "package `{}` has no `main.sg`",
            root.display()
        )));
    }
    let mut pending = if check_all {
        names.clone()
    } else {
        BTreeSet::from([Rc::from("main")])
    };
    let mut files = BTreeMap::new();
    let mut interfaces = BTreeMap::new();
    while let Some(name) = pending.pop_first() {
        let path = source_path(root, &name);
        let source = read(&path)?;
        let file = parser::parse(lexer::lex(&source))
            .map_err(|error| Error::Source(path.clone(), vec![error]))?;
        let interface =
            Interface::publish(&name, &file).map_err(|errors| Error::Source(path, errors))?;
        interfaces.insert(name.clone(), interface);
        for import in &file.imports {
            // An absent module is diagnosed by the checker at the import.
            if let Some(target) = names.get(import.path.join("::").as_str())
                && !interfaces.contains_key(target)
            {
                pending.insert(target.clone());
            }
        }
        files.insert(name, file);
    }

    let mut modules = BTreeMap::new();
    for (name, file) in files {
        let module = lower::module(&name, &file, &interfaces, &[], name.as_ref() == "main")
            .map_err(|errors| Error::Source(source_path(root, &name), errors))?;
        modules.insert(name, module);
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

/// All source files, including unimported ones that a build must protect.
/// Return the original path for a standalone source.
pub fn sources(root: &Path) -> Result<Vec<PathBuf>, Error> {
    if !root.is_dir() {
        return Ok(vec![root.to_owned()]);
    }
    let mut files = Vec::new();
    let mut dirs = vec![root.to_owned()];
    while let Some(dir) = dirs.pop() {
        let problem = |error| unreadable(&dir, error);
        for entry in fs::read_dir(&dir).map_err(problem)? {
            let entry = entry.map_err(problem)?;
            let path = entry.path();
            let kind = entry
                .file_type()
                .map_err(|error| unreadable(&path, error))?;
            // Only regular files belong to a package. Never follow directory links.
            if kind.is_dir() {
                dirs.push(path);
            } else if kind.is_file() && path.extension().is_some_and(|ext| ext == "sg") {
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

/// Converts a source under `root` to its canonical, case-sensitive name.
pub fn module_name(root: &Path, path: &Path) -> Result<String, Error> {
    let invalid = || {
        Error::Input(format!(
            "invalid module path `{}`: each directory and file name before `.sg` must be a Sugu identifier",
            path.display()
        ))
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

fn unreadable(path: &Path, error: std::io::Error) -> Error {
    Error::Input(format!("cannot read `{}`: {error}", path.display()))
}

fn read(path: &Path) -> Result<String, Error> {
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
        Error::Source(
            path.into(),
            vec![Diagnostic::new(span, "source is not valid UTF-8 text")],
        )
    })
}
