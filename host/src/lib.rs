//! Stage-zero Sugu: the compiler behind the `sugu` CLI, and an embedding
//! API that runs Sugu functions inside a Rust application.
//!
//! [`Runtime`] is the embedding entry point; `docs/embedding.md` describes
//! it. `docs/alpha.md` specifies the language and the CLI.

mod ast;
#[doc(hidden)]
pub mod builtins;
#[doc(hidden)]
pub mod cache;
#[doc(hidden)]
#[cfg_attr(not(generator), path = "no_direct.rs")]
pub mod direct;
mod embed;
mod gather;
mod incremental;
mod lexer;
mod library;
mod lower;
mod parser;
mod repeat;
mod structs;
mod validate;
mod world;

// Compiler internals the `sugu` CLI uses. They are not a stable API.
#[doc(hidden)]
pub mod diag;
#[doc(hidden)]
pub mod emit_c;
pub mod emit_js;
#[doc(hidden)]
pub mod faults;
#[doc(hidden)]
pub mod float;
#[doc(hidden)]
pub mod fmt;
#[doc(hidden)]
pub mod interface;
#[doc(hidden)]
pub mod interp;
#[doc(hidden)]
pub mod ir;
#[doc(hidden)]
pub mod native;
#[doc(hidden)]
pub mod package;
#[doc(hidden)]
pub mod testing;

pub use diag::{Code, Diagnostic, Fix, Span};
pub use embed::{
    Arguments, Binds, CallError, CompileError, Crosses, Done, HostFn, HostKind, HostReturn,
    HostType, Job, Module, Receives, RegisterError, Returns, Running, Runtime, Script, ScriptType,
    Stop, Value,
};
pub use interp::{Entry, EntryKind, FileError, ListError, Ran, RunError, WriteError, WriteMode};
#[cfg(unix)]
pub use interp::{Folder, Programs};

/// Checks and lowers source text. `hosts` are the host functions it may call;
/// `require_main` applies the CLI's program contract.
#[doc(hidden)]
pub fn compile(
    source: &str,
    hosts: &[ir::HostSig],
    require_main: bool,
) -> Result<ir::Program, CompileError> {
    lowered(source, hosts, None, require_main, false, None).map(|(program, _)| program)
}

/// Like `compile`, for a script that may import `modules` of the app that runs it.
pub(crate) fn compile_embedded(
    source: &str,
    hosts: &[ir::HostSig],
    modules: &lower::Interfaces,
) -> Result<ir::Program, CompileError> {
    lowered(source, hosts, Some(modules), false, false, None).map(|(program, _)| program)
}

/// Like `compile`, with the tests in the source and what `expect` calls. Also
/// returns what the imported modules publish.
pub(crate) fn compile_tests(
    source: &str,
    require_main: bool,
    repeats: Option<&mut repeat::Index>,
) -> Result<(ir::Program, lower::Interfaces), CompileError> {
    lowered(
        source,
        &lower::expectations(),
        None,
        require_main,
        true,
        repeats,
    )
}

fn lowered(
    source: &str,
    hosts: &[ir::HostSig],
    host_modules: Option<&lower::Interfaces>,
    require_main: bool,
    tests: bool,
    mut repeats: Option<&mut repeat::Index>,
) -> Result<(ir::Program, lower::Interfaces), CompileError> {
    let file =
        parser::parse(lexer::lex(source)).map_err(|error| CompileError::Source(vec![*error]))?;
    if host_modules.is_none()
        && let Some(error) = package::Target::Program.missing_app(&file)
    {
        return Err(CompileError::Source(vec![error]));
    }
    if let Some(span) = module_syntax(&file) {
        let error = Diagnostic::new(
            Code::NeedsPackage,
            span,
            "imports and exports need a package directory, not a single file; only `std::` modules work here",
        );
        return Err(CompileError::Source(vec![error]));
    }
    let path: std::rc::Rc<str> = "".into();
    let files = library::imported(&file);
    let mut interfaces = library::publish(&files);
    let mut hosts = hosts.to_vec();
    if let Some(modules) = host_modules {
        interfaces.extend(modules.clone());
        if file.imports.iter().any(|i| i.path == ["std", "jobs"]) {
            let path = lower::jobs::MODULE;
            interfaces.insert(
                path.into(),
                Some(interface::Interface::parse(path, "").unwrap()),
            );
            hosts.extend(lower::jobs::signatures());
        }
    }
    let module = lower::checked(
        &path,
        &file,
        &interfaces,
        &hosts,
        require_main,
        tests,
        repeats.as_deref_mut(),
    )
    .map_err(CompileError::Source)?;
    let mut modules = std::collections::BTreeMap::from([(path.clone(), module)]);
    for (name, file) in files {
        let module = lower::module(&name, &file, &interfaces, &[], false, false);
        let module = module.unwrap_or_else(|_| panic!("`{name}` is tested"));
        modules.insert(name, module);
    }
    let entry = lower::entry(&modules[&path].functions);
    let program = ir::Program {
        main: require_main.then(|| ir::Symbol {
            module: path,
            name: entry.into(),
        }),
        modules,
        hosts,
    };
    validate::partial(&program, &Default::default(), repeats.as_deref())
        .map_err(|error| CompileError::Internal(format!("invalid IR {error}")))?;
    Ok((program, interfaces))
}

/// The standard library with its own tests, as one program.
#[doc(hidden)]
pub fn library_tests() -> Result<ir::Program, CompileError> {
    let files = library::files(library::WITH_TESTS);
    let interfaces = library::publish(&files);
    let hosts = lower::expectations();
    let mut modules = std::collections::BTreeMap::new();
    for (name, file) in files {
        let module = lower::module(&name, &file, &interfaces, &hosts, false, true)
            .map_err(CompileError::Source)?;
        modules.insert(name, module);
    }
    Ok(ir::Program {
        main: None,
        modules,
        hosts,
    })
}

/// What a self-contained module at `path`, such as `net::http`, publishes.
/// Use `package::interfaces` for signatures with imported types. Trusts `path` to be
/// names joined by `::`; no import can match the fingerprints of anything else.
#[doc(hidden)]
pub fn publish(path: &str, source: &str) -> Result<interface::Interface, CompileError> {
    let file =
        parser::parse(lexer::lex(source)).map_err(|error| CompileError::Source(vec![*error]))?;
    interface::Interface::publish(path, &file, &Default::default()).map_err(CompileError::Source)
}

/// Whether this source only compiles as part of a package. One with a syntax error doesn't say.
pub(crate) fn needs_package(source: &str) -> bool {
    parser::parse(lexer::lex(source)).is_ok_and(|file| module_syntax(&file).is_some())
}

/// The first import or export in the file that needs a package.
fn module_syntax(file: &ast::File) -> Option<Span> {
    let elsewhere = |import: &&ast::Import| !library::owns(&import.path.join("::"));
    let import = file
        .imports
        .iter()
        .find(elsewhere)
        .map(|import| import.span);
    import
        .or_else(|| file.types.iter().find_map(|decl| decl.export))
        .or_else(|| file.functions.iter().find_map(|function| function.export))
}
