//! Finds out what tests don't notice, by planting one small fault at a time and
//! running the tests that reach it.
//!
//! A fault is another token, a condition that is always true or false, or a
//! statement left out, so every report is an edit that the reader can try. Some change nothing anyone could see, which is why the result
//! is a list to look at and never a verdict on the tests.

use crate::gather::Gather;
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use crate::diag::Span;
use crate::interp::Executable;
use crate::lexer::{self, Piece, Tok};
use crate::package::{self, Error, Parts};
use crate::testing::{self, Failure, Name, Passed, STEPS};
use crate::{library, lower, parser};

/// More than anyone reads, and a minute of work at the very most.
const LIMIT: usize = 20_000;

/// A test under a fault may take this many times its usual steps.
const PATIENCE: u64 = 10;

pub struct Fault {
    pub module: String,
    pub span: Span,
    /// The text in the source, and what it was replaced by. Empty when it was
    /// taken out.
    pub was: String,
    pub now: String,
    function: String,
    /// The characters of the source it replaces.
    start: usize,
    end: usize,
}

pub struct Unreached {
    pub module: String,
    pub function: String,
    pub span: Span,
}

pub enum Outcome {
    /// Nothing was planted, because some tests fail already.
    Failing {
        passed: usize,
        failures: Vec<Failure>,
    },
    Done(Report),
}

pub struct Report {
    /// Faults that compiled and were tried.
    pub planted: usize,
    /// Faults that no test noticed, in the order of the source.
    pub unnoticed: Vec<Fault>,
    /// Functions no test calls, also not through others. Nothing was planted in
    /// them.
    pub unreached: Vec<Unreached>,
    /// Faults not tried because there were too many.
    pub left_out: usize,
}

pub fn find(path: &Path, library: Option<&package::Hosts>) -> Result<Outcome, Error> {
    let Parts { program, .. } = package::parts(path, library)?;
    let mut functions = Vec::new();
    for (name, module) in &program.modules {
        if library::owns(name) {
            continue;
        }
        for (function, code) in &module.functions {
            // Whoever runs a program sees what its `main` prints. In a library, `main` is a
            // function like any other.
            let entry = library.is_none() && **function == *"main";
            let written = lower::test_in(function).is_none() && !lower::built_in(function);
            if written && !entry {
                functions.push((name.to_string(), function.to_string(), code.origin));
            }
        }
    }
    let program = Executable::link(program);
    let (passed, failures) = testing::passes(&program, true);
    if !failures.is_empty() {
        return Ok(Outcome::Failing {
            passed: passed.len(),
            failures,
        });
    }

    // What ran, and not what could run: a call in a branch that no test takes
    // tests nothing.
    let mut tests: Tests = BTreeMap::new();
    for Passed { test, steps, ran } in passed {
        let own = |(module, name): Name| (module.to_string(), name.to_string());
        let test = own(test);
        for function in program.named(&ran) {
            let tests = tests.entry(own(function)).or_default();
            tests.push((test.clone(), steps));
        }
    }

    let mut sources = BTreeMap::new();
    let mut faults = Vec::new();
    let mut unreached = Vec::new();
    for (module, function, span) in functions {
        if !tests.contains_key(&(module.clone(), function.clone())) {
            unreached.push(Unreached {
                module,
                function,
                span,
            });
            continue;
        }
        if !sources.contains_key(&module) {
            sources.insert(module.clone(), package::source(path, &module)?);
        }
        let source = &sources[&module];
        let chars: Vec<char> = source.chars().collect();
        let pieces = lexer::pieces(source);
        faults.extend(possible(&module, &function, span, &pieces, &chars));
    }
    let place = |span: &Span| (span.line, span.col);
    crate::gather::sort_by(&mut faults, &|a, b| {
        (&a.module, place(&a.span)).cmp(&(&b.module, place(&b.span)))
    });
    let left_out = faults.len().saturating_sub(LIMIT);
    faults.truncate(LIMIT);

    let next = AtomicUsize::new(0);
    // For each fault that compiles, whether a test noticed it.
    let results = Mutex::new(BTreeMap::new());
    let work = || -> Result<(), Error> {
        // Every worker has a program of its own to break.
        let parts = package::parts(path, library)?;
        let mut bench = Bench::new(parts, &sources, &tests);
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(fault) = faults.get(index) else {
                return Ok(());
            };
            if let Some(noticed) = bench.notices(fault) {
                results
                    .lock()
                    .expect("no worker panics")
                    .insert(index, noticed);
            }
        }
    };
    let workers = thread::available_parallelism().map_or(1, usize::from);
    thread::scope(|scope| {
        let start = |_| {
            // Room for the recursive passes, as in `main`.
            let builder = thread::Builder::new().stack_size(64 << 20);
            builder.spawn_scoped(scope, work).expect("start a worker")
        };
        let workers: Vec<_> = (0..workers.min(faults.len())).map(start).collect();
        let finished = workers
            .into_iter()
            .map(|w| w.join().expect("no worker panics"));
        // `Error` holds shared strings, but every worker is done with them.
        finished.collect::<Result<(), Error>>()
    })?;

    let results = results.into_inner().expect("no worker panics");
    let mut unnoticed = Vec::new();
    for (index, fault) in faults.into_iter().enumerate() {
        if results.get(&index) == Some(&false) {
            unnoticed.push(fault);
        }
    }
    Ok(Outcome::Done(Report {
        planted: results.len(),
        unnoticed,
        unreached,
        left_out,
    }))
}

