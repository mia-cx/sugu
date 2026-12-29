//! `sugu`: the stage-zero Sugu compiler for the scalar alpha.
//! `docs/alpha.md` specifies the commands and language it accepts.

use std::ffi::OsString;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;

use sugu::interface::Interface;
use sugu::interp::{self, Trap};
use sugu::{emit_c, ir, native, package};

const USAGE: &str = "\
Usage:
  sugu check PATH             check a program
  sugu run PATH               check, then interpret a program
  sugu interface PATH         print what a file or package exports
  sugu emit c PATH            print the generated C to stdout
  sugu build PATH -o OUTPUT   compile a program to a native executable
  sugu help                   show this help
  sugu --version              show the version

PATH is a .sg file, or a folder with main.sg.
`interface --no-docs` leaves out the documentation.
`build` runs the C compiler named by $CC, or `cc`, without a shell.

Exit status: 0 success, 1 program or build error, 2 usage error,
70 internal compiler error, 101 runtime panic.";

const PROGRAM_ERROR: u8 = 1;
const USAGE_ERROR: u8 = 2;
const INTERNAL_ERROR: u8 = 70;
const PANIC_STATUS: u8 = 101;

/// Generous room for the recursive compile passes, which the 200-level
/// nesting limit bounds. The interpreter keeps Sugu calls on the heap.
const STACK_BYTES: usize = 512 << 20;

enum Cli {
    Check(PathBuf),
    Run(PathBuf),
    Interface { source: PathBuf, docs: bool },
    EmitC(PathBuf),
    Build { source: PathBuf, output: PathBuf },
    Help,
    Version,
}

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let worker = thread::Builder::new()
        .name("sugu".into())
        .stack_size(STACK_BYTES)
        .spawn(move || execute(&args))
        .expect("spawn the compiler thread");
    // A host panic has already printed its message.
    worker.join().unwrap_or(ExitCode::from(INTERNAL_ERROR))
}

fn execute(args: &[OsString]) -> ExitCode {
    let cli = match parse_args(args) {
        Ok(cli) => cli,
        Err(message) => {
            eprintln!("sugu: error: {message}\nRun `sugu help` for usage.");
            return ExitCode::from(USAGE_ERROR);
        }
    };
    match cli {
        Cli::Help => write_stdout(format!("{USAGE}\n").as_bytes()),
        Cli::Version => write_stdout(format!("sugu {}\n", env!("CARGO_PKG_VERSION")).as_bytes()),
        Cli::Check(path) => match package::check(&path) {
            Ok(_) => ExitCode::SUCCESS,
            Err(error) => report(error),
        },
        Cli::Run(path) => match package::compile(&path) {
            Ok(program) => run(program, &path),
            Err(error) => report(error),
        },
        Cli::Interface { source, docs } => match package::interfaces(&source) {
            Ok(interfaces) => write_stdout(interface_text(interfaces, docs).as_bytes()),
            Err(error) => report(error),
        },
        Cli::EmitC(path) => match package::compile(&path) {
            Ok(program) => write_stdout(units(&program, &path).join("\n").as_bytes()),
            Err(error) => report(error),
        },
        Cli::Build { source, output } => match package::compile(&source) {
            Ok(program) => build(&program, &source, &output),
            Err(error) => report(error),
        },
    }
}

fn parse_args(args: &[OsString]) -> Result<Cli, String> {
    let Some((command, rest)) = args.split_first() else {
        return Err("no command given".into());
    };
    let rest: Vec<&OsString> = rest.iter().collect();
    match command.to_str() {
        Some("help" | "-h" | "--help") if rest.is_empty() => Ok(Cli::Help),
        Some("--version" | "-V") if rest.is_empty() => Ok(Cli::Version),
        Some("help" | "-h" | "--help" | "--version" | "-V") => Err(format!(
            "`{}` takes no arguments",
            command.to_string_lossy()
        )),
        Some("check") => Ok(Cli::Check(single_path("check", &rest)?)),
        Some("run") => Ok(Cli::Run(single_path("run", &rest)?)),
        Some("interface") => parse_interface(&rest),
        Some("emit") => match rest.split_first() {
            Some((target, rest)) if target.to_str() == Some("c") => {
                Ok(Cli::EmitC(single_path("emit c", rest)?))
            }
            Some((target, _)) => Err(format!(
                "unknown emit target `{}`; this alpha emits only `c`",
                target.to_string_lossy()
            )),
            None => Err("`emit` needs a target: `sugu emit c PATH`".into()),
        },
        Some("build") => parse_build(&rest),
        _ => Err(format!("unknown command `{}`", command.to_string_lossy())),
    }
}

