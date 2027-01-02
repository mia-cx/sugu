//! `sugu`: the stage-zero Sugu compiler for the scalar alpha.
//! `docs/alpha.md` specifies the commands and language it accepts.

use std::ffi::OsString;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;

use sugu::diag::{Span, json_entry, json_string};
use sugu::faults::{self, Outcome, Report};
use sugu::interface::Interface;
use sugu::interp::{self, Trap};
use sugu::package::{self, Problem};
use sugu::testing::{self, Failure};
use sugu::{emit_c, ir, native};

use sugu::direct::{self, Refused, World};

const USAGE: &str = "\
Usage:
  sugu check [--json] PATH    check a program
  sugu run PATH [ARGUMENT]... check, then run a program
  sugu PATH [ARGUMENT]...     the same, when PATH ends in .sg or has a slash
  sugu --read FOLDER PATH ... the same, and let it read the files in FOLDER
  sugu --write FOLDER PATH ... the same, and let it write files there
  sugu --no-write PATH ...    the same for a program that writes, but refuse every write
  sugu --run NAME PATH ...    the same, and let it start this program, once for each
  sugu --memory MIB PATH ...  the same, with up to this many MiB for its data, not 512
  sugu --interpret PATH ...   the same, without generating machine code
  sugu test [--json] PATH     run the tests in a file or package
  sugu test --faults PATH     plant faults and list those that no test notices
  sugu fmt [--check] PATH     lay out a file or package, or list what isn't
  sugu interface PATH         print what a file or package exports
  sugu interface std          print what the standard library offers
  sugu interface TYPE         list calls on Array, Map, String or Float
  sugu emit c PATH            print the generated C to stdout
  sugu emit js PATH           print a JavaScript module to stdout. Programs can't
                              use input, files or other programs there yet
  sugu emit js --lib [--host NAME=FILE]... DIR
                              export the functions of main.sg for JavaScript.
                              `check` and `test` take the same options
  sugu build PATH -o OUTPUT   compile a program to a native executable
  sugu guide                  print a short guide to the language, with examples
  sugu help                   show this help
  sugu --version              show the version

PATH is a .sg file, or a folder with main.sg.
`interface --no-docs` leaves out the documentation.
`build` runs the C compiler named by $CC, or `cc`, without a shell. It reuses
modules it compiled before. Pass `--no-cache` to `check` or `build` for a fresh run.
Pass `--no-alloc` to either command to reject code that needs an allocator.

Exit status: 0 success, 1 program or build error, 2 usage error,
70 internal compiler error, 101 runtime panic. A program can choose its own.";

const PROGRAM_ERROR: u8 = 1;
const USAGE_ERROR: u8 = 2;
const INTERNAL_ERROR: u8 = 70;
const PANIC_STATUS: u8 = 101;
/// What a shell reports for a program whose output nobody reads any more.
const CLOSED_PIPE: u8 = 141;

/// Generous room for the recursive compile passes, which the 200-level
/// nesting limit bounds. The interpreter keeps Sugu calls on the heap.
const STACK_BYTES: usize = 512 << 20;

/// What a script may take for its data. It is more than one with a mistake should get before
/// it stops, and enough for the files that people have lying around.
const MEMORY_MIB: u32 = 512;

/// What runs a program.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lane {
    /// The direct generator, or the interpreter for a program that it refuses.
    Fastest,
    /// Only the direct generator, which then also reports its own mistakes.
    Direct,
    Interpreter,
}

/// The folders and programs that a script may use.
#[derive(Default)]
struct Grants {
    read: Option<PathBuf>,
    write: Option<PathBuf>,
    /// Start a program that writes, although it can't.
    no_write: bool,
    run: interp::Programs,
}

enum Cli {
    Check {
        source: PathBuf,
        library: Library,
        json: bool,
        reuse: bool,
        no_alloc: bool,
    },
    Run {
        source: PathBuf,
        grants: Grants,
        lane: Lane,
        memory_mib: u32,
        /// Everything after the path belongs to the program.
        arguments: Vec<OsString>,
    },
    Test {
        source: PathBuf,
        library: Library,
        json: bool,
        faults: bool,
    },
    Format {
        source: PathBuf,
        write: bool,
    },
    Interface {
        source: PathBuf,
        docs: bool,
    },
    EmitC(PathBuf),
    EmitJs(PathBuf, Library),
    Build {
        source: PathBuf,
        output: PathBuf,
        reuse: bool,
        no_alloc: bool,
    },
    Guide,
    Help,
    Version,
}

