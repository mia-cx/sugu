//! Runs the tests of a program in the reference interpreter. Each one starts
//! with nothing from the others and reaches nothing outside the program.

use std::fmt::Write as _;
use std::io;
use std::rc::Rc;

use crate::diag::Span;
use crate::interp::{self, Env, Executable, Trap, Value};
use crate::ir::Program;
use crate::lower;

/// Interpreter fuel for one test.
pub(crate) const STEPS: u64 = 10_000_000;

/// What is kept of the text a test prints. The rest is only counted.
const OUTPUT_LIMIT: usize = 16 << 10;

pub struct Failure {
    /// The name of the test, and where it stands. Other files may have a test
    /// with the same name.
    pub test: String,
    pub test_module: Rc<str>,
    pub test_span: Span,
    /// The module where it failed, which may be one that the test calls.
    pub module: Rc<str>,
    pub span: Span,
    pub message: String,
    /// The two sides of the `expect` that failed.
    pub difference: Option<Difference>,
    /// What the test printed.
    pub output: String,
}

#[derive(Clone)]
pub struct Difference {
    /// Written as in Sugu source.
    pub expected: String,
    pub actual: String,
}

/// Runs every test. Returns how many passed.
pub fn run(program: Program) -> (usize, Vec<Failure>) {
    let (passed, failures) = passes(&Executable::link(program), false);
    (passed.len(), failures)
}

/// Whether a test fails when it may take this many steps.
pub(crate) fn fails(program: &Executable, module: &str, function: &str, limit: u64) -> bool {
    run_one(
        program,
        module,
        function,
        limit,
        false,
        &mut Output::default(),
    )
    .is_err()
}

/// A function, by the names of its module and itself.
pub(crate) type Name = (Rc<str>, Rc<str>);

/// A test that passed.
pub(crate) struct Passed {
    pub test: Name,
    pub steps: u64,
    /// Which functions it called, directly or through others. `named` tells
    /// their names. Empty unless watched.
    pub ran: Vec<bool>,
}

/// Runs every test in the order of the modules and their source. With `watch`,
/// also finds out what each one calls.
pub(crate) fn passes(program: &Executable, watch: bool) -> (Vec<Passed>, Vec<Failure>) {
    let mut tests = Vec::new();
    for (path, name, origin) in program.all() {
        if let Some(test) = lower::test_in(name) {
            tests.push((path.clone(), name.clone(), test.to_string(), origin));
        }
    }
    crate::gather::sort_by(&mut tests, &|(a, .., x), (b, .., y)| {
        (a, x.line, x.col).cmp(&(b, y.line, y.col))
    });
    let mut failures = Vec::new();
    let mut passed = Vec::new();
    for (module, function, test, span) in tests {
        let mut output = Output::default();
        match run_one(program, &module, &function, STEPS, watch, &mut output) {
            Ok((steps, ran)) => passed.push(Passed {
                test: (module, function),
                steps,
                ran,
            }),
            Err(problem) => failures.push(Failure {
                test,
                test_module: module.clone(),
                test_span: span,
                module: problem.module.unwrap_or(module),
                span: problem.span.unwrap_or(span),
                message: problem.message,
                difference: problem.difference,
                output: output.text(),
            }),
        }
    }
    (passed, failures)
}

/// Why a test failed. Without a place, it is about the test as a whole.
struct Problem {
    module: Option<Rc<str>>,
    span: Option<Span>,
    message: String,
    difference: Option<Difference>,
}

fn run_one(
    program: &Executable,
    module: &str,
    function: &str,
    limit: u64,
    watch: bool,
    output: &mut Output,
) -> Result<(u64, Vec<bool>), Problem> {
    let mut checks = 0u64;
    let mut difference = None;
    let supplied = lower::expectations().len();
    let mut expect = |kind: usize, values: Vec<Value>| {
        if kind >= supplied {
            let name = &program.hosts[kind].name;
            return Err(format!(
                "`{name}` belongs to the host, which a test doesn't have"
            ));
        }
        checks += 1;
        let [actual, expected, field] = values.as_slice() else {
            unreachable!("the validator checks argument counts");
        };
        if actual == expected {
            return Ok(None);
        }
        let found = Difference {
            expected: written(expected),
            actual: written(actual),
        };
        let place = match field {
            Value::Str(field) if !field.is_empty() => format!("field `{field}`: "),
            _ => String::new(),
        };
        let length = if kind == lower::EXPECT_LENGTH {
            "length: "
        } else {
            ""
        };
        let message = format!(
            "{place}{length}expected {}, got {}",
            found.expected, found.actual
        );
        difference = Some(found);
        Err(message)
    };
    let env = Env {
        out: output,
        err: None,
        input: None,
        files: None,
        writer: None,
        programs: None,
        host: &mut expect,
        fuel: Some(limit),
        stop: None,
        heap_limit: interp::DEFAULT_HEAP_LIMIT,
    };
    let entry = program.function(module, function).expect("listed above");
    let whole = |message: String| Problem {
        module: None,
        span: None,
        message,
        difference: None,
    };
    let run = interp::trace(program, entry, Vec::new(), env, watch);
    match run.returned {
        Ok(_) if checks == 0 => Err(whole("it finished without reaching an `expect`".into())),
        Ok(_) => {
            let left = run.fuel.expect("the test has a limit");
            Ok((limit - left, run.ran))
        }
        Err((_, Trap::OutOfFuel)) => Err(whole(format!("stopped after {limit} steps"))),
        Err((_, Trap::Cancelled)) => unreachable!("tests have no stop flag"),
        Err((_, Trap::Output(_))) => unreachable!("output is kept in memory"),
        Err((module, Trap::Panic { message, span })) => Err(Problem {
            module: Some(module),
            span: Some(span),
            message: format!("panic: {message}"),
            difference: None,
        }),
        Err((module, Trap::Host { message, span, .. })) => Err(Problem {
            module: Some(module),
            span: Some(span),
            message,
            difference,
        }),
    }
}

/// A value as it would stand in Sugu source.
pub(crate) fn written(value: &Value) -> String {
    match value {
        Value::Int(n) => n.to_string(),
        Value::Float(n) => crate::float::text(n.get()),
        Value::Bool(b) => b.to_string(),
        Value::Str(text) => {
            let mut out = String::from("\"");
            for c in text.chars() {
                match c {
                    '\n' => out.push_str("\\n"),
                    '\r' => out.push_str("\\r"),
                    '\t' => out.push_str("\\t"),
                    '"' | '\\' => out.extend(['\\', c]),
                    c => out.push(c),
                }
            }
            out + "\""
        }
        Value::Moved
        | Value::Array(_)
        | Value::Map(_)
        | Value::Held(_)
        | Value::Struct(_)
        | Value::Variant { .. }
        | Value::Ref(_) => {
            unreachable!("structs are compared field by field, and borrows never get here")
        }
    }
}

/// Keeps the start of what a test prints.
#[derive(Default)]
struct Output {
    kept: Vec<u8>,
    dropped: u64,
}

impl Output {
    fn text(&self) -> String {
        let mut text = String::from_utf8_lossy(&self.kept).into_owned();
        if self.dropped > 0 {
            let _ = write!(text, "\n... and {} more bytes\n", self.dropped);
        }
        text
    }
}

impl io::Write for Output {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let room = OUTPUT_LIMIT - self.kept.len();
        let kept = bytes.len().min(room);
        self.kept.extend_from_slice(&bytes[..kept]);
        self.dropped += (bytes.len() - kept) as u64;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
