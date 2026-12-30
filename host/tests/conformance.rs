//! Runs every program under `tests/` in each way Sugu can run it, and compares
//! each run with the expected result written beside the program. `tests/README.md`
//! describes the files.

use std::fmt;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

const COMPILE_ERROR: i32 = 1;

/// One way to run a program. To cover another backend, add it to `LANES`.
struct Lane {
    name: &'static str,
    /// Runs the case, writing only inside the given empty directory.
    run: fn(&Case, &Path) -> Outcome,
}

const LANES: &[Lane] = &[
    Lane {
        name: "interpreter",
        run: |case, _| sugu(&["run", &case.program]),
    },
    Lane {
        name: "native",
        run: |case, scratch| {
            let executable = scratch.join("program");
            let build = sugu(&[
                "build",
                "--no-cache",
                &case.program,
                "-o",
                executable.to_str().unwrap(),
            ]);
            if build.status != Some(0) {
                return build;
            }
            outcome(Command::new(executable).output().unwrap())
        },
    },
];

/// A program and the result its author expects.
struct Case {
    /// Relative to `tests/`: a `.sg` file, or a folder holding a package.
    program: String,
    expected: Outcome,
}

/// What a caller can see of one run. `status` is `None` after a signal.
#[derive(Default)]
struct Outcome {
    status: Option<i32>,
    stdout: String,
    stderr: String,
}

/// Prints as an `.expected` file, so a report reads like the file it questions.
impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self.status {
            Some(status) => writeln!(f, "status {status}")?,
            None => writeln!(f, "killed by a signal")?,
        }
        for (name, text) in [("stdout", &self.stdout), ("stderr", &self.stderr)] {
            if !text.is_empty() {
                write!(f, "--- {name}\n{text}")?;
            }
        }
        Ok(())
    }
}

impl Case {
    fn accepts(&self, actual: &Outcome) -> bool {
        matches(&self.expected, actual, &self.program)
    }
}

/// `{program}` in the expected stderr stands for the program's path.
fn matches(expected: &Outcome, actual: &Outcome, program: &str) -> bool {
    let stderr = expected.stderr.replace("{program}", program);
    expected.status == actual.status
        && expected.stdout == actual.stdout
        && stderr.lines().count() == actual.stderr.lines().count()
        && stderr.ends_with('\n') == actual.stderr.ends_with('\n')
        && stderr
            .lines()
            .zip(actual.stderr.lines())
            .all(|(pattern, line)| line_matches(pattern, line))
}

/// `...` in a pattern stands for any text within the line.
fn line_matches(pattern: &str, line: &str) -> bool {
    let Some((start, rest)) = pattern.split_once("...") else {
        return pattern == line;
    };
    let Some(line) = line.strip_prefix(start) else {
        return false;
    };
    line.char_indices()
        .map(|(at, _)| at)
        .chain([line.len()])
        .any(|at| line_matches(rest, &line[at..]))
}

fn tests_directory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests")
}

fn sugu(args: &[&str]) -> Outcome {
    outcome(
        Command::new(env!("CARGO_BIN_EXE_sugu"))
            .args(args)
            .current_dir(tests_directory())
            .output()
            .unwrap(),
    )
}

fn outcome(output: Output) -> Outcome {
    Outcome {
        status: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

/// Finds every program. A program without an expected result, or the reverse,
/// fails the suite, so no test can be skipped by accident.
fn cases() -> Vec<Case> {
    let mut cases = Vec::new();
    collect(&tests_directory(), "", &mut cases);
    assert!(!cases.is_empty(), "no programs under tests/");
    cases.sort_by(|a, b| a.program.cmp(&b.program));
    cases
}

fn collect(directory: &Path, prefix: &str, cases: &mut Vec<Case>) {
    for entry in fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap();
        let program = format!("{prefix}{name}");
        let expected = path.with_extension("expected");
        if path.is_dir() && !expected.exists() {
            collect(&path, &format!("{program}/"), cases);
        } else if path.is_dir() || name.ends_with(".sg") {
            let text = fs::read_to_string(&expected)
                .unwrap_or_else(|error| panic!("{}: {error}", expected.display()));
            let expected = parse_expected(&text)
                .unwrap_or_else(|problem| panic!("{}: {problem}", expected.display()));
            cases.push(Case { program, expected });
        } else if name.ends_with(".expected") {
            let source = path.with_extension("sg");
            let package = path.with_extension("");
            assert!(
                source.is_file() != package.is_dir(),
                "{program} needs one program beside it: a .sg file or a folder"
            );
        }
    }
}

/// Reads `status N`, then the exact text of each section. A section left out is
/// expected to be empty.
fn parse_expected(text: &str) -> Result<Outcome, String> {
    let mut lines = text.split_inclusive('\n');
    let status = lines
        .next()
        .and_then(|line| line.trim_end().strip_prefix("status "))
        .and_then(|status| status.parse().ok())
        .ok_or("the first line must be `status N`")?;
    let mut expected = Outcome {
        status: Some(status),
        ..Outcome::default()
    };
    let mut section = None;
    for line in lines {
        match line.trim_end() {
            "--- stdout" => section = Some(&mut expected.stdout),
            "--- stderr" => section = Some(&mut expected.stderr),
            _ => section
                .as_mut()
                .ok_or("text before the first section")?
                .push_str(line),
        }
    }
    Ok(expected)
}

/// A directory for one test's files, removed afterwards.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let directory = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("conformance-{}-{name}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        Self(directory)
    }

    fn subdirectory(&self, name: &str) -> PathBuf {
        let directory = self.0.join(name.replace('/', "-"));
        fs::create_dir(&directory).unwrap();
        directory
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // A failed cleanup must not hide the test's own failure.
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Runs `check` on every item across all processors and fails once, listing
/// every problem in the items' order.
fn check_all<T: Sync>(items: &[T], check: impl Fn(&T) -> Result<(), String> + Sync) {
    let next = AtomicUsize::new(0);
    let problems = Mutex::new(Vec::new());
    let workers = thread::available_parallelism().map_or(1, usize::from);
    thread::scope(|scope| {
        for _ in 0..workers.min(items.len()) {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = items.get(index) else { break };
                    if let Err(problem) = check(item) {
                        problems.lock().unwrap().push((index, problem));
                    }
                }
            });
        }
    });
    let mut problems = problems.into_inner().unwrap();
    problems.sort();
    let report: Vec<String> = problems.into_iter().map(|(_, problem)| problem).collect();
    assert!(
        report.is_empty(),
        "{} of {} failed\n\n{}",
        report.len(),
        items.len(),
        report.join("\n")
    );
}