fn single_path(command: &str, rest: &[&OsString]) -> Result<PathBuf, String> {
    match rest {
        [path] if !is_option(path) => Ok(PathBuf::from(path)),
        [option] => Err(format!(
            "unknown option `{}` for `{command}`",
            option.to_string_lossy()
        )),
        _ => Err(format!("`{command}` takes exactly one PATH")),
    }
}

/// Accepts `PATH --no-docs` with the option before or after the path.
fn parse_interface(rest: &[&OsString]) -> Result<Cli, String> {
    let (options, paths): (Vec<_>, Vec<_>) = rest.iter().partition(|arg| **arg == "--no-docs");
    Ok(Cli::Interface {
        source: single_path("interface", &paths)?,
        docs: options.is_empty(),
    })
}

/// Accepts `PATH -o OUTPUT` with the option before or after the path.
fn parse_build(rest: &[&OsString]) -> Result<Cli, String> {
    let mut source = None;
    let mut output = None;
    let mut args = rest.iter();
    while let Some(arg) = args.next() {
        if arg.to_str() == Some("-o") {
            let Some(path) = args.next() else {
                return Err("`-o` needs an OUTPUT path".into());
            };
            if output.replace(PathBuf::from(path)).is_some() {
                return Err("`-o` is given more than once".into());
            }
        } else if is_option(arg) {
            return Err(format!(
                "unknown option `{}` for `build`",
                arg.to_string_lossy()
            ));
        } else if source.replace(PathBuf::from(arg)).is_some() {
            return Err("`build` takes exactly one PATH".into());
        }
    }
    match (source, output) {
        (Some(source), Some(output)) => Ok(Cli::Build { source, output }),
        (None, _) => Err("`build` needs a PATH".into()),
        (Some(_), None) => Err("`build` needs `-o OUTPUT`".into()),
    }
}

fn is_option(arg: &OsString) -> bool {
    arg.to_string_lossy().starts_with('-')
}

/// Each module under a comment with its file, so the text of several modules
/// stays valid Sugu that an agent can tell apart.
fn interface_text(interfaces: Vec<(PathBuf, Interface)>, docs: bool) -> String {
    let texts = interfaces.into_iter().map(|(path, mut interface)| {
        if !docs {
            interface.exports.iter_mut().for_each(|e| e.docs = None);
        }
        format!("// {}\n{interface}", path.display())
    });
    texts.collect::<Vec<_>>().join("\n")
}

fn units(program: &ir::Program, root: &Path) -> Vec<String> {
    emit_c::emit(program, |module| {
        let path = package::source_path(root, module);
        path.to_string_lossy().into_owned()
    })
}

fn build(program: &ir::Program, root: &Path, output: &Path) -> ExitCode {
    let modules = program.modules.keys();
    let sources: Vec<_> = modules
        .map(|module| package::source_path(root, module))
        .collect();
    match native::build(&units(program, root), &sources, output) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => fail(&message),
    }
}

fn report(error: package::Error) -> ExitCode {
    match error {
        package::Error::Input(message) => fail(&message),
        package::Error::Source(files) => {
            for (path, diagnostics) in files {
                for diagnostic in diagnostics {
                    eprintln!("{}", diagnostic.render(&path.to_string_lossy()));
                }
            }
            ExitCode::from(PROGRAM_ERROR)
        }
        package::Error::Internal(message) => {
            eprintln!("sugu: {}", sugu::CompileError::Internal(message));
            ExitCode::from(INTERNAL_ERROR)
        }
    }
}

fn run(program: ir::Program, path: &Path) -> ExitCode {
    let mut out = BufWriter::new(io::stdout().lock());
    let result = interp::run(program, &mut out);
    // Flush before reporting a panic so stdout output precedes it.
    let flushed = out.flush();
    match (result, flushed) {
        (Err((module, Trap::Panic { message, span })), _) => {
            eprintln!(
                "panic: {message}\n  at {}:{}:{}",
                package::source_path(path, &module).to_string_lossy(),
                span.line,
                span.col
            );
            ExitCode::from(PANIC_STATUS)
        }
        (Err((_, Trap::Output(error))), _) | (Ok(()), Err(error)) => {
            fail(&format!("cannot write output: {error}"))
        }
        (Err((_, Trap::OutOfFuel | Trap::Host { .. })), _) => {
            unreachable!("the CLI runs with unlimited fuel and no host functions")
        }
        (Ok(()), Ok(())) => ExitCode::SUCCESS,
    }
}

fn write_stdout(bytes: &[u8]) -> ExitCode {
    let mut stdout = io::stdout().lock();
    match stdout.write_all(bytes).and_then(|()| stdout.flush()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => fail(&format!("cannot write output: {error}")),
    }
}

fn fail(message: &str) -> ExitCode {
    eprintln!("sugu: error: {message}");
    ExitCode::from(PROGRAM_ERROR)
}
