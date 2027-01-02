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
        run: |case, _| sugu(&["run", "--interpret", &case.program]),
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
    let mut run = outcome(
        Command::new(env!("CARGO_BIN_EXE_sugu"))
            .args(args)
            .current_dir(tests_directory())
            .output()
            .unwrap(),
    );
    // Only a script has this limit, so a native program doesn't name it.
    if let Some((rest, last)) = run.stderr.trim_end().rsplit_once('\n')
        && last.starts_with("  The limit is ")
        && rest.contains("panic: out of memory\n")
    {
        run.stderr = format!("{rest}\n");
    }
    run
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
#[cfg(generator)]
fn direct_matches_every_run_and_panic() {
    let cases: Vec<_> = cases()
        .into_iter()
        .filter(|case| case.program.starts_with("run/") || case.program.starts_with("panic/"))
        .collect();
    check_all(&cases, |case| {
        let actual = sugu(&["direct", &case.program]);
        if case.accepts(&actual) {
            return Ok(());
        }
        Err(format!(
            "{}\n=== expected\n{}=== got\n{actual}",
            case.program, case.expected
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

/// The programs that JavaScript output can do so far. A new one belongs here, and one that
/// drops out is a mistake.
const JAVASCRIPT: &[&str] = &[
    "panic/add-overflow.sg",
    "panic/array-insert-negative.sg",
    "panic/array-insert-past-end.sg",
    "panic/array-loop-shrink.sg",
    "panic/array-negative-quotient.sg",
    "panic/array-remove.sg",
    "panic/array-store.sg",
    "panic/borrow-element.sg",
    "panic/borrow-part.sg",
    "panic/call-depth.sg",
    "panic/divide-by-zero.sg",
    "panic/divide-overflow.sg",
    "panic/enum-entry.sg",
    "panic/enum-index.sg",
    "panic/float-ceil.sg",
    "panic/float-digits.sg",
    "panic/float-divide.sg",
    "panic/float-floor.sg",
    "panic/float-overflow.sg",
    "panic/float-remainder.sg",
    "panic/float-root.sg",
    "panic/float-round.sg",
    "panic/float-sum.sg",
    "panic/js-status-range.sg",
    "panic/map-borrow.sg",
    "panic/multiply-overflow.sg",
    "panic/negate-overflow.sg",
    "panic/output-first.sg",
    "panic/print-arguments.sg",
    "panic/remainder-by-zero.sg",
    "panic/sort-depth.sg",
    "panic/string-byte.sg",
    "panic/string-range.sg",
    "panic/string-size.sg",
    "panic/string-slice.sg",
    "panic/subtract-overflow.sg",
    "panic/sum.sg",
    "panic/update.sg",
    "run/append.sg",
    "run/argument-order.sg",
    "run/arithmetic.sg",
    "run/array-cleanup.sg",
    "run/array-copy.sg",
    "run/array-header.sg",
    "run/array-insert.sg",
    "run/array.sg",
    "run/bare-return.sg",
    "run/bayer.sg",
    "run/borrow-element.sg",
    "run/borrow-order.sg",
    "run/borrow-part.sg",
    "run/borrow-value.sg",
    "run/break-continue.sg",
    "run/break-unreached.sg",
    "run/code-point.sg",
    "run/comparisons.sg",
    "run/decode.sg",
    "run/deepest-recursion.sg",
    "run/discard.sg",
    "run/enum-names.sg",
    "run/enums.sg",
    "run/fallback.sg",
    "run/float-names.sg",
    "run/float.sg",
    "run/for-array-fields.sg",
    "run/for-array-indices.sg",
    "run/for-array.sg",
    "run/for.sg",
    "run/forward.sg",
    "run/if-let.sg",
    "run/import-names.sg",
    "run/integer-boundaries.sg",
    "run/js-arrays.sg",
    "run/js-borrows.sg",
    "run/js-enums.sg",
    "run/js-floats.sg",
    "run/js-maps.sg",
    "run/js-moves.sg",
    "run/js-names.sg",
    "run/js-payloads.sg",
    "run/js-shared-types.sg",
    "run/js-status.sg",
    "run/js-text.sg",
    "run/json.sg",
    "run/lists.sg",
    "run/loop-results.sg",
    "run/map-pairs.sg",
    "run/map-sort.sg",
    "run/map-values.sg",
    "run/maps.sg",
    "run/move.sg",
    "run/mutable-loop.sg",
    "run/nested-structs.sg",
    "run/nothing-results.sg",
    "run/operand-order.sg",
    "run/options.sg",
    "run/paths.sg",
    "run/print.sg",
    "run/reborrow.sg",
    "run/recursive-factorial.sg",
    "run/result-assignment.sg",
    "run/result-owners.sg",
    "run/results.sg",
    "run/row.sg",
    "run/scopes.sg",
    "run/short-circuit.sg",
    "run/sort-descending.sg",
    "run/statement-ends.sg",
    "run/strings.sg",
    "run/struct.sg",
    "run/text-calls",
    "run/text-holes.sg",
    "run/text-ops.sg",
    "run/text-owners.sg",
    "run/try-else-fails.sg",
    "run/try-else.sg",
    "run/try-loop.sg",
    "run/update.sg",
    "run/variant-lists.sg",
];

/// Whether Node is here. Only a checkout on somebody's own machine may do without.
fn has_node() -> bool {
    let found = Command::new("node").arg("--version").output().is_ok();
    assert!(found || std::env::var_os("CI").is_none(), "CI needs Node");
    if !found {
        eprintln!("skipped, because Node isn't installed");
    }
    found
}

#[test]
fn javascript_gives_the_expected_result_or_names_what_it_lacks() {
    if !has_node() {
        return;
    }
    let scratch = Scratch::new("javascript");
    let mut cases = cases();
    cases.retain(|case| case.program.starts_with("run/") || case.program.starts_with("panic/"));
    for name in JAVASCRIPT {
        assert!(cases.iter().any(|case| case.program == *name), "no {name}");
    }
    check_all(&cases, |case| {
        let module = sugu(&["emit", "js", &case.program]);
        if !JAVASCRIPT.contains(&case.program.as_str()) {
            let refused = module.status == Some(COMPILE_ERROR)
                && module.stdout.is_empty()
                && module
                    .stderr
                    .ends_with(", which JavaScript output can't do yet\n");
            return match refused {
                true => Ok(()),
                false => Err(format!(
                    "{} belongs in the list, or gave\n{module}",
                    case.program
                )),
            };
        }
        let file = scratch.subdirectory(&case.program).join("program.mjs");
        fs::write(&file, &module.stdout).unwrap();
        // Node's own stack ends after about 8,000 calls, before Sugu's limit does.
        let mut node = Command::new("node");
        let actual = outcome(node.arg("--stack-size=3900").arg(&file).output().unwrap());
        if module.status == Some(0) && case.accepts(&actual) {
            return Ok(());
        }
        Err(format!(
            "{}\n=== expected\n{}=== got\n{actual}{}",
            case.program, case.expected, module.stderr
        ))
    });
}

fn check_library(scratch: &Scratch, host: &str, root: &str, check: &str) {
    let module = sugu(&["emit", "js", "--lib", "--host", host, root]);
    assert_eq!(module.status, Some(0), "{}", module.stderr);
    fs::write(scratch.0.join("app.mjs"), module.stdout).unwrap();
    let result = Command::new("node")
        .current_dir(&scratch.0)
        .args(["--input-type=module", "-e", check])
        .output()
        .unwrap();
    assert_eq!(outcome(result).to_string(), "status 0\n");
}

#[test]
fn javascript_counters_have_separate_hosts_and_recover_after_a_panic() {
    if !has_node() {
        return;
    }
    let check = r#"
        import { create } from "./app.mjs";
        import assert from "node:assert/strict";
        const shown = [];
        const a = create({view: {show: text => shown.push(text)}});
        assert.equal(a.view(0), undefined);
        class View {
            other = a;
            show(text) { this.other.view(7); shown.push(text); }
        }
        const b = create({view: new View()});
        assert.throws(() => a.update(2147483647, 1), /overflow.*\n.*main.sg/);
        assert.throws(() => a.view("0"), TypeError);
        assert.throws(() => a.view(), /takes 1 argument$/);
        b.view(b.update(0, 1));
        assert.deepEqual(shown, ["0", "7", "1"]);
    "#;
    check_library(
        &Scratch::new("counter"),
        "view=../examples/counter/view.sg",
        "../examples/counter/app",
        check,
    );
}

#[test]
fn javascript_checks_values_in_both_directions_and_preserves_host_errors() {
    if !has_node() {
        return;
    }
    let scratch = Scratch::new("callbacks");
    let root = scratch.subdirectory("app");
    let host = scratch.0.join("page.sg");
    fs::write(&host, "fn send(key: String, on: Bool, n: Float) -> String").unwrap();
    fs::write(
        root.join("main.sg"),
        r#"import host::page
export fn ask(key: String) -> String { return page#send(key, true, -0.0) }
export fn zero() -> Float { return -0.0 }
export fn times(n: Int) -> Int { return n * -5 }
"#,
    )
    .unwrap();
    let check = r#"
        import { create } from "./app.mjs";
        import assert from "node:assert/strict";
        assert.throws(() => create(), /host::page#send/);
        const failure = new RangeError("call stack");
        const app = create({page: {send(key, on, n) {
            if (key === "throw") throw failure;
            if (key === "again") return app.ask("nested");
            if (key === "bad") return false;
            assert.equal(on, true);
            assert.equal(n, 0);
            return key + "!";
        }}});
        assert.throws(() => app.ask("throw"), error => error === failure);
        assert.throws(() => app.ask("again"), /already running/);
        assert.throws(() => app.ask("bad"), TypeError);
        assert.throws(() => app.ask("\ud800"), TypeError);
        // A strict `equal` tells -0 from 0.
        assert.equal(app.zero(), 0);
        assert.equal(app.times(0), 0);
        assert.equal(app.ask("🌱"), "🌱!");
    "#;
    check_library(
        &scratch,
        &format!("page={}", host.display()),
        root.to_str().unwrap(),
        check,
    );
}

#[test]
fn javascript_copies_arrays_of_whole_numbers_in_both_directions() {
    if !has_node() {
        return;
    }
    let scratch = Scratch::new("arrays");
    let root = scratch.subdirectory("app");
    let host = scratch.0.join("page.sg");
    let interface = "fn keep(row: Array<Int>)\nfn change(row: Array<Int>) -> Array<Int>";
    fs::write(&host, interface).unwrap();
    fs::write(
        root.join("main.sg"),
        r#"import host::page
export fn double(row: Array<Int>) -> Array<Int> {
    for n in &mut row { n *= 2 }
    return move row
}
export fn total(row: Array<Int>) -> Int { return Array#sum(&row) }
export fn round(row: Array<Int>) -> Int {
    page#keep(Array#copy(&row))
    let changed = page#change(Array#copy(&row))
    return Array#sum(&changed) * 100 + Array#sum(&row)
}
"#,
    )
    .unwrap();
    let check = r#"
        import { create } from "./app.mjs";
        import assert from "node:assert/strict";
        let kept;
        const app = create({page: {
            keep(row) { kept = row; row[0] = 90; },
            change: row => Uint8Array.from(row, n => n + 1),
        }});
        const mine = [1, 2];
        const doubled = app.double(mine);
        assert.deepEqual([doubled, mine], [[2, 4], [1, 2]]);
        doubled[0] = 7;
        assert.deepEqual(app.double(mine), [2, 4]);
        assert.equal(app.round(mine), 503);
        assert.deepEqual(kept, [90, 2]);
        assert.deepEqual(app.double([]), []);
        for (const Kind of [Int8Array, Uint8Array, Uint8ClampedArray, Int16Array, Uint16Array,
            Int32Array, Uint32Array]) assert.deepEqual(app.double(Kind.of(3, 9)), [6, 18]);
        for (const bad of [new Float32Array(0), new BigInt64Array(0), new ArrayBuffer(4),
            "12", {length: 0}, null, 1])
            assert.throws(() => app.total(bad), /total expected Array<Int>$/);
        for (const [bad, index] of [[[1, , 3], 1], [["1"], 0], [[1, 2.5], 1], [[1, [2]], 1],
            [Uint32Array.of(5, 2147483648), 1]])
            assert.throws(() => app.total(bad), {name: "TypeError", message: `total expected an Int at index ${index}`});
        assert.equal(app.total([1, 2]), 3);
    "#;
    let binding = format!("page={}", host.display());
    check_library(&scratch, &binding, root.to_str().unwrap(), check);
}

#[test]
fn javascript_refuses_a_borrow_at_the_export() {
    let scratch = Scratch::new("library");
    fs::write(
        scratch.0.join("main.sg"),
        "export fn visit(n: &mut Int) { n += 1 }",
    )
    .unwrap();
    let result = sugu(&["emit", "js", "--lib", scratch.0.to_str().unwrap()]);
    assert_eq!(result.status, Some(COMPILE_ERROR));
    assert!(result.stdout.is_empty());
    for part in ["main.sg:1:", "visit", "&mut Int"] {
        assert!(result.stderr.contains(part), "{}", result.stderr);
    }
}

#[test]
fn a_library_is_checked_and_tested_without_its_page() {
    let scratch = Scratch::new("check-library");
    let root = scratch.subdirectory("app");
    let file = scratch.0.join("page.sg");
    fs::write(&file, "fn show(text: String)").unwrap();
    let write = |more: &str| {
        // `main` is an ordinary function here, also for planted faults.
        let source = "import host::page

export fn main(count: Int) -> Int {
    return count + 1
}

export fn view(count: Int) {
    page#show(String#fromInt(count))
}
";
        fs::write(root.join("main.sg"), format!("{source}{more}")).unwrap();
    };
    let binding = format!("page={}", file.display());
    let library = |command: &[&str]| {
        let args = [
            command,
            &["--lib", "--host", &binding, root.to_str().unwrap()],
        ]
        .concat();
        let mut run = sugu(&args);
        run.stdout = run.stdout.replace(root.to_str().unwrap(), "app");
        run.stderr = run.stderr.replace(root.to_str().unwrap(), "app");
        run
    };

    write("\ntest \"adds\" {\n    expect(main(2), 3)\n}\n");
    let missing = sugu(&["check", "--lib", root.to_str().unwrap()]);
    assert_eq!(missing.status, Some(COMPILE_ERROR));
    assert!(missing.stderr.contains("`--host page=FILE`"), "{missing}");
    assert_eq!(library(&["check"]).to_string(), "status 0\n");
    assert_eq!(
        library(&["test"]).to_string(),
        "status 0\n--- stdout\n1 passed, 0 failed\n"
    );
    // Planting a fault compiles the whole module again, with the call into the page.
    let faults = library(&["test", "--faults"]).to_string();
    for part in ["no test reaches `view`", "2 faults planted, 0 not noticed"] {
        assert!(faults.contains(part), "{faults}");
    }

    // A call into the page ends the test that makes it, and no other.
    write(
        "\ntest \"adds\" {\n    expect(main(2), 3)\n}
\ntest \"shows\" {\n    view(1)\n    expect(main(1), 2)\n}\n",
    );
    let run = library(&["test"]);
    assert_eq!(run.status, Some(1), "{run}");
    for part in ["1 passed, 1 failed", "app/main.sg:8:5", "`host::page#show`"] {
        assert!(run.to_string().contains(part), "{run}");
    }

    // `check` also finds what only JavaScript lacks, at the function that needs it.
    write(
        "\nexport fn ask() -> Int needs {Input} {\n    return String#len(input#line() ?? \"\")\n}\n",
    );
    let source = fs::read_to_string(root.join("main.sg")).unwrap();
    fs::write(root.join("main.sg"), format!("import std::input\n{source}")).unwrap();
    let (checked, emitted) = (library(&["check"]), library(&["emit", "js"]));
    assert_eq!(checked.status, Some(COMPILE_ERROR), "{checked}");
    assert!(
        checked.stderr.contains("JavaScript output can't do yet"),
        "{checked}"
    );
    assert_eq!(checked.to_string(), emitted.to_string());
    let json = library(&["check", "--json"]).stdout;
    assert!(json.contains("\"code\":\"unsupported-feature\""), "{json}");
}

#[test]
fn javascript_names_the_export_that_uses_a_host_type() {
    let scratch = Scratch::new("host-type");
    let root = scratch.subdirectory("package");
    let file = scratch.0.join("shape.sg");
    fs::write(&file, "enum Sort {\n    A\n    B\n}\n").unwrap();
    fs::write(
        root.join("main.sg"),
        "import host::shape\nexport fn visit(s: shape::Sort) {}",
    )
    .unwrap();
    let result = sugu(&[
        "emit",
        "js",
        "--lib",
        "--host",
        &format!("shape={}", file.display()),
        root.to_str().unwrap(),
    ]);
    assert_eq!(result.status, Some(COMPILE_ERROR), "{}", result.stderr);
    for part in ["main.sg:2:", "visit", "Sort"] {
        assert!(result.stderr.contains(part), "{}", result.stderr);
    }
}

#[test]
fn javascript_takes_arguments_and_gives_a_status_like_the_interpreter() {
    if !has_node() {
        return;
    }
    let scratch = Scratch::new("javascript-main");
    let run = |name: &str, text: &str, given: &[&str], expected: &str| {
        let source = scratch.0.join(name).with_extension("sg");
        let module = source.with_extension("mjs");
        fs::write(&source, text).unwrap();
        let source = source.to_str().unwrap();
        fs::write(&module, sugu(&["emit", "js", source]).stdout).unwrap();
        let mut node = Command::new("node");
        let actual = outcome(node.arg(&module).args(given).output().unwrap());
        let interpreted = sugu(&[&["--interpret", source], given].concat());
        assert_eq!(interpreted.to_string(), expected);
        assert_eq!(actual.to_string(), expected);
    };
    let text = "fn main(args: Array<String>) -> Result<Nothing, String> {
    print(Array#len(&args), String#join(&args, \"|\"))
    if Array#len(&args) > 2 { return Err(\"too many: \" + args[2]) }
    return Ok()
}
";
    let some = "status 0\n--- stdout\n2 a b|\u{e9}\n";
    run("some", text, &["a b", "\u{e9}"], some);
    let many = "status 1\n--- stdout\n3 a||c\n--- stderr\ntoo many: c\n";
    run("many", text, &["a", "", "c"], many);
    let none = "status 2\n--- stderr\nthis program takes no arguments\n";
    run("none", "fn main() { print(1) }", &["a"], none);
}

#[test]
fn javascript_that_runs_out_of_the_engines_stack_ends_in_a_panic() {
    if !has_node() {
        return;
    }
    let module = sugu(&["emit", "js", "run/deepest-recursion.sg"]);
    let scratch = Scratch::new("javascript-stack");
    let file = scratch.0.join("program.mjs");
    fs::write(&file, module.stdout).unwrap();
    let mut node = Command::new("node");
    let actual = outcome(node.arg("--stack-size=200").arg(&file).output().unwrap());
    let expected = "panic: out of stack space\n  at run/deepest-recursion.sg:4:9\n";
    assert_eq!((actual.status, &*actual.stderr), (Some(101), expected));
}

/// A leak changes nothing that a program prints, so the lanes above can't see one.
#[cfg(target_os = "linux")]
#[test]
fn native_programs_release_everything_they_own() {
    use std::os::unix::fs::PermissionsExt;
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("leaks-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let compiler = dir.join("cc");
    let script = "#!/bin/sh\nexec ${CHECKED_CC:-cc} \"$@\" -fsanitize=address\n";
    fs::write(&compiler, script).unwrap();
    fs::set_permissions(&compiler, fs::Permissions::from_mode(0o755)).unwrap();
    let mut finished = cases();
    // A panic ends the program without cleaning up.
    finished.retain(|case| case.expected.status == Some(0));
    check_all(&finished, |case| {
        let executable = dir.join(case.program.replace('/', "-"));
        let mut build = Command::new(env!("CARGO_BIN_EXE_sugu"));
        build
            .current_dir(tests_directory())
            .args(["build", "--no-cache", &case.program, "-o"])
            .arg(&executable)
            .env("CC", &compiler);
        if let Some(chosen) = std::env::var_os("CC") {
            build.env("CHECKED_CC", chosen);
        }
        let build = outcome(build.output().unwrap());
        if build.status != Some(0) {
            return Err(format!("{}: {build}", case.program));
        }
        let actual = outcome(Command::new(&executable).output().unwrap());
        if actual.status == Some(0) {
            return Ok(());
        }
        Err(format!("{}: {actual}", case.program))
    });
    fs::remove_dir_all(dir).unwrap();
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