#[test]
#[cfg(feature = "direct")]
fn direct_matches_the_written_scalar_results() {
    // Keep this list explicit until the generator can run the entire suite.
    // A refusal, a missing case or a missing answer must fail the job.
    let programs = [
        "run/argument-order.sg",
        "run/arithmetic.sg",
        "run/array-cleanup.sg",
        "run/array-copy.sg",
        "run/array.sg",
        "run/bare-return.sg",
        "run/bayer.sg",
        "run/borrow-element.sg",
        "run/borrow-order.sg",
        "run/break-continue.sg",
        "run/break-unreached.sg",
        "run/comparisons.sg",
        "run/deepest-recursion.sg",
        "run/enums.sg",
        "run/for-array-fields.sg",
        "run/for-array-indices.sg",
        "run/for-array.sg",
        "run/for.sg",
        "run/import-names.sg",
        "run/integer-boundaries.sg",
        "run/map-values.sg",
        "run/maps.sg",
        "run/move.sg",
        "run/mutable-loop.sg",
        "run/nested-structs.sg",
        "run/nothing-results.sg",
        "run/operand-order.sg",
        "run/options.sg",
        "run/print.sg",
        "run/reborrow.sg",
        "run/recursive-factorial.sg",
        "run/result-assignment.sg",
        "run/result-owners.sg",
        "run/results.sg",
        "run/row.sg",
        "run/scopes.sg",
        "run/short-circuit.sg",
        "run/statement-ends.sg",
        "run/strings.sg",
        "run/struct.sg",
        "run/text-calls",
        "run/text-ops.sg",
        "run/text-owners.sg",
        "run/variant-lists.sg",
        "panic/add-overflow.sg",
        "panic/array-remove.sg",
        "panic/array-store.sg",
        "panic/borrow-element.sg",
        "panic/call-depth.sg",
        "panic/divide-by-zero.sg",
        "panic/divide-overflow.sg",
        "panic/enum-entry.sg",
        "panic/enum-index.sg",
        "panic/map-borrow.sg",
        "panic/multiply-overflow.sg",
        "panic/negate-overflow.sg",
        "panic/output-first.sg",
        "panic/print-arguments.sg",
        "panic/remainder-by-zero.sg",
        "panic/string-byte.sg",
        "panic/string-range.sg",
        "panic/string-size.sg",
        "panic/string-slice.sg",
        "panic/subtract-overflow.sg",
    ];
    let cases = cases();
    check_all(&programs, |program| {
        let case = cases
            .iter()
            .find(|case| case.program == *program)
            .ok_or_else(|| format!("missing direct case {program}"))?;
        let actual = sugu(&["direct", program]);
        if case.accepts(&actual) {
            return Ok(());
        }
        Err(format!(
            "{program}\n=== expected\n{}=== got\n{actual}",
            case.expected
        ))
    });
}

#[test]
fn every_program_gives_its_expected_result_in_every_lane() {
    // Proves a program behaves as documented however it is run.
    let scratch = Scratch::new("lanes");
    let cases = cases();
    let runs: Vec<(&Lane, &Case)> = LANES
        .iter()
        .flat_map(|lane| cases.iter().map(move |case| (lane, case)))
        .collect();
    check_all(&runs, |(lane, case)| {
        let directory = scratch.subdirectory(&format!("{}-{}", lane.name, case.program));
        let actual = (lane.run)(case, &directory);
        if case.accepts(&actual) {
            return Ok(());
        }
        Err(format!(
            "{} ({})\n=== expected\n{}=== got\n{actual}",
            case.program, lane.name, case.expected
        ))
    });
}