fn main() -> ExitCode {
    // A mistake in Sugu itself prints its message and then ends everything, on any thread.
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        report(panic);
        std::process::exit(INTERNAL_ERROR.into());
    }));
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let worker = thread::Builder::new()
        .name("sugu".into())
        .stack_size(STACK_BYTES)
        .spawn(move || execute(&args))
        .expect("spawn the compiler thread");
    worker.join().expect("a crash has ended the process")
}

fn execute(args: &[OsString]) -> ExitCode {
    let mut cli = match parse_args(args) {
        Ok(cli) => cli,
        Err(message) => {
            eprintln!("sugu: error: {message}\nRun `sugu help` for usage.");
            return ExitCode::from(USAGE_ERROR);
        }
    };
    match &mut cli {
        Cli::Check { source, .. } | Cli::Test { source, .. } => {
            *source = package::owner(std::mem::take(source));
        }
        Cli::Run { source, .. }
        | Cli::Build { source, .. }
        | Cli::EmitC(source)
        | Cli::EmitJs(source, _) => *source = package::entry(std::mem::take(source)),
        _ => {}
    }
    match cli {
        Cli::Help => write_stdout(format!("{USAGE}\n").as_bytes()),
        Cli::Guide => write_stdout(include_bytes!("../../docs/for-agents.md")),
        Cli::Version => write_stdout(format!("sugu {}\n", env!("CARGO_PKG_VERSION")).as_bytes()),
        Cli::Check {
            source,
            library,
            json,
            reuse,
            no_alloc,
        } => match (
            package::check(&source, library.as_deref(), reuse, no_alloc),
            json,
        ) {
            (Ok(warnings), false) => {
                for warning in warnings {
                    eprintln!("{warning}");
                }
                ExitCode::SUCCESS
            }
            (Ok(_), true) => write_stdout(b"[]\n"),
            (Err(error), false) => report(error),
            (Err(error), true) => report_json(error, "", ""),
        },
        Cli::Run {
            source,
            grants,
            arguments,
            lane,
            memory_mib,
        } => match package::plan(&source, lane != Lane::Interpreter) {
            Ok(plan) => run(plan, arguments, &source, &grants, lane, memory_mib),
            Err(error) => report(error),
        },
        Cli::Test {
            source,
            library,
            json,
            faults: true,
        } => match faults::find(&source, library.as_deref()) {
            Ok(Outcome::Failing { passed, failures }) => {
                test_result(passed, failures, &source, json)
            }
            Ok(Outcome::Done(report)) => faults_result(&report, &source, json),
            Err(error) if json => {
                report_json(error, r#"{"errors":"#, r#","passed":0,"failed":[]}"#)
            }
            Err(error) => report(error),
        },
        Cli::Test {
            source,
            library,
            json,
            ..
        } => match package::compile_tests(&source, library.as_deref()) {
            Ok(program) => {
                let (passed, failures) = testing::run(program);
                test_result(passed, failures, &source, json)
            }
            Err(error) if json => {
                report_json(error, r#"{"errors":"#, r#","passed":0,"failed":[]}"#)
            }
            Err(error) => report(error),
        },
        Cli::Format { source, write } => match package::format(&source, write) {
            Ok((changed, problems)) => format_result(&changed, problems, write),
            Err(error) => report(error),
        },
        Cli::Interface { source, docs } => {
            if let Some(name) = source.to_str()
                && let Some(text) = sugu::builtins::interface(name, docs)
                && !source.exists()
            {
                return write_stdout(text.as_bytes());
            }
            match package::interfaces(&source) {
                Ok(interfaces) => write_stdout(interface_text(interfaces, docs).as_bytes()),
                Err(error) => report(error),
            }
        }
        Cli::EmitC(path) => match package::compile(&path) {
            Ok(program) => write_stdout(units(&program, &path).join("\n").as_bytes()),
            Err(error) => report(error),
        },
        Cli::EmitJs(path, library) => match package::javascript(&path, library.as_deref()) {
            Ok(module) => write_stdout(module.as_bytes()),
            Err(error) => report(error),
        },
        Cli::Build {
            source,
            output,
            reuse,
            no_alloc,
        } => build(&source, &output, reuse, no_alloc),
    }
}

fn parse_args(args: &[OsString]) -> Result<Cli, String> {
    let Some((command, rest)) = args.split_first() else {
        return Err("no command given".into());
    };
    let rest: Vec<&OsString> = rest.iter().collect();
    match command.to_str() {
        // For tests and comparisons, so the usage doesn't mention it.
        Some("direct") => parse_run(&rest, Lane::Direct),
        Some("help" | "-h" | "--help") if rest.is_empty() => Ok(Cli::Help),
        Some("guide") if rest.is_empty() => Ok(Cli::Guide),
        Some("--version" | "-V") if rest.is_empty() => Ok(Cli::Version),
        Some("help" | "-h" | "--help" | "guide" | "--version" | "-V") => Err(format!(
            "`{}` takes no arguments",
            command.to_string_lossy()
        )),
        Some("check") => {
            let (library, rest) = library(&rest)?;
            let (off, args): (Vec<_>, Vec<_>) =
                rest.into_iter().partition(|arg| *arg == "--no-cache");
            let (no_alloc, args): (Vec<_>, Vec<_>) =
                args.into_iter().partition(|arg| *arg == "--no-alloc");
            let (json, source) = flag_and_path("check", "--json", &args)?;
            Ok(Cli::Check {
                source,
                library,
                json,
                reuse: off.is_empty(),
                no_alloc: !no_alloc.is_empty(),
            })
        }
        Some("run") => parse_run(&rest, Lane::Fastest),
        Some("--read" | "--write" | "--no-write" | "--run" | "--memory" | "--interpret") => {
            parse_run(&args.iter().collect::<Vec<_>>(), Lane::Fastest)
        }
        Some("test") => {
            let (library, rest) = library(&rest)?;
            let (faults, args): (Vec<_>, Vec<_>) =
                rest.into_iter().partition(|arg| *arg == "--faults");
            let (json, source) = flag_and_path("test", "--json", &args)?;
            Ok(Cli::Test {
                source,
                library,
                json,
                faults: !faults.is_empty(),
            })
        }
        Some("fmt") => {
            let (check, source) = flag_and_path("fmt", "--check", &rest)?;
            Ok(Cli::Format {
                source,
                write: !check,
            })
        }
        Some("interface") => {
            let (no_docs, source) = flag_and_path("interface", "--no-docs", &rest)?;
            Ok(Cli::Interface {
                source,
                docs: !no_docs,
            })
        }
        Some("emit") => match rest.split_first() {
            Some((target, rest)) if target.to_str() == Some("c") => {
                Ok(Cli::EmitC(single_path("emit c", rest)?))
            }
            Some((target, rest)) if target.to_str() == Some("js") => {
                let (library, rest) = library(rest)?;
                Ok(Cli::EmitJs(single_path("emit js", &rest)?, library))
            }
            Some((target, _)) => Err(format!(
                "unknown emit target `{}`; this alpha emits `c` and `js`",
                target.to_string_lossy()
            )),
            None => Err("`emit` needs a target: `sugu emit c PATH` or `sugu emit js PATH`".into()),
        },
        Some("build") => parse_build(&rest),
        // No command looks like this. A script that starts itself comes with a
        // slash, whatever its extension.
        _ if is_program(command) => Ok(Cli::Run {
            source: command.into(),
            grants: Grants::default(),
            lane: Lane::Fastest,
            memory_mib: MEMORY_MIB,
            arguments: rest.into_iter().cloned().collect(),
        }),
        _ => Err(format!("unknown command `{}`", command.to_string_lossy())),
    }
}

/// Accepts `[--read FOLDER] [--write FOLDER | --no-write] [--run NAME]... [--memory MIB]
/// [--interpret] PATH [ARGUMENT]...`, with the options in any order.
fn parse_run(mut rest: &[&OsString], mut lane: Lane) -> Result<Cli, String> {
    let mut grants = Grants::default();
    let mut memory = None;
    while let [option, after @ ..] = rest {
        let (name, folder) = match option.to_str() {
            Some("--read") => ("--read", &mut grants.read),
            Some("--write") => ("--write", &mut grants.write),
            Some("--run") => {
                let [given, after @ ..] = after else {
                    return Err("`--run` needs the NAME of a program".into());
                };
                allow(&mut grants.run, given)?;
                rest = after;
                continue;
            }
            Some("--memory") => {
                let [given, after @ ..] = after else {
                    return Err("`--memory` needs a number of MiB".into());
                };
                let size = given.to_str().and_then(|n| n.parse().ok());
                let Some(size @ 1..) = size else {
                    let given = given.to_string_lossy();
                    return Err(format!(
                        "`--memory` takes a whole number of MiB from 1, such as 1024, and not `{given}`"
                    ));
                };
                if memory.replace(size).is_some() {
                    return Err("`--memory` is given more than once".into());
                }
                rest = after;
                continue;
            }
            Some("--no-write") => {
                grants.no_write = true;
                rest = after;
                continue;
            }
            Some("--interpret") if lane == Lane::Direct => {
                return Err("`--interpret` doesn't go with `direct`".into());
            }
            Some("--interpret") => {
                lane = Lane::Interpreter;
                rest = after;
                continue;
            }
            _ => break,
        };
        let [given, after @ ..] = after else {
            return Err(format!("`{name}` needs a FOLDER"));
        };
        if folder.replace(PathBuf::from(given)).is_some() {
            return Err(format!("`{name}` is given more than once"));
        }
        rest = after;
    }
    if grants.no_write && grants.write.is_some() {
        return Err("`--write` and `--no-write` don't go together".into());
    }
    let (path, arguments) = rest.split_at(rest.len().min(1));
    Ok(Cli::Run {
        source: single_path("run", path)?,
        grants,
        lane,
        memory_mib: memory.unwrap_or(MEMORY_MIB),
        arguments: arguments.iter().copied().cloned().collect(),
    })
}

/// Finds the program for `--run NAME` or `--run NAME=/PATH`, before the script can do
/// anything.
fn allow(programs: &mut interp::Programs, given: &OsString) -> Result<(), String> {
    let Some(text) = given.to_str() else {
        return Err("the NAME after `--run` must be UTF-8".into());
    };
    let (name, path) = match text.split_once('=') {
        None => (text, None),
        Some((name, path)) => (name, Some(Path::new(path))),
    };
    if name.is_empty() || name.contains('/') {
        return Err(format!(
            "`--run {text}` needs a name, as in `--run git` or `--run tool=/full/path/to/tool`"
        ));
    }
    if programs.has(name) {
        return Err(format!("`--run` names `{name}` more than once"));
    }
    let found = match path {
        None => {
            let folders = std::env::var_os("PATH").unwrap_or_default();
            interp::find_program(name, &folders)
                .ok_or_else(|| format!("no folder in your PATH has a program `{name}`"))?
        }
        Some(path) if !path.is_absolute() => {
            return Err(format!(
                "`--run {text}` needs a full path, one that begins with `/`"
            ));
        }
        Some(path) if !interp::is_program(path) => {
            return Err(format!(
                "`{}` is not a program that you can run",
                path.display()
            ));
        }
        Some(path) => path.into(),
    };
    programs.allow(name, found);
    Ok(())
}

/// What `--host NAME=FILE` names, if the arguments have `--lib`.
type Library = Option<Vec<(String, PathBuf)>>;

/// Takes `--lib` and each `--host NAME=FILE` out of the arguments, wherever they stand.
fn library<'a>(rest: &[&'a OsString]) -> Result<(Library, Vec<&'a OsString>), String> {
    let (mut lib, mut hosts, mut others) = (false, Vec::new(), Vec::new());
    let mut args = rest.iter();
    while let Some(&arg) = args.next() {
        if arg == "--lib" {
            lib = true;
        } else if arg == "--host" {
            let binding = args.next().and_then(|s| s.to_str()?.split_once('='));
            let Some((name, file)) =
                binding.filter(|(name, file)| !name.is_empty() && !file.is_empty())
            else {
                return Err("`--host` needs NAME=FILE".into());
            };
            hosts.push((name.into(), file.into()));
        } else {
            others.push(arg);
        }
    }
    if !lib && !hosts.is_empty() {
        return Err("`--host` needs `--lib`".into());
    }
    Ok((lib.then_some(hosts), others))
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

/// Accepts one PATH, with `flag` before or after it.
fn flag_and_path(command: &str, flag: &str, rest: &[&OsString]) -> Result<(bool, PathBuf), String> {
    let (flags, paths): (Vec<_>, Vec<_>) = rest.iter().partition(|arg| **arg == flag);
    Ok((!flags.is_empty(), single_path(command, &paths)?))
}

/// Accepts `PATH -o OUTPUT [--no-cache] [--no-alloc]` in any order.
fn parse_build(rest: &[&OsString]) -> Result<Cli, String> {
    let mut source = None;
    let mut output = None;
    let mut reuse = true;
    let mut no_alloc = false;
    let mut args = rest.iter();
    while let Some(arg) = args.next() {
        if arg.to_str() == Some("-o") {
            let Some(path) = args.next() else {
                return Err("`-o` needs an OUTPUT path".into());
            };
            if output.replace(PathBuf::from(path)).is_some() {
                return Err("`-o` is given more than once".into());
            }
        } else if arg.to_str() == Some("--no-cache") {
            reuse = false;
        } else if arg.to_str() == Some("--no-alloc") {
            no_alloc = true;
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
        (Some(source), Some(output)) => Ok(Cli::Build {
            source,
            output,
            reuse,
            no_alloc,
        }),
        (None, _) => Err("`build` needs a PATH".into()),
        (Some(_), None) => Err("`build` needs `-o OUTPUT`".into()),
    }
}

/// Looks only at the ASCII in a path, whose other bytes may be anything.
fn is_program(arg: &OsString) -> bool {
    let path = arg.to_string_lossy();
    !is_option(arg) && (path.ends_with(".sg") || path.contains('/'))
}

fn is_option(arg: &OsString) -> bool {
    arg.to_string_lossy().starts_with('-')
}

/// Group declarations by module, including calls supplied by the compiler.
fn interface_text(interfaces: Vec<(PathBuf, Interface)>, docs: bool) -> String {
    let texts = interfaces.into_iter().map(|(path, interface)| {
        let mut text = if docs {
            format!("// {}\n{interface}", path.display())
        } else {
            format!("// {}\n{interface:#}", path.display())
        };
        // Only the listing can use T. The checker builds a reader for each requested type.
        if interface.path == "std::json" {
            text.push('\n');
            if docs {
                text.push_str("/// Reads JSON into the expected type T, as in `let rows: Array<Issue> = try json#decode(source)`.\n");
            }
            text.push_str("fn decode(source: String) -> Result<T, Error>\n");
        }
        text
    });
    texts.collect::<Vec<_>>().join("\n")
}

fn units(program: &ir::Program, root: &Path) -> Vec<String> {
    emit_c::emit(program, |module| {
        let path = package::source_path(root, module);
        path.to_string_lossy().into_owned()
    })
}

fn build(root: &Path, output: &Path, reuse: bool, no_alloc: bool) -> ExitCode {
    let mut hints = reuse;
    loop {
        let inputs = match package::build_inputs(root, hints, no_alloc) {
            Ok(inputs) => inputs,
            Err(error) => return report(error),
        };
        match native::build(&inputs, output, reuse) {
            Ok(true) => return ExitCode::SUCCESS,
            // A missing object needs fresh C. The ordinary object cache
            // can still serve every other module on this second pass.
            Ok(false) => hints = false,
            Err(message) => return fail(&message),
        }
    }
}

fn report(error: package::Error) -> ExitCode {
    let problems = match error {
        package::Error::Program(problems) => problems,
        package::Error::Internal(message) => {
            eprintln!("sugu: {}", sugu::CompileError::Internal(message));
            return ExitCode::from(INTERNAL_ERROR);
        }
    };
    for problem in problems {
        match problem {
            Problem::File { message, .. } => eprintln!("sugu: error: {message}"),
            Problem::Source(path, errors) => {
                for error in errors {
                    eprintln!("{}", error.render(&path.to_string_lossy()));
                }
            }
        }
    }
    ExitCode::from(PROGRAM_ERROR)
}

/// Prints an array with one error per line, between two pieces of text.
fn report_json(error: package::Error, before: &str, after: &str) -> ExitCode {
    let package::Error::Program(problems) = error else {
        return report(error);
    };
    let entries = problems.iter().flat_map(|problem| match problem {
        Problem::File {
            code,
            path,
            message,
        } => vec![json_entry(
            *code,
            &path.to_string_lossy(),
            None,
            message,
            None,
        )],
        Problem::Source(path, errors) => {
            let path = path.to_string_lossy();
            errors.iter().map(|error| error.json(&path)).collect()
        }
    });
    let entries = entries.collect::<Vec<_>>().join(",\n");
    let text = format!("{before}[{entries}]{after}\n");
    match write_stdout(text.as_bytes()) {
        ExitCode::SUCCESS => ExitCode::from(PROGRAM_ERROR),
        failure => failure,
    }
}

fn test_result(passed: usize, failures: Vec<Failure>, root: &Path, json: bool) -> ExitCode {
    let path = |module: &str| {
        let path = package::source_path(root, module);
        path.to_string_lossy().into_owned()
    };
    let mut text = String::new();
    if json {
        let entry = |f: &Failure| failure_json(f, &path(&f.module), &path(&f.test_module));
        let entries: Vec<_> = failures.iter().map(entry).collect();
        let entries = entries.join(",\n");
        text = format!(r#"{{"errors":[],"passed":{passed},"failed":[{entries}]}}"#) + "\n";
    } else {
        for failure in &failures {
            let Failure {
                span,
                message,
                test,
                ..
            } = failure;
            let (file, line, col) = (path(&failure.module), span.line, span.col);
            text += &format!("{file}:{line}:{col}: failed: {test:?}: {message}\n");
            // In its own file, the name says enough.
            if failure.module != failure.test_module {
                let (file, place) = (path(&failure.test_module), failure.test_span);
                text += &format!("    the test is at {file}:{}:{}\n", place.line, place.col);
            }
            for line in failure.output.lines() {
                text += &format!("    | {line}\n");
            }
        }
        let failed = failures.len();
        text += &format!("{passed} passed, {failed} failed\n");
    }
    match write_stdout(text.as_bytes()) {
        ExitCode::SUCCESS if !failures.is_empty() => ExitCode::from(PROGRAM_ERROR),
        status => status,
    }
}

fn faults_result(report: &Report, root: &Path, json: bool) -> ExitCode {
    let path = |module: &str| {
        let path = package::source_path(root, module);
        path.to_string_lossy().into_owned()
    };
    let mut text = String::new();
    let missed = report.unnoticed.len();
    let noticed = report.planted - missed;
    if json {
        let place = |module: &str, span: &Span| {
            let file = json_string(&path(module));
            format!(
                r#""file":{file},"line":{},"column":{}"#,
                span.line, span.col
            )
        };
        let unnoticed = report.unnoticed.iter().map(|fault| {
            let (was, now) = (json_string(&fault.was), json_string(&fault.now));
            let place = place(&fault.module, &fault.span);
            format!(r#"{{{place},"was":{was},"now":{now}}}"#)
        });
        let unreached = report.unreached.iter().map(|function| {
            let place = place(&function.module, &function.span);
            format!(
                r#"{{{place},"function":{}}}"#,
                json_string(&function.function)
            )
        });
        text = format!(
            r#"{{"errors":[],"planted":{},"noticed":{noticed},"left_out":{},"unnoticed":[{}],"unreached":[{}]}}"#,
            report.planted,
            report.left_out,
            unnoticed.collect::<Vec<_>>().join(",\n"),
            unreached.collect::<Vec<_>>().join(",\n"),
        ) + "\n";
    } else {
        for function in &report.unreached {
            let (file, place) = (path(&function.module), function.span);
            let name = &function.function;
            text += &format!(
                "{file}:{}:{}: no test reaches `{name}`\n",
                place.line, place.col
            );
        }
        for fault in &report.unnoticed {
            let (file, place, was) = (path(&fault.module), fault.span, &fault.was);
            let change = match fault.now.trim() {
                "" => "can be left out".into(),
                now => format!("can be `{now}`"),
            };
            text += &format!(
                "{file}:{}:{}: `{was}` {change} and no test fails\n",
                place.line, place.col
            );
        }
        if report.left_out > 0 {
            text += &format!("{} more faults were not tried\n", report.left_out);
        }
        text += &format!("{} faults planted, {missed} not noticed\n", report.planted);
    }
    match write_stdout(text.as_bytes()) {
        ExitCode::SUCCESS if missed > 0 || !report.unreached.is_empty() => {
            ExitCode::from(PROGRAM_ERROR)
        }
        status => status,
    }
}

fn failure_json(failure: &Failure, path: &str, test_path: &str) -> String {
    let text = |value: Option<&String>| value.map_or("null".into(), |value| json_string(value));
    let difference = failure.difference.as_ref();
    format!(
        r#"{{"test":{},"test_file":{},"test_line":{},"file":{},"line":{},"column":{},"message":{},"expected":{},"actual":{},"output":{}}}"#,
        json_string(&failure.test),
        json_string(test_path),
        failure.test_span.line,
        json_string(path),
        failure.span.line,
        failure.span.col,
        json_string(&failure.message),
        text(difference.map(|d| &d.expected)),
        text(difference.map(|d| &d.actual)),
        json_string(&failure.output),
    )
}

/// `--check` lists the files to format on stdout and fails if there are any.
fn format_result(changed: &[PathBuf], problems: Vec<Problem>, write: bool) -> ExitCode {
    if !write {
        let list: String = changed
            .iter()
            .map(|path| format!("{}\n", path.display()))
            .collect();
        let written = write_stdout(list.as_bytes());
        if written != ExitCode::SUCCESS {
            return written;
        }
    }
    if !problems.is_empty() {
        return report(package::Error::Program(problems));
    }
    if write || changed.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(PROGRAM_ERROR)
    }
}

fn run(
    plan: package::Plan,
    arguments: Vec<OsString>,
    path: &Path,
    grants: &Grants,
    lane: Lane,
    memory_mib: u32,
) -> ExitCode {
    let open = |folder: &Option<PathBuf>, verb: &str| {
        let folder = folder.as_ref()?;
        Some(interp::Folder::open(folder).map_err(|error| {
            complain(&format!("cannot {verb} in `{}`: {error}", folder.display()));
            ExitCode::from(USAGE_ERROR)
        }))
    };
    let read = open(&grants.read, "read").transpose();
    let write = open(&grants.write, "write").transpose();
    let (read, write) = match (read, write) {
        (Ok(read), Ok(write)) => (read, write),
        (Err(status), _) | (_, Err(status)) => return status,
    };
    let path_text = path.display();
    for (service, settled, message) in [
        (
            ir::Services::FILE_READ,
            read.is_some(),
            "reads files. To allow it the files in one folder, put `--read FOLDER` before its path",
        ),
        (
            ir::Services::FILE_WRITE,
            write.is_some() || grants.no_write,
            "writes files. To let it write in one folder, put `--write FOLDER` before its path. If this run changes nothing, such as a preview, put `--no-write`",
        ),
    ] {
        if plan.needs().has(service) && !settled {
            complain(&format!("{path_text} {message}"));
            return ExitCode::from(USAGE_ERROR);
        }
    }
    interp::remember_endings();
    let programs = &grants.run;
    if plan.needs().has(ir::Services::PROGRAMS) && programs.iter().next().is_none() {
        complain(&format!(
            "{path_text} starts other programs. To allow one, put `--run NAME` before its path"
        ));
        return ExitCode::from(USAGE_ERROR);
    }
    // The script could replace such a program with another one.
    let inside = grants.write.as_ref().and_then(|folder| {
        let mut programs = programs.iter();
        programs.find(|(_, program)| interp::lies_in(program, folder))
    });
    if let Some((name, _)) = inside {
        complain(&format!(
            "`--write` would let {path_text} replace the program `{name}`. Allow another folder"
        ));
        return ExitCode::from(USAGE_ERROR);
    }
    if !plan.takes_arguments() && !arguments.is_empty() {
        complain("this program takes no arguments");
        return ExitCode::from(USAGE_ERROR);
    }
    let arguments = arguments.into_iter();
    let arguments = arguments.map(|a| interp::valid_text(a.into_encoded_bytes()).into());
    let arguments: Vec<std::rc::Rc<str>> = arguments.collect();
    let mut out = BufWriter::new(io::stdout().lock());
    let mut err = io::LineWriter::new(io::stderr().lock());
    let mut input = interp::Input::new(io::stdin());
    let mut files = read.map(|folder| {
        move |name: &str| match name.strip_suffix('/') {
            Some(name) => interp::listing(folder.list(name)),
            None => folder.read(name),
        }
    });
    let writes = write.is_some() || grants.no_write;
    let mut writer = writes.then_some(|name: &str, text: &str, mode| match &write {
        Some(folder) => folder.write(name, text, mode),
        None => Err(interp::WriteError::Disallowed),
    });
    let mut run = |name: &str, args: &[&str]| programs.run(name, args);
    // Each way of running borrows all of it, one after the other.
    macro_rules! world {
        () => {
            World {
                arguments: &arguments,
                input: &mut input,
                files: files.as_mut().map(|files| files as _),
                writer: writer.as_mut().map(|writer| writer as _),
                programs: Some(&mut run),
                out: &mut out,
                err: &mut err,
                memory: usize::try_from(u64::from(memory_mib) << 20).unwrap_or(usize::MAX),
            }
        };
    }
    if lane != Lane::Interpreter {
        match direct::run(&plan, world!()) {
            Ok(outcome) if outcome.leaked && lane == Lane::Direct => {
                return fail("the direct generator left owned storage alive");
            }
            Ok(outcome) => return finish_run(path, outcome.result, &mut out, memory_mib),
            Err(Refused(reason)) if lane == Lane::Direct => return fail(&reason),
            // Nothing has run or read anything yet.
            Err(Refused(_)) => {}
        }
    }
    let program = match plan.program() {
        Ok(program) => program,
        Err(error) => return report(error),
    };
    let result = interp::run(program, world!());
    drop(err);
    finish_run(path, result, &mut out, memory_mib)
}

fn finish_run(
    path: &Path,
    result: Result<u8, (std::rc::Rc<str>, Trap)>,
    out: &mut impl Write,
    memory_mib: u32,
) -> ExitCode {
    // Flush before reporting a panic so stdout output precedes it.
    let flushed = out.flush();
    match (result, flushed) {
        (Err((module, Trap::Panic { message, span })), _) => {
            let status = panic_at(path, &module, span, message);
            if message == ir::PANIC_MEMORY {
                complain(&format!(
                    "  The limit is {memory_mib} MiB. `--memory MIB` before the path sets another"
                ));
            }
            status
        }
        (Err((_, Trap::Output(error))), _) | (Ok(_), Err(error)) => program_output_error(error),
        (Err((_, Trap::OutOfFuel | Trap::Cancelled | Trap::Host { .. })), _) => {
            unreachable!("the CLI runs without fuel limits, stop flags or host functions")
        }
        (Ok(status), Ok(())) => ExitCode::from(status),
    }
}

fn panic_at(path: &Path, module: &str, span: Span, message: &str) -> ExitCode {
    complain(&format!(
        "panic: {message}\n  at {}:{}:{}",
        package::source_path(path, module).to_string_lossy(),
        span.line,
        span.col
    ));
    ExitCode::from(PANIC_STATUS)
}

fn program_output_error(error: io::Error) -> ExitCode {
    if error.kind() == io::ErrorKind::BrokenPipe {
        return ExitCode::from(CLOSED_PIPE);
    }
    fail(&format!("cannot write output: {error}"))
}

fn flush_stdout(bytes: &[u8]) -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    stdout.write_all(bytes)?;
    stdout.flush()
}

fn write_stdout(bytes: &[u8]) -> ExitCode {
    match flush_stdout(bytes) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => fail(&format!("cannot write output: {error}")),
    }
}

/// Writes to stderr. When even that fails, only the exit status can tell.
fn complain(message: &str) {
    let _ = writeln!(io::stderr(), "{message}");
}

fn fail(message: &str) -> ExitCode {
    complain(&format!("sugu: error: {message}"));
    ExitCode::from(PROGRAM_ERROR)
}
