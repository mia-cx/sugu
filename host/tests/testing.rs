//! `sugu test`: what passes, what fails and why, and what tests stay out of.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("testing-{name}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        for (file, text) in files {
            fs::write(dir.join(file), text).unwrap();
        }
        Folder(dir)
    }

    fn sugu(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_sugu"))
            .args(args)
            .current_dir(&self.0)
            .env("XDG_CACHE_HOME", self.0.join(".caches"))
            .output()
            .unwrap()
    }

    /// The exit status and stdout, with nothing on stderr.
    fn stdout(&self, args: &[&str]) -> (Option<i32>, String) {
        let output = self.sugu(args);
        assert!(output.stderr.is_empty(), "{output:?}");
        (
            output.status.code(),
            String::from_utf8(output.stdout).unwrap(),
        )
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn results_compare_the_variant_before_the_payload_and_leave_the_owner_in_place() {
    let source = r#"
fn read() -> Result<Array<Int>, String> { return Ok([1, 2]) }
test "keep" {
    let r = read()
    expect(r, Ok([1, 2]))
    match move r {
        Ok(xs) => expect(xs[1], 2)
        Err(reason) => expect(reason, "unexpected")
    }
}
test "variant" { expect(read(), Err("missing")) }
test "payload" { expect(read(), Ok([1, 9])) }
"#;
    let dir = Folder::new("results", &[("a.sg", source)]);
    let (status, report) = dir.stdout(&["test", "a.sg"]);
    assert_eq!(status, Some(1), "{report}");
    for wanted in [
        "1 passed",
        "expected \"Err\", got \"Ok\"",
        "field `Ok[1]`: expected 9, got 2",
    ] {
        assert!(report.contains(wanted), "{report}");
    }
}

#[test]
fn enum_expectations_report_the_case_and_nested_payload_without_taking_it() {
    let source = r#"
move enum Batch {
    Done
    Items(Array<Int>)
}
fn make() -> Batch { return Batch#Items([2, 4]) }
test "keep" {
    let batch = make()
    expect(batch, Batch#Items([2, 4]))
    match &batch {
        Items(xs) => expect(xs[1], 4)
        Done => expect(batch, Batch#Items([2, 4]))
    }
}
test "case" { expect(make(), Batch#Done) }
test "payload" { expect(make(), Batch#Items([2, 6])) }
"#;
    let dir = Folder::new("enums", &[("a.sg", source)]);
    let (status, report) = dir.stdout(&["test", "a.sg"]);
    assert_eq!(status, Some(1), "{report}");
    for wanted in [
        "1 passed",
        "expected \"Done\", got \"Items\"",
        "field `Items[1]`: expected 6, got 4",
    ] {
        assert!(report.contains(wanted), "{report}");
    }
}

#[test]
fn empty_options_count_as_assertions_and_nested_differences_name_the_payload() {
    let source = r#"
fn choose(show: Bool) -> Option<Result<Int, String>> {
    if show { return Some(Ok(3)) }
    return None
}
test "absent" { expect(choose(false), None) }
test "presence" { expect(choose(true), None) }
test "value" { expect(choose(true), Some(Ok(4))) }
"#;
    let dir = Folder::new("options", &[("a.sg", source)]);
    let (status, report) = dir.stdout(&["test", "a.sg"]);
    assert_eq!(status, Some(1), "{report}");
    for wanted in [
        "1 passed",
        "expected \"None\", got \"Some\"",
        "field `Some.Ok`: expected 4, got 3",
    ] {
        assert!(report.contains(wanted), "{report}");
    }
}

#[test]
fn comparing_text_inside_arrays_spends_the_test_budget() {
    let source = r#"
test "repeated text" {
    let word = "a"
    for i in 0..16 { word = word + word }
    let xs = [word]
    for i in 0..10000 { expect(xs, ["LONG"]) }
}
"#
    .replace("LONG", &"a".repeat(65536));
    let dir = Folder::new("text-work", &[("a.sg", &source)]);
    let (status, report) = dir.stdout(&["test", "a.sg"]);
    assert_eq!(status, Some(1), "{report}");
    assert!(report.contains("stopped after 10000000 steps"), "{report}");
}

#[test]
fn arrays_compare_lengths_first_then_name_the_first_difference_without_consuming() {
    let dir = Folder::new(
        "arrays",
        &[(
            "a.sg",
            r#"
struct Point { x: Int }
test "keep" {
    let xs = [[1], [2, 3]]
    expect(xs, [[1], [2, 3]])
    expect(xs[1], [2, 3])
    expect(Array#len(&xs), 2)
}
test "length" {
    let xs = [3, 4, 5]
    expect(xs, [0, 0])
}
test "element" {
    let xs = [Point(x: 1), Point(x: 3)]
    expect(xs, [Point(x: 1), Point(x: 9)])
}
"#,
        )],
    );
    let (status, json) = dir.stdout(&["test", "--json", "a.sg"]);
    assert_eq!(status, Some(1));
    for wanted in [
        r#""passed":1"#,
        "length: expected 2, got 3",
        "field `[1].x`: expected 9, got 3",
    ] {
        assert!(json.contains(wanted), "{json}");
    }
}

const LIB: &str = r#"export struct Item {
    name: String
    size: Int
}
export fn make(size: Int) -> Item {
    print("made", size)
    return Item(name: "a\"b", size: size)
}
export fn div(n: Int) -> Int { return 10 / n }
test "sizes" {
    expect(make(2).size, 2)
    expect(expected: Item(size: 3, name: "a\"b"), actual: make(3))
}
"#;

const MAIN: &str = r#"import lib
fn main() { print("ran") }
test "wrong field" {
    expect(lib#make(1), lib::Item(name: "c", size: 1))
}
test "wrong number" { expect(lib#div(5), -2) }
test "panics elsewhere" { expect(lib#div(0), 1) }
test "still runs" { expect(lib#div(-5), -2) }
test "never gets there" {
    if lib#div(5) == 3 { expect(lib#div(1), 10) }
}
test "never ends" {
    while true { let x = 1 }
    expect(lib#div(1), 10)
}
"#;

#[test]
fn every_test_runs_and_each_failure_says_where_and_why() {
    let dir = Folder::new("report", &[("main.sg", MAIN), ("lib.sg", LIB)]);
    let (status, text) = dir.stdout(&["test", "."]);
    assert_eq!(status, Some(1));
    assert_eq!(
        text,
        r#"./main.sg:4:5: failed: "wrong field": field `name`: expected "c", got "a\"b"
    | made 1
./main.sg:6:23: failed: "wrong number": expected -2, got 2
./lib.sg:9:42: failed: "panics elsewhere": panic: division by zero
    the test is at ./main.sg:7:6
./main.sg:9:6: failed: "never gets there": it finished without reaching an `expect`
./main.sg:12:6: failed: "never ends": stopped after 10000000 steps
2 passed, 5 failed
"#
    );
}

#[test]
fn checking_a_move_only_owner_or_one_of_its_fields_leaves_it_available() {
    let source = r#"move struct Tile { n: Int }
move struct Frame { tile: Tile }
test "frame" {
    let a = Frame(tile: Tile(n: 4))
    expect(a, Frame(tile: Tile(n: 4)))
    expect(a.tile, Tile(n: 4))
    let b = move a
    expect(b.tile.n, 4)
}"#;
    let dir = Folder::new("move", &[("frame.sg", source)]);
    assert_eq!(
        dir.stdout(&["test", "frame.sg"]),
        (Some(0), "1 passed, 0 failed\n".into())
    );
}

#[test]
fn a_nested_difference_names_the_whole_path() {
    let source = r#"struct Point { x: Int }
struct Line { from: Point
    to: Point }
test "line" {
    let line = Line(from: Point(x: 1), to: Point(x: 2))
    expect(line, Line(from: Point(x: 1), to: Point(x: 9)))
}"#;
    let dir = Folder::new("line", &[("line.sg", source)]);
    let (status, text) = dir.stdout(&["test", "line.sg"]);
    assert_eq!(status, Some(1));
    assert!(text.contains("field `to.x`: expected 9, got 2"), "{text}");
}

#[test]
fn json_gives_tools_the_same_and_errors_too() {
    let source = "fn one() -> Int { return 1 }\ntest \"a\" { expect(one(), 1) }\ntest \"b\" { print(5)\nexpect(one(), 2) }";
    let dir = Folder::new("json", &[("good.sg", source), ("bad.sg", "test \"x\" { }")]);
    assert_eq!(
        dir.stdout(&["test", "--json", "good.sg"]),
        (
            Some(1),
            r#"{"errors":[],"passed":1,"failed":[{"test":"b","test_file":"good.sg","test_line":3,"file":"good.sg","line":4,"column":1,"message":"expected 2, got 1","expected":"2","actual":"1","output":"5\u000a"}]}
"#
            .into()
        )
    );
    let (status, text) = dir.stdout(&["test", "--json", "bad.sg"]);
    assert_eq!(status, Some(1));
    assert!(
        text.starts_with(r#"{"errors":[{"code":"useless-test","file":"bad.sg","line":1,"#),
        "{text}"
    );
    assert!(text.ends_with("],\"passed\":0,\"failed\":[]}\n"), "{text}");
}

#[test]
fn tests_are_checked_but_never_part_of_the_program() {
    let good = "fn main() { print(1) }\ntest \"t\" { expect(1 + 1, 2) }";
    let dir = Folder::new("apart", &[("main.sg", good)]);
    let c = dir.stdout(&["emit", "c", "."]);
    let build = ["build", ".", "-o", "program"];
    // First a build, whose remembered result must not vouch for the test.
    assert!(dir.sugu(&build).status.success());
    fs::write(dir.0.join("main.sg"), good.replace("2) }", "true) }")).unwrap();
    assert!(dir.sugu(&build).status.success());
    assert_eq!(dir.stdout(&["run", "."]), (Some(0), "1\n".into()));
    assert_eq!(dir.stdout(&["emit", "c", "."]), c);
    let check = dir.sugu(&["check", "."]);
    assert_eq!(check.status.code(), Some(1));
    let stderr = String::from_utf8(check.stderr).unwrap();
    assert!(stderr.contains("main.sg:2:26: error"), "{stderr}");
}

#[test]
fn test_and_only_test_is_still_a_name() {
    let source = "fn test(test: Int) -> Int { return test }\nfn main() { print(test(4)) }\ntest \"it\" { expect(test(4), 4) }";
    let dir = Folder::new("name", &[("a.sg", source)]);
    assert_eq!(dir.stdout(&["run", "a.sg"]), (Some(0), "4\n".into()));
    assert_eq!(
        dir.stdout(&["test", "a.sg"]),
        (Some(0), "1 passed, 0 failed\n".into())
    );
}

#[test]
fn a_flood_of_output_is_cut_off() {
    let source = "fn one() -> Int { return 1 }\ntest \"t\" {\nlet i = 0\nwhile i < 100000 { print(i)\ni = i + 1 }\nexpect(one(), 2) }";
    let dir = Folder::new("flood", &[("a.sg", source)]);
    let (status, text) = dir.stdout(&["test", "a.sg"]);
    assert_eq!(status, Some(1));
    assert!(text.len() < 50_000, "{}", text.len());
    assert!(text.contains("more bytes"));
}

#[test]
fn expect_keeps_the_value_a_later_borrow_changes() {
    let source = "fn bump(n: &mut Int) -> Int { n = n + 1\nreturn n }\ntest \"t\" { let n = 1\nexpect(n + bump(&mut n), 3)\nexpect(bump(&mut n), 3)\nexpect(n, 3) }";
    let dir = Folder::new("borrow", &[("a.sg", source)]);
    assert_eq!(
        dir.stdout(&["test", "a.sg"]),
        (Some(0), "1 passed, 0 failed\n".into())
    );
    fs::write(
        dir.0.join("a.sg"),
        source.replace("expect(n, 3)", "expect(&n, 3)"),
    )
    .unwrap();
    let refused = dir.sugu(&["test", "a.sg"]);
    let stderr = String::from_utf8(refused.stderr).unwrap();
    assert!(stderr.contains("pass `actual` by value"), "{stderr}");
}

#[test]
fn a_test_may_compare_many_large_structs() {
    let list =
        |item: &dyn Fn(usize) -> String, by: &str| (0..200).map(item).collect::<Vec<_>>().join(by);
    let fields = list(&|n| format!("f{n}: Int"), "\n");
    let values = list(&|n| format!("f{n}: {n}"), ", ");
    let expects = format!("expect(make(), Big({values}))\n").repeat(40);
    let source = format!(
        "struct Big {{\n{fields}\n}}\nfn make() -> Big {{ return Big({values}) }}\ntest \"t\" {{\n{expects}}}\n"
    );
    let dir = Folder::new("large", &[("a.sg", &source)]);
    assert_eq!(
        dir.stdout(&["test", "a.sg"]),
        (Some(0), "1 passed, 0 failed\n".into())
    );
}

#[test]
fn a_test_that_cannot_fit_fails_before_it_runs() {
    let list =
        |item: &dyn Fn(usize) -> String, by: &str| (0..1024).map(item).collect::<Vec<_>>().join(by);
    let fields = list(&|n| format!("f{n}: Int"), "\n");
    let values = list(&|n| format!("f{n}: 1"), ", ");
    let copies: String = (0..3000).map(|n| format!("let c{n} = b\n")).collect();
    let source = format!(
        "struct Big {{\n{fields}\n}}\nfn one() -> Int {{ return 1 }}\ntest \"t\" {{\nlet b = Big({values})\n{copies}expect(one(), 1)\n}}\n"
    );
    let dir = Folder::new("too-large", &[("a.sg", &source)]);
    let (status, text) = dir.stdout(&["test", "a.sg"]);
    assert_eq!(status, Some(1));
    assert_eq!(
        text,
        "a.sg:1028:6: failed: \"t\": panic: out of stack space\n0 passed, 1 failed\n"
    );
}

#[test]
fn a_failing_try_ends_the_test_and_shows_the_error() {
    let source = r#"
import std::files
enum Reason {
    Late
    At(Int)
}
move struct Problem {
    why: Reason
    names: Array<String>
}
fn text(ok: Bool) -> Result<String, String> {
    if ok { return Ok("b") }
    return Err("no \"b\"")
}
fn owner() -> Result<Array<Int>, Problem> { return Err(Problem(why: Reason#At(3), names: ["x"])) }
fn nothing() -> Option<Int> { return None }
test "value" {
    let xs = [1]
    expect(try text(true), "b")
    expect(xs, [1])
}
test "text" {
    let xs = [1]
    expect(xs, [1])
    expect(try text(false), "b")
}
test "owner" {
    for i in 0..1 {
        let xs = try owner()
        expect(xs, [1])
    }
}
test "none" { expect(try nothing(), 1) }
test "library" {
    let disk: Map<String, String> = Map()
    provide {FileRead = &disk} { expect(try files#read("a"), "") }
}
"#;
    let dir = Folder::new("try", &[("a.sg", source)]);
    let (status, out) = dir.stdout(&["test", "a.sg"]);
    assert_eq!(status, Some(1));
    for line in [
        r#"a.sg:25:12: failed: "text": `try` got Err("no \"b\"")"#,
        r#"a.sg:29:18: failed: "owner": `try` got Err(Problem(why: At(3), names: ["x"]))"#,
        r#"a.sg:33:22: failed: "none": `try` got None"#,
        r#"a.sg:36:41: failed: "library": `try` got Err(Missing)"#,
    ] {
        assert!(out.contains(line), "{line}\n{out}");
    }
    assert!(out.contains("1 passed, 4 failed"), "{out}");
}

#[test]
fn a_try_in_a_test_takes_no_other_result_and_shows_missed_faults() {
    let answer = |name: &str, body: &str, args: &[&str]| {
        let source = format!(
            "fn half(n: Int) -> Result<Int, String> {{\n    if n % 2 == 1 {{ return Err(\"odd\") }}\n    return Ok(n / 2)\n}}\n{body}\n"
        );
        let dir = Folder::new(name, &[("a.sg", &source)]);
        let output = dir.sugu(args);
        let text = |bytes| String::from_utf8(bytes).unwrap();
        text(output.stdout) + &text(output.stderr)
    };
    let refused = answer(
        "try-else",
        "test \"a\" { expect(try half(4) else Err(\"no\"), 2) }",
        &["test", "a.sg"],
    );
    assert!(
        refused.contains("a.sg:5:19: error: a test returns nothing. Leave `else` out"),
        "{refused}"
    );
    let main = answer(
        "try-main",
        "fn main() { print(try half(4)) }",
        &["check", "a.sg"],
    );
    assert!(
        main.contains("needs a function returning Result or Option"),
        "{main}"
    );
    let json = answer(
        "try-json",
        "test \"a\" { expect(try half(3), 1) }",
        &["test", "--json", "a.sg"],
    );
    let failed = r#""file":"a.sg","line":5,"column":19,"message":"`try` got Err(\"odd\")","expected":null,"actual":null"#;
    assert!(json.contains(failed), "{json}");
    // Only the `try` sees that `odd` numbers fail now.
    let faults = answer(
        "try-faults",
        "test \"a\" { expect(try half(4), 2)\nexpect(half(3), Err(\"odd\")) }",
        &["test", "--faults", "a.sg"],
    );
    assert!(!faults.contains("can be"), "{faults}");
}

#[test]
fn a_failing_try_shows_only_the_start_of_a_large_error() {
    let source = r#"
fn copies() -> Result<Int, Array<String>> {
    let text = "é"
    for i in 0..15 { text += text }
    let all: Array<String> = []
    for i in 0..50000 { Array#push(&mut all, text) }
    return Err(move all)
}
fn long() -> Result<Int, String> {
    let text = "é"
    for i in 0..15 { text += text }
    return Err(text)
}
test "copies" { expect(try copies(), 1) }
test "long" { expect(try long(), 1) }
"#;
    let dir = Folder::new("try-large", &[("a.sg", source)]);
    let (status, out) = dir.stdout(&["test", "a.sg"]);
    assert_eq!(status, Some(1));
    assert!(
        out.contains("0 passed, 2 failed") && out.contains("éé…"),
        "{out}"
    );
    assert!(out.len() < 3000, "{}", out.len());
}