/// Every fault that fits in the body of one function.
fn possible(
    module: &str,
    function: &str,
    name: Span,
    pieces: &[Piece],
    source: &[char],
) -> Vec<Fault> {
    let code: Vec<(&Tok, &Piece)> = pieces
        .iter()
        .filter_map(|piece| Some((piece.tok.as_ref()?, piece)))
        .skip_while(|(_, piece)| (piece.line, piece.col) != (name.line, name.col))
        .collect();
    // The braces of `needs {Input}` come before those of the body, unless `needs` is the
    // name of the result's type.
    let brace = |from: usize| {
        let mut rest = code.iter().enumerate().skip(from);
        rest.find(|(_, (tok, _))| **tok == Tok::LBrace)
            .map(|(at, _)| at)
    };
    let body = brace(0).and_then(|first| {
        let before = |back: usize| Some(code.get(first.checked_sub(back)?)?.0);
        let services = matches!(before(1), Some(Tok::Ident(word)) if word == "needs")
            && !matches!(before(2), Some(Tok::Arrow | Tok::ColonColon));
        if services {
            brace(first + 1)
        } else {
            Some(first)
        }
    });
    let body = body.unwrap_or(code.len());
    let end = |piece: &Piece| piece.start + piece.text.chars().count();
    let mut faults = Vec::new();
    let mut plant = |from: &Piece, to: &Piece, now: &str| {
        let was: String = source[from.start..end(to)].iter().collect();
        // `true` as a whole condition is planted twice, once as itself.
        let place = (from.start, end(to));
        // `if(a)` must not turn into `iffalse`, nor `return-1` into `return1`.
        let word = |c: Option<&char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_');
        let before = place.0.checked_sub(1).and_then(|at| source.get(at));
        let after = source.get(place.1);
        let next = if now.is_empty() {
            after.copied()
        } else {
            now.chars().next()
        };
        // Nor may two `/` meet and start a comment.
        let slash = |c: Option<&char>| c == Some(&'/');
        let next = next.as_ref();
        let grown = (word(before) && word(next)) || (slash(before) && slash(next));
        let space = if grown { " " } else { "" };
        let now = &format!("{space}{now}");
        let known = |fault: &Fault| (fault.start, fault.end) == place && fault.now == *now;
        if was == *now || faults.iter().rev().take(4).any(known) {
            return;
        }
        faults.push(Fault {
            module: module.into(),
            function: function.into(),
            span: Span {
                line: from.line,
                col: from.col,
            },
            was,
            now: now.clone(),
            start: from.start,
            end: end(to),
        });
    };
    let mut depth = 0;
    for (at, (tok, piece)) in code.iter().enumerate().skip(body) {
        match tok {
            Tok::LBrace => depth += 1,
            Tok::RBrace if depth == 1 => break,
            Tok::RBrace => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            continue;
        }
        let before = at.checked_sub(1).map(|before| code[before]);
        let after_operand = before.is_some_and(|(tok, before)| {
            // On a line of its own, `-n` starts a statement.
            let apart = ends_line(tok, before, piece) && !in_brackets(&code[..at]);
            lexer::ends_operand(tok) && !apart
        });
        if let Some(now) = instead(tok, after_operand) {
            plant(piece, piece, &now);
        }
        in_values(piece, &mut plant);
        // The name in `if let Some(x)` is needed in the block, so there is no fault to plant.
        let named = code.get(at + 1).is_some_and(|(next, _)| **next == Tok::Let);
        if matches!(tok, Tok::If | Tok::While) && !named {
            // No expression has braces, so the first one opens the block.
            let block = (at..code.len()).find(|at| *code[*at].0 == Tok::LBrace);
            let block = block.expect("a condition has a block");
            let (first, last) = (code[at + 1].1, code[block - 1].1);
            plant(first, last, "false");
            // An endless loop is noticed by its steps alone.
            if **tok == Tok::If {
                plant(first, last, "true");
            }
        }
        if **tok == Tok::In {
            let block = (at..code.len()).find(|at| *code[*at].0 == Tok::LBrace);
            let block = block.expect("a loop has a block");
            plant(code[at + 1].1, code[block - 1].1, "0..0");
        }
        let starts = before.is_some_and(|(tok, before)| {
            matches!(tok, Tok::LBrace)
                || (ends_line(tok, before, piece) && !in_brackets(&code[..at]))
        });
        if starts && let Some(last) = effect(&code[at..]) {
            plant(piece, last, "");
        }
    }
    faults
}

