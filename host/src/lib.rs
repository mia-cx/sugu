//! Stage-zero Sugu: the compiler behind the `sugu` CLI, and an embedding
//! API that runs Sugu functions inside a Rust application.
//!
//! [`Runtime`] is the embedding entry point; `docs/embedding.md` describes
//! it. `docs/alpha.md` specifies the language and the CLI.

mod ast;
mod cache;
mod embed;
mod incremental;
mod lexer;
mod lower;
mod parser;
mod structs;
mod validate;

// Compiler internals the `sugu` CLI uses. They are not a stable API.
#[doc(hidden)]
pub mod diag;
#[doc(hidden)]
pub mod emit_c;
#[doc(hidden)]
pub mod faults;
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
    CallError, CompileError, HostFn, HostReturn, RegisterError, Runtime, Script, ScriptType, Value,
};

/// Checks and lowers source text. `hosts` are the host functions it may call;
/// `require_main` applies the CLI's program contract.
#[doc(hidden)]
pub fn compile(
    source: &str,
    hosts: &[ir::HostSig],
    require_main: bool,
) -> Result<ir::Program, CompileError> {
    lowered(source, hosts, require_main, false)
}

/// Like `compile`, with the tests in the source and what `expect` calls.
pub(crate) fn compile_tests(source: &str, require_main: bool) -> Result<ir::Program, CompileError> {
    lowered(source, &lower::expectations(), require_main, true)
}

fn lowered(
    source: &str,
    hosts: &[ir::HostSig],
    require_main: bool,
    tests: bool,
) -> Result<ir::Program, CompileError> {
    let file =
        parser::parse(lexer::lex(source)).map_err(|error| CompileError::Source(vec![*error]))?;
    if let Some(span) = module_syntax(&file) {
        let error = Diagnostic::new(
            Code::NeedsPackage,
            span,
            "imports and exports need a package directory, not a single file",
        );
        return Err(CompileError::Source(vec![error]));
    }
    let path: std::rc::Rc<str> = "".into();
    let module = lower::module(
        &path,
        &file,
        &Default::default(),
        hosts,
        require_main,
        tests,
    )
    .map_err(CompileError::Source)?;
    let program = ir::Program {
        main: require_main.then(|| ir::Symbol {
            module: path.clone(),
            name: "main".into(),
        }),
        modules: [(path, module)].into(),
        hosts: hosts.to_vec(),
    };
    validate::validate(&program)
        .map_err(|error| CompileError::Internal(format!("invalid IR {error}")))?;
    Ok(program)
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

/// The first import or export in the file.
fn module_syntax(file: &ast::File) -> Option<Span> {
    let import = file.imports.first().map(|import| import.span);
    import
        .or_else(|| file.structs.iter().find_map(|decl| decl.export))
        .or_else(|| file.functions.iter().find_map(|function| function.export))
}
