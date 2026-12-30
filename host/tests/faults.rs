//! `sugu test --faults`: which faults it plants, and which ones it reports.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("faults-{name}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        for (file, text) in files {
            fs::write(dir.join(file), text).unwrap();
        }
        Folder(dir)
    }

    /// The exit status and stdout, with nothing on stderr.
    fn test(&self, args: &[&str]) -> (Option<i32>, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_sugu"))
            .arg("test")
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap();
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

const CLAMP: &str = "\
fn clamp(n: Int, low: Int, high: Int) -> Int {
    if n < low {
        return low // é
    }
    if n > high {
        return high
    }
    return n
}

fn lonely() -> Int {
    return 1 + 1
}

test \"clamp\" {
    expect(clamp(5, 0, 9), 5)
    expect(clamp(-5, 0, 9), 0)
}
";

#[test]
fn a_branch_without_a_test_and_a_function_without_one_are_reported() {
    let dir = Folder::new("weak", &[("a.sg", CLAMP)]);
    let (status, text) = dir.test(&["--faults", "a.sg"]);
    assert_eq!(status, Some(1));
    // With `<=`, clamping gives the same answer for every number, so no test
    // could notice. The one for `false` is the test that is missing.
    assert_eq!(
        text,
        "\
a.sg:11:4: no test reaches `lonely`
a.sg:2:10: `<` can be `<=` and no test fails
a.sg:5:8: `n > high` can be `false` and no test fails
a.sg:5:10: `>` can be `>=` and no test fails
6 faults planted, 3 not noticed
"
    );
    let better = CLAMP.replace(
        "test \"clamp\" {",
        "test \"clamp\" {\n    expect(clamp(50, 0, 9), 9)",
    );
    fs::write(dir.0.join("a.sg"), better).unwrap();
    let (_, text) = dir.test(&["--faults", "a.sg"]);
    assert!(!text.contains("`false`"), "{text}");
}