/// Plants what fits in the values of a string.
fn in_values(string: &Piece, plant: &mut dyn FnMut(&Piece, &Piece, &str)) {
    let mut after_operand = false;
    for piece in &string.inside {
        let Some(tok) = &piece.tok else { continue };
        if let Some(now) = instead(tok, after_operand) {
            plant(piece, piece, &now);
        }
        in_values(piece, plant);
        after_operand = lexer::ends_operand(tok);
    }
}

/// Whether a statement ends between two neighbors, outside brackets.
fn ends_line(tok: &Tok, piece: &Piece, next: &Piece) -> bool {
    next.line > piece.line && lexer::ends_statement(tok)
}

fn in_brackets(code: &[(&Tok, &Piece)]) -> bool {
    let count = |bracket: Tok| code.iter().filter(|(tok, _)| **tok == bracket).count();
    count(Tok::LParen) + count(Tok::LBracket) > count(Tok::RParen) + count(Tok::RBracket)
}

/// The last piece of a statement that only changes something, so a program can
/// do without it: an assignment or a call.
fn effect<'a>(code: &[(&Tok, &'a Piece)]) -> Option<&'a Piece> {
    let (Tok::Ident(_), _) = code[0] else {
        return None;
    };
    let mut depth = 0;
    for (at, (tok, piece)) in code.iter().enumerate() {
        match tok {
            Tok::LParen | Tok::LBracket => depth += 1,
            Tok::RParen | Tok::RBracket => depth -= 1,
            _ => {}
        }
        let (next_tok, next) = code.get(at + 1)?;
        if depth == 0 && (ends_line(tok, piece, next) || **next_tok == Tok::RBrace) {
            return Some(piece);
        }
    }
    None
}

/// The token to plant in place of this one.
fn instead(tok: &Tok, after_operand: bool) -> Option<String> {
    let now = match tok {
        Tok::Plus => "-",
        Tok::Minus if after_operand => "+",
        Tok::Minus | Tok::Not => "",
        Tok::Star => "+",
        Tok::Slash | Tok::Percent => "*",
        Tok::EqEq => "!=",
        Tok::NotEq => "==",
        Tok::Lt => "<=",
        Tok::Le => "<",
        Tok::Gt => ">=",
        Tok::Ge => ">",
        Tok::And => "or",
        Tok::Or => "and",
        Tok::True => "false",
        Tok::False => "true",
        Tok::Break => "continue",
        Tok::Continue => "break",
        Tok::Str(text) if !text.is_empty() => "\"\"",
        Tok::Holes(..) => "\"\"",
        Tok::Int(n) if *n >= i32::MAX as u32 => return Some((n - 1).to_string()),
        Tok::Int(n) => return Some((n + 1).to_string()),
        Tok::Float(bits) => {
            let value = f64::from_bits(*bits);
            // One more makes no difference to a very large number.
            let other = if value < 1e15 {
                value + 1.0
            } else {
                value / 2.0
            };
            return Some(crate::float::text(other));
        }
        _ => return None,
    };
    Some(now.into())
}

/// The tests that run each function, with the steps they take. Workers share it,
/// so the names are strings of its own.
type Tests = BTreeMap<(String, String), Vec<((String, String), u64)>>;

/// A program in which one function at a time is replaced by a broken one.
struct Bench<'a> {
    program: Executable,
    interfaces: lower::Interfaces,
    sources: BTreeMap<&'a str, Vec<char>>,
    tests: &'a Tests,
}

impl<'a> Bench<'a> {
    fn new(parts: Parts, sources: &'a BTreeMap<String, String>, tests: &'a Tests) -> Self {
        let chars =
            |(name, source): (&'a String, &'a String)| (name.as_str(), source.chars().collect());
        Bench {
            program: Executable::link(parts.program),
            interfaces: parts.interfaces,
            sources: sources.iter().map(chars).gather(),
            tests,
        }
    }

    /// Whether a test fails with this fault. `None` if it doesn't compile.
    fn notices(&mut self, fault: &Fault) -> Option<bool> {
        let source = &self.sources[fault.module.as_str()];
        let (before, after) = (&source[..fault.start], &source[fault.end..]);
        let mut broken: String = before.iter().collect();
        broken.push_str(&fault.now);
        broken.extend(after);
        let file = parser::parse(lexer::lex(&broken)).ok()?;
        let path: Rc<str> = fault.module.as_str().into();
        let module = lower::module(
            &path,
            &file,
            &self.interfaces,
            &self.program.hosts,
            false,
            false,
        )
        .ok()?;
        let name: Rc<str> = fault.function.as_str().into();
        let original = self.program.replace(&path, &name, module)?;
        let tests = &self.tests[&(fault.module.clone(), fault.function.clone())];
        let noticed = tests.iter().any(|((module, test), steps)| {
            let limit = (steps * PATIENCE + 1000).min(STEPS);
            testing::fails(&self.program, module, test, limit)
        });
        self.program.restore(&path, &name, original);
        Some(noticed)
    }
}