#[test]
fn check_reports_compile_errors_and_nothing_else() {
    // Proves `sugu check` answers for a program without running it.
    check_all(&cases(), |case| {
        let silent = Outcome {
            status: Some(0),
            ..Outcome::default()
        };
        let expected = match case.expected.status {
            Some(COMPILE_ERROR) => &case.expected,
            _ => &silent,
        };
        let actual = sugu(&["check", &case.program]);
        if matches(expected, &actual, &case.program) {
            return Ok(());
        }
        Err(format!(
            "{} (check)\n=== expected\n{expected}=== got\n{actual}",
            case.program
        ))
    });
}

/// A mistake planted in the generated C, and the program that must notice it.
struct Mutant {
    mistake: &'static str,
    original: &'static str,
    replacement: &'static str,
    noticed_by: &'static str,
}

const MUTANTS: &[Mutant] = &[
    Mutant {
        mistake: "addition wraps",
        original: "__builtin_add_overflow(a, b, &r)",
        replacement: "(__builtin_add_overflow(a, b, &r), 0)",
        noticed_by: "panic/add-overflow.sg",
    },
    Mutant {
        mistake: "subtraction wraps",
        original: "__builtin_sub_overflow(a, b, &r)",
        replacement: "(__builtin_sub_overflow(a, b, &r), 0)",
        noticed_by: "panic/subtract-overflow.sg",
    },
    Mutant {
        mistake: "multiplication wraps",
        original: "__builtin_mul_overflow(a, b, &r)",
        replacement: "(__builtin_mul_overflow(a, b, &r), 0)",
        noticed_by: "panic/multiply-overflow.sg",
    },
    Mutant {
        mistake: "division rounds down",
        original: "return a / b;",
        replacement: "return a / b - (a % b != 0 && (a < 0) != (b < 0));",
        noticed_by: "run/arithmetic.sg",
    },
    Mutant {
        mistake: "the smallest Int has a remainder",
        original: "if (b == -1) return 0;",
        replacement: "if (b == -1) return a;",
        noticed_by: "run/integer-boundaries.sg",
    },
    Mutant {
        mistake: "`<` includes equal values",
        original: " < ",
        replacement: " <= ",
        noticed_by: "run/comparisons.sg",
    },
    Mutant {
        mistake: "one call too few is allowed",
        original: ">= 10000u",
        replacement: ">= 9999u",
        noticed_by: "run/deepest-recursion.sg",
    },
    Mutant {
        mistake: "one call too many is allowed",
        original: ">= 10000u",
        replacement: ">= 10001u",
        noticed_by: "panic/call-depth.sg",
    },
    Mutant {
        mistake: "a panic reports success",
        original: "exit(101)",
        replacement: "exit(0)",
        noticed_by: "panic/divide-by-zero.sg",
    },
    Mutant {
        mistake: "a panic loses earlier output",
        original: "fflush(stdout);",
        replacement: "_Exit(101);",
        noticed_by: "panic/output-first.sg",
    },
    Mutant {
        mistake: "strings lose their last byte",
        original: "value.len, to",
        replacement: "value.len - (value.len > 0), to",
        noticed_by: "run/strings.sg",
    },
];

#[test]
fn the_suite_notices_a_broken_compiler() {
    // Proves the comparison above can fail. Each mistake is planted in the C that
    // Sugu generates, after a check that the same program passes without it.
    let scratch = Scratch::new("mutants");
    let cases = cases();
    check_all(MUTANTS, |mutant| {
        let Mutant {
            mistake,
            original,
            replacement,
            noticed_by,
        } = mutant;
        let case = cases
            .iter()
            .find(|case| case.program == *noticed_by)
            .ok_or(format!("{mistake}: there is no {noticed_by}"))?;
        let emitted = sugu(&["emit", "c", noticed_by]).stdout;
        if !emitted.contains(original) {
            return Err(format!(
                "{mistake}: the generated C no longer contains `{original}`; update this mutant"
            ));
        }
        let directory = scratch.subdirectory(mistake);
        if !case.accepts(&compile_and_run(&emitted, &directory.join("original"))) {
            return Err(format!("{mistake}: {noticed_by} fails before the change"));
        }
        let broken = emitted.replace(original, replacement);
        if case.accepts(&compile_and_run(&broken, &directory.join("broken"))) {
            return Err(format!("{mistake}: {noticed_by} still passes"));
        }
        Ok(())
    });
}

/// Panics when the C does not compile, which must not count as a noticed mistake.
fn compile_and_run(c: &str, executable: &Path) -> Outcome {
    let mut compiler = Command::new(std::env::var_os("CC").unwrap_or_else(|| "cc".into()))
        .args(["-std=c11", "-x", "c", "-", "-o"])
        .arg(executable)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    // The pipe closes at the end of this statement, which ends the C source.
    compiler
        .stdin
        .take()
        .unwrap()
        .write_all(c.as_bytes())
        .unwrap();
    assert!(compiler.wait().unwrap().success(), "the C must compile");
    outcome(Command::new(executable).output().unwrap())
}