#[test]
fn faults_are_planted_in_the_values_of_a_string() {
    let source = r#"fn show(n: Int, m: Int) -> String {
    return "\(n + 1)\(-m) \("<\(m * 2)>")"
}
test "only one of the values is looked at" {
    let shown = show(2, 5)
    expect(String#slice(shown, 0, 1), "3")
    expect(String#len(shown), 8)
}
"#;
    let dir = Folder::new("values", &[("a.sg", source)]);
    let (status, text) = dir.test(&["--faults", "a.sg"]);
    assert_eq!(status, Some(1), "{text}");
    // Two of the values have another length after every other fault.
    let only = "a.sg:2:37: `2` can be `3` and no test fails\n7 faults planted, 1 not noticed\n";
    assert_eq!(text, only);
}

#[test]
fn each_kind_of_fault_is_planted_across_modules_and_noticed() {
    let lib = r#"export struct P { n: Int }
export fn count(p: &mut P, by: Int) {
    let i = 0
    while i < by {
        i = i + 1
        p.n = p.n + 2
    }
}
export fn name(n: Int) -> String {
    if not (n == -1) and n != 4 or n == 9 { return "a" }
    return "b"
}
"#;
    let main = r#"import lib
fn main() { print("not tested, and nothing to report") }
fn total(n: Int) -> Int {
    let p = lib::P(n: 10)
    lib#count(by: n, &mut p)
    return p.n * 3 / 2 % 7 - 1
}
test "total" {
    expect(total(0), 0)
    expect(total(1), 3)
    expect(total(3), 2)
}
test "name" {
    expect(lib#name(-1), "b")
    expect(lib#name(0), "a")
    expect(lib#name(1), "a")
    expect(lib#name(4), "b")
    expect(lib#name(5), "a")
    expect(lib#name(9), "a")
}
"#;
    let main = main.replace("lib#count(by: n, &mut p)", "lib#count(&mut p, by: n)");
    let dir = Folder::new("kinds", &[("main.sg", &main), ("lib.sg", lib)]);
    let (status, text) = dir.test(&["--faults", "--json", "."]);
    assert!(text.starts_with(r#"{"errors":[],"planted":"#), "{text}");
    assert!(text.contains(r#""left_out":0"#), "{text}");
    // `n == 9` is already covered by `n != 4`, so it makes no difference.
    let lines: Vec<_> = text.lines().collect();
    let only_the_last_part = lines.iter().all(|line| {
        line.contains(r#""line":10,"column":3"#) || line.contains(r#""line":10,"column":4"#)
    });
    assert_eq!(status, Some(1), "{text}");
    assert!(only_the_last_part, "{text}");
}

#[test]
fn nothing_is_planted_while_a_test_fails_or_the_code_is_wrong() {
    let dir = Folder::new(
        "failing",
        &[(
            "a.sg",
            &(CLAMP.replace("9), 5)", "9), 6)") + "test \"fine\" { expect(lonely(), 2) }"),
        )],
    );
    let (status, text) = dir.test(&["--faults", "a.sg"]);
    assert_eq!(status, Some(1));
    assert_eq!(
        text,
        "a.sg:16:5: failed: \"clamp\": expected 6, got 5\n1 passed, 1 failed\n"
    );
    let (_, usual) = dir.test(&["--json", "a.sg"]);
    assert_eq!(dir.test(&["--faults", "--json", "a.sg"]).1, usual);
    fs::write(dir.0.join("a.sg"), "fn f() { missing() }").unwrap();
    let (status, text) = dir.test(&["--faults", "--json", "a.sg"]);
    assert_eq!(status, Some(1));
    assert!(
        text.starts_with(r#"{"errors":[{"code":"unknown-function""#),
        "{text}"
    );
}

#[test]
fn a_strong_test_leaves_nothing_to_report() {
    let source = "fn sum(n: Int) -> Int {\nlet i = 0\nlet total = 0\nwhile i < n {\ni = i + 1\ntotal = total + i\n}\nreturn total\n}\ntest \"sum\" {\nexpect(sum(4), 10)\n}";
    let dir = Folder::new("strong", &[("a.sg", source)]);
    // Leaving out `i = i + 1` never ends, and is stopped.
    assert_eq!(
        dir.test(&["--faults", "a.sg"]),
        (Some(0), "9 faults planted, 0 not noticed\n".into())
    );
}

#[test]
fn spacing_and_literal_conditions_change_nothing_about_the_faults() {
    let source = "fn f(ok: Bool) -> Int {\nif(ok) { return-1 }\nreturn 0\n}\nfn g() -> Int {\nif true { return 5 }\nreturn 6\n}\ntest \"f\" {\nlet a = f(true)\nexpect(a == a, true)\nlet b = g()\nexpect(b == b, true)\n}";
    let dir = Folder::new("spacing", &[("a.sg", source)]);
    // Nothing is noticed here, so every fault is listed.
    let (_, tight) = dir.test(&["--faults", "a.sg"]);
    let changes: Vec<_> = tight
        .lines()
        .filter_map(|line| line.split_once(": `"))
        .map(|(_, change)| change.trim_end_matches(" and no test fails"))
        .collect();
    assert_eq!(
        changes,
        [
            "(ok)` can be `false`",
            "(ok)` can be `true`",
            "-` can be left out",
            "1` can be `2`",
            "0` can be `1`",
            "true` can be `false`",
            "5` can be `6`",
            "6` can be `7`",
        ]
    );
}

#[test]
fn a_call_that_no_test_makes_does_not_count() {
    let source = "fn helper() {}\nfn f(n: Int) -> Int {\nif n == 0 { helper() }\nreturn n\n}\ntest \"f\" { expect(f(1), 1) }";
    let dir = Folder::new("skipped", &[("a.sg", source)]);
    let (status, text) = dir.test(&["--faults", "a.sg"]);
    assert_eq!(status, Some(1));
    assert!(
        text.starts_with("a.sg:1:4: no test reaches `helper`\n"),
        "{text}"
    );
}

#[test]
fn json_gives_the_exact_edit() {
    let source = "fn f(ok: Bool) -> Int {\nif(ok) { return-1 }\nreturn 0\n}\ntest \"f\" {\nlet a = f(true)\nexpect(a == a, true)\n}";
    let dir = Folder::new("exact", &[("a.sg", source)]);
    let (_, text) = dir.test(&["--faults", "--json", "a.sg"]);
    assert!(text.contains(r#""was":"(ok)","now":" false""#), "{text}");
    assert!(text.contains(r#""was":"-","now":" ""#), "{text}");
}

#[test]
fn leaving_out_a_sign_never_starts_a_comment() {
    let source = "fn f(n: Int) -> Int {\nreturn (n/-// by\n-2)\n}\ntest \"f\" { expect(f(4), 2) }";
    let dir = Folder::new("slash", &[("a.sg", source)]);
    // Without either sign, 4 divided by 2 or by -2 is no longer what it was.
    let (_, text) = dir.test(&["--faults", "a.sg"]);
    assert!(!text.contains("can be left out"), "{text}");
}

#[test]
fn a_loop_that_never_runs_is_a_fault() {
    let source = "fn sum(n: Int) -> Int {\nlet total = 0\nfor i in 0..n {\ntotal = total + i\n}\nreturn total\n}\ntest \"sum\" {\nexpect(sum(1), 0)\n}";
    let dir = Folder::new("loop", &[("a.sg", source)]);
    let (_, text) = dir.test(&["--faults", "a.sg"]);
    let missed = "a.sg:3:10: `0..n` can be `0..0` and no test fails\n";
    assert!(text.contains(missed), "{text}");
}

#[test]
fn services_in_the_signature_do_not_hide_the_body() {
    let source = r#"import std::input
fn long(limit: Int) -> Bool needs {Input} {
    match input#line() {
        Some(line) => return String#len(line) > limit
        None => return false
    }
}
struct needs { x: Int }
fn other(x: Int) -> needs { return needs(x: x + 1) }
fn main() {}
test "long" {
    provide {Input = "abc\n"} { expect(long(1), true) }
    expect(other(1).x, 2)
}
"#;
    let dir = Folder::new("services", &[("a.sg", source)]);
    let (_, text) = dir.test(&["--faults", "a.sg"]);
    // The test never compares equal lengths, and never reaches the end of the input.
    assert!(text.contains("a.sg:4:47: `>` can be `>=`"), "{text}");
    assert!(!text.contains("a.sg:9:"), "{text}");
}

#[test]
fn a_call_left_out_changes_nothing_about_the_other_list_functions() {
    // Another operator on a line also moves what stands behind it.
    let source = "\
fn total(xs: &mut Array<Int>) -> Int {
    Array#sort(&mut xs)
    return Array#sum(&xs) + xs[0]
}

test \"adds the smallest again\" {
    let xs = [3, 1, 2]
    expect(total(&mut xs), 7)
}

fn less(xs: &Array<Int>) -> Bool {
    return 6 < Array#sum(&xs) or Array#contains(&xs, 9)
}

test \"says whether it is more than six\" {
    let xs = [3, 1, 2]
    expect(less(&xs), false)
    let more = [3, 4]
    expect(less(&more), true)
    let nine = [9, -9]
    expect(less(&nine), true)
}
";
    let dir = Folder::new("lists", &[("a.sg", source)]);
    let (status, text) = dir.test(&["--faults", "a.sg"]);
    assert_eq!(status, Some(0), "{text}");
    assert!(text.ends_with(" planted, 0 not noticed\n"), "{text}");
}
