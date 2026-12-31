//! The interpreter and the direct backend must agree on output and panic locations.

#![cfg(generator)]

use std::fs;
use std::path::Path;
use std::process::Command;

/// The budget that these programs are made for.
const MEMORY: [&str; 2] = ["--memory", "64"];
const MORE: &str = "  The limit is 64 MiB. `--memory MIB` before the path sets another\n";

#[test]
fn cached_modules_follow_edits_to_their_callers_and_recover_from_damage() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("edits-{}", std::process::id()));
    let package = root.join("package");
    fs::create_dir_all(&package).unwrap();
    fs::write(
        package.join("words.sg"),
        r#"
export fn first() -> String { return "one" }
export fn second() -> String { return "two" }
"#,
    )
    .unwrap();
    let run = |function: &str, expected: &[u8]| {
        fs::write(
            package.join("main.sg"),
            format!("import words\nfn main() {{ print(words#{function}()) }}"),
        )
        .unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_sugu"))
            .env("XDG_CACHE_HOME", &root)
            .arg("direct")
            .arg(&package)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(output.stdout, expected);
    };
    run("first", b"one\n");
    run("second", b"two\n");
    run("first", b"one\n");
    // Both the summaries and the generated code can be rebuilt from source.
    let entries = fs::read_dir(root.join("sugu/code-1")).unwrap();
    let mut damaged = 0;
    for entry in entries {
        fs::write(entry.unwrap().path(), b"cut short").unwrap();
        damaged += 1;
    }
    assert!(damaged > 0);
    run("second", b"two\n");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn interpreter_fallback_still_limits_the_machine_code_cache() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("trim-{}", std::process::id()));
    let package = root.join("package");
    fs::create_dir_all(&package).unwrap();
    let run = |source: &str| {
        fs::write(package.join("main.sg"), source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_sugu"))
            .env("XDG_CACHE_HOME", &root)
            .arg("run")
            .arg(&package)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(output.stdout, b"7\n");
    };
    run("fn main() { print(7) }");
    // A sparse file puts the cache over its limit without writing 256 MiB.
    let old = root.join("sugu/code-1/old");
    fs::File::create(&old)
        .unwrap()
        .set_len((256 << 20) + 1)
        .unwrap();
    // The generator saves a summary before refusing a call with 17 arguments.
    let params: Vec<_> = (0..17).map(|n| format!("p{n}: Int")).collect();
    run(&format!(
        "fn main() {{ print(7)\nf({}) }}\nfn f({}) {{}}",
        ["1"; 17].join(", "),
        params.join(", ")
    ));
    let trimmed = !old.exists();
    fs::remove_dir_all(root).unwrap();
    assert!(trimmed);
}

#[test]
fn direct_exits_quietly_when_the_reader_has_closed_the_pipe() {
    let path =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("pipe-{}.sg", std::process::id()));
    // The failed write should stop the loop before the overflow.
    fs::write(
        &path,
        "fn main() {\nfor i in 0..10000 { print(i) }\nprint(2147483647 + 1)\n}",
    )
    .unwrap();
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let output = Command::new(env!("CARGO_BIN_EXE_sugu"))
        .arg("direct")
        .arg(&path)
        .stdout(writer)
        .output()
        .unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(output.status.code(), Some(141), "{output:?}");
    assert!(output.stderr.is_empty());
}

#[test]
fn nested_loops_forward_a_borrow_and_recursion_stops_at_the_call_limit() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("loops-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let source = r#"struct Row {
    n: Int
    label: String
}
fn advance(row: &mut Row, stop: Int) {
    if row.n >= stop { return }
    row.n = row.n + 1
    row.label = String#fromInt(row.n)
    if row.n >= 5012 { print(row.label) }
    repeat(&mut row, stop)
}
fn repeat(row: &mut Row, stop: Int) {
    advance(&mut row, stop)
}
fn main() {
    let row = Row(n: 0, label: String#fromInt(0))
    for i in -2..2 {
        let j = 0
        while j < 5 {
            j = j + 1
            if j == 2 { continue }
            if j > 3 { break }
            if i <= 0 {
                advance(&mut row, row.n + j)
            } else {
                print(row.label, j)
            }
        }
    }
    print(row.n)
    advance(&mut row, 10000)
}
"#;
    fs::write(root.join("loops.sg"), source).unwrap();
    for command in ["--interpret", "direct"] {
        let output = Command::new(env!("CARGO_BIN_EXE_sugu"))
            .current_dir(&root)
            .args([command, "loops.sg"])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(101), "{command}: {output:?}");
        // main plus 5,000 advances and 4,999 repeats fill the stack.
        assert_eq!(output.stdout, b"12 1\n12 3\n12\n5012\n");
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            "panic: call depth limit exceeded\n  at loops.sg:10:5\n"
        );
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn large_calls_run_out_of_stack_at_the_same_reborrow() {
    let path =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("stack-{}.sg", std::process::id()));
    // Print the call count so a missing charge for the forwarded
    // element borrow changes the answer even at the same panic site.
    let mut source = String::from("fn count(n: &mut Int) {\n");
    for i in 0..360 {
        source.push_str(&format!("let v{i} = {i}\n"));
    }
    source.push_str(
        "n = n + 1\nprint(n)\ncount(&mut n)\n}\nfn main() {\nlet a = [[0]]\ncount(&mut a[0][0])\n}\n",
    );
    fs::write(&path, source).unwrap();
    let run = |command| {
        Command::new(env!("CARGO_BIN_EXE_sugu"))
            .arg(command)
            .arg(&path)
            .output()
            .unwrap()
    };
    let expected = run("--interpret");
    let direct = run("direct");
    fs::remove_file(path).unwrap();
    let message = String::from_utf8_lossy(&expected.stderr);
    assert!(
        message.starts_with("panic: out of stack space\n"),
        "{message}"
    );
    assert_eq!(direct.status.code(), Some(101));
    assert_eq!(String::from_utf8_lossy(&direct.stderr), message);
    assert_eq!(direct.stdout.len(), expected.stdout.len());
    assert_eq!(direct.stdout, expected.stdout);
}

#[test]
fn a_function_that_never_repeats_still_counts_towards_the_stack() {
    let path =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("once-{}.sg", std::process::id()));
    let fill =
        |count: usize| -> String { (0..count).map(|i| format!("let v{i} = {i}\n")).collect() };
    // With 205 numbers, 9,991 calls of `down` leave room for one large function but not for three.
    let source = format!(
        "fn down(n: Int) {{\n{}if n == 0 {{ first() }} else {{ down(n - 1) }}\n}}\n\
         fn first() {{\n{large}print(1)\nsecond()\n}}\n\
         fn second() {{\n{large}print(2)\nthird()\n}}\n\
         fn third() {{\n{large}print(3)\n}}\n\
         fn main(args: Array<String>) {{\nif Array#len(&args) == 0 {{ down(9000) }} else {{ down(9990) }}\n}}\n",
        fill(205),
        large = fill(3900),
    );
    fs::write(&path, source).unwrap();
    let run = |lane: &str, given: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_sugu"));
        command.arg(lane).arg(&path).args(given).output().unwrap()
    };
    let fits = run("direct", &[]);
    let full = run("direct", &["x"]);
    let expected = run("--interpret", &["x"]);
    fs::remove_file(path).unwrap();
    assert!(fits.status.success(), "{fits:?}");
    assert_eq!(fits.stdout, b"1\n2\n3\n");
    assert_eq!(full.stdout, b"1\n");
    assert_eq!(full.status.code(), Some(101), "{full:?}");
    assert!(String::from_utf8_lossy(&full.stderr).starts_with("panic: out of stack space\n"));
    assert_eq!(full, expected);
}

#[test]
fn a_text_read_from_its_owner_sees_every_change_and_panics_in_order() {
    let path =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("read-{}.sg", std::process::id()));
    let source = r#"struct Cursor {
    source: String
    at: Int
}
move struct Page {
    cursors: Array<Cursor>
    names: Map<String, String>
}
fn advance(c: &mut Cursor) -> Int {
    c.source = "\(c.source)!"
    c.at += 1
    return c.at
}
fn peek(c: &Cursor) -> Int { return String#byteAt(c.source, c.at) }
fn main(args: Array<String>) {
    let c = Cursor(source: "h\(String#len("i"))", at: 0)
    print(peek(&c), String#byteAt(c.source, c.at + 1), String#len(c.source))
    print(String#byteAt(c.source, advance(&mut c)), c.source, String#len(c.source) + advance(&mut c))
    print(String#slice(c.source, c.at - 1, c.at), c.source == "h1!!", c.source < "h")
    let names: Map<String, String> = Map()
    names["a"] = c.source
    let page = Page(cursors: [c, Cursor(source: "", at: 2147483647)], names: move names)
    for i in 0..Array#len(&page.cursors) {
        print(String#len(page.cursors[i].source), page.cursors[i].source == page.names["a"])
    }
    let case = String#len(args[0])
    if case == 1 { print(String#byteAt(page.cursors[1].source, page.cursors[1].at + 1)) }
    if case == 2 { print(String#byteAt(page.cursors[2].source, page.cursors[1].at + 1)) }
    if case == 3 { print(String#byteAt(page.names["b"], page.cursors[2].at)) }
    c.at = 2147483647
    if case == 4 { print(String#byteAt(c.source, c.at + 1)) }
    if case == 5 { print(String#byteAt(c.source, page.cursors[c.at].at)) }
    if case == 6 { print(peek(&c)) }
    print(String#slice(c.source, 0 - c.at, c.at))
}
"#;
    fs::write(&path, source).unwrap();
    for case in ["1", "22", "333", "4444", "55555", "666666", "7777777"] {
        let [expected, direct] = ["--interpret", "direct"].map(|lane| {
            let mut command = Command::new(env!("CARGO_BIN_EXE_sugu"));
            command.arg(lane).arg(&path).arg(case).output().unwrap()
        });
        assert!(
            expected.stdout.starts_with(b"104 49 2\n") && expected.stderr.starts_with(b"panic: "),
            "{expected:?}"
        );
        assert_eq!(direct, expected, "case {case}");
    }
    fs::remove_file(path).unwrap();
}

#[test]
fn a_text_in_an_unfinished_statement_still_counts_towards_the_memory() {
    let path =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("held-{}.sg", std::process::id()));
    // The first argument holds half of the memory until `print` is done with all of them.
    let source = r#"struct Cursor { source: String }
fn half() -> String {
    let s = "x"
    for i in 0..19 { s = s + s }
    return s
}
fn reset(c: &mut Cursor) -> Int {
    c.source = ""
    c.source = half()
    return String#len(c.source)
}
fn main() {
    let c = Cursor(source: half())
    let n = String#len(c.source)
    print(n, reset(&mut c))
    print(String#len(c.source), reset(&mut c))
}
"#;
    fs::write(&path, source).unwrap();
    let [expected, direct] = ["--interpret", "direct"].map(|lane| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_sugu"));
        let command = command.args([lane, "--memory", "1"]).arg(&path);
        command.output().unwrap()
    });
    fs::remove_file(path).unwrap();
    assert_eq!(expected.stdout, b"524288 524288\n");
    assert!(expected.stderr.starts_with(b"panic: out of memory\n"));
    assert_eq!(direct, expected);
}

#[test]
fn temporary_texts_fit_across_statements_without_replacing_loop_state() {
    let path =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("temps-{}.sg", std::process::id()));
    let mut source = String::from("fn main() {\nlet tmp = \"kept\"\nfor i in 0..2 {\n");
    for n in 0..600 {
        source.push_str(&format!("print(String#fromInt(i + {n}))\n"));
    }
    source.push_str("print(tmp, i)\n}\n}\n");
    fs::write(&path, source).unwrap();
    let [reference, direct] = ["--interpret", "direct"].map(|lane| {
        Command::new(env!("CARGO_BIN_EXE_sugu"))
            .arg(lane)
            .arg(&path)
            .output()
            .unwrap()
    });
    fs::remove_file(path).unwrap();
    assert!(reference.status.success(), "{reference:?}");
    assert_eq!(direct.status, reference.status, "{direct:?}");
    assert_eq!(direct.stdout, reference.stdout);
}

#[test]
fn a_full_frame_runs_and_one_more_word_refuses_the_whole_program() {
    let path =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("frame-{}.sg", std::process::id()));
    // 19 private and outgoing words plus 4,074 integers leave the last
    // word for text, whose address is also used during cleanup.
    let mut source = String::from("fn main() {\nprint(7)\nfill()\n}\nfn fill() {\n");
    for i in 0..4074 {
        source.push_str(&format!("let v{i} = {i}\n"));
    }
    let run = |extra: &str| {
        fs::write(
            &path,
            format!("{source}{extra}let value = String#fromInt(42)\nprint(value)\n}}\n"),
        )
        .unwrap();
        Command::new(env!("CARGO_BIN_EXE_sugu"))
            .arg("direct")
            .arg(&path)
            .output()
            .unwrap()
    };
    let full = run("");
    let larger = run("let extra = 1\n");
    fs::remove_file(path).unwrap();
    assert!(full.status.success(), "{full:?}");
    assert_eq!(full.stdout, b"7\n42\n");
    assert_eq!(larger.status.code(), Some(1));
    assert!(larger.stdout.is_empty());
    assert_eq!(
        larger.stderr,
        b"sugu: error: direct generator stack frame exceeds 32752 bytes\n"
    );
}

#[test]
fn values_beyond_the_first_page_of_a_frame_work_at_every_depth() {
    let path =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("pages-{}.sg", std::process::id()));
    let numbers: String = (0..600).map(|i| format!("let v{i} = n + {i}\n")).collect();
    let source = format!(
        r#"struct Row {{
    name: String
    n: Int
}}
fn grow(row: &mut Row, rows: &mut Array<Row>) {{
    row.n += 1
    Array#push(&mut rows, row)
}}
fn down(n: Int, row: Row) -> Row {{
    {numbers}
    let last = row
    let rows: Array<Row> = []
    grow(&mut last, &mut rows)
    if n == 0 {{ return last }}
    last.name = "\(v599) \(Array#len(&rows))"
    return down(n - 1, last)
}}
fn main(args: Array<String>) {{
    let row = down(900, Row(name: "start", n: 0))
    print(row.name, row.n)
    if Array#len(&args) == 1 {{ down(9000, row) }}
}}"#
    );
    fs::write(&path, source).unwrap();
    let run = |lane: &str, given: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_sugu"));
        command.arg(lane).arg(&path).args(given).output().unwrap()
    };
    let output = run("direct", &[]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"600 1 901\n");
    // Deeper calls run out of stack at the same place as in the interpreter.
    let output = run("direct", &["x"]);
    assert_eq!(output.status.code(), Some(101), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stderr).starts_with("panic: out of stack space\n"));
    assert_eq!(output, run("--interpret", &["x"]));
    fs::remove_file(path).unwrap();
}

#[test]
fn an_unsupported_operation_refuses_the_program_before_any_output() {
    let path =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("skip-{}.sg", std::process::id()));
    // The generator passes at most 16 parameters.
    let many = |text: &str| vec![text; 17].join(", ");
    let params: Vec<_> = (0..17).map(|n| format!("p{n}: Int")).collect();
    let source = format!(
        "fn main() {{ print(7)\nf({}) }}\nfn f({}) {{}}",
        many("1"),
        params.join(", ")
    );
    fs::write(&path, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_sugu"))
        .arg("direct")
        .arg(&path)
        .output()
        .unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("supported subset"));
}

#[test]
fn doubling_text_panics_at_the_first_buffer_that_does_not_fit() {
    let path =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("double-{}.sg", std::process::id()));
    let source = r#"fn double(text: String) -> String {
    return text + text
}
fn main() {
    let text = "a"
    for i in 0..26 {
        if i == 25 { print(String#len(text)) }
        text = double(text)
    }
}"#;
    fs::write(&path, source).unwrap();
    for command in ["--interpret", "direct"] {
        let output = Command::new(env!("CARGO_BIN_EXE_sugu"))
            .arg(command)
            .args(MEMORY)
            .arg(&path)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(101), "{command}: {output:?}");
        assert_eq!(output.stdout, b"33554432\n");
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            format!("panic: out of memory\n  at {}:2:17\n{MORE}", path.display())
        );
    }
    fs::remove_file(path).unwrap();
}

#[test]
fn list_growth_and_copy_share_the_budget_with_live_text() {
    let path =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("lists-{}.sg", std::process::id()));
    // Two strings leave just under 64 KiB. The budget counts both the
    // struct and its field, so only one buffer of 512 labels fits.
    let source = r#"struct Label { text: String }
fn main() {
    let text = "a"
    for i in 0..25 { text = text + text }
    let parts = [Label(text: text), Label(text: String#slice(text, 0, 33554432 - 65536))]
    for i in 2..512 { Array#push(&mut parts, parts[0]) }
    print(Array#len(&parts))
    OPERATION
}"#;
    for operation in ["Array#push(&mut parts, parts[0])", "Array#copy(&parts)"] {
        fs::write(&path, source.replace("OPERATION", operation)).unwrap();
        for command in ["--interpret", "direct"] {
            let output = Command::new(env!("CARGO_BIN_EXE_sugu"))
                .arg(command)
                .args(MEMORY)
                .arg(&path)
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(101), "{command}: {output:?}");
            assert_eq!(output.stdout, b"512\n");
            assert_eq!(
                String::from_utf8_lossy(&output.stderr),
                format!("panic: out of memory\n  at {}:8:5\n{MORE}", path.display())
            );
        }
    }
    fs::remove_file(path).unwrap();
}

#[test]
fn a_full_map_reuses_a_removed_slot_before_charging_for_growth() {
    let path =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("map-{}.sg", std::process::id()));
    // Two strings leave just under 56 KiB. With both fields charged,
    // 256 entries fit, but the next capacity of 512 does not.
    let source = r#"struct Label {
    name: String
    note: String
}
fn main() {
    let text = "a"
    for i in 0..25 { text = text + text }
    let label = Label(name: text, note: String#slice(text, 0, 33554432 - 57344))
    let labels: Map<Int, Label> = Map()
    for i in 0..256 { labels[i] = label }
    Map#remove(&mut labels, 127)
    labels[-1] = label
    labels[0] = label
    print(Map#len(&labels), Map#has(&labels, 127), Map#has(&labels, -1))
    labels[256] = label
}"#;
    fs::write(&path, source).unwrap();
    for command in ["--interpret", "direct"] {
        let output = Command::new(env!("CARGO_BIN_EXE_sugu"))
            .arg(command)
            .args(MEMORY)
            .arg(&path)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(101), "{command}: {output:?}");
        assert_eq!(output.stdout, b"256 false true\n");
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            format!(
                "panic: out of memory\n  at {}:15:11\n{MORE}",
                path.display()
            )
        );
    }
    fs::remove_file(path).unwrap();
}

#[test]
fn scalar_results_preserve_the_first_panic_and_the_program_status() {
    let root =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("return-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let source = r#"fn divide(n: Int) -> Int {
    print(n)
    return 42 / n
}
fn main() -> Int {
    divide(7)
    return EXPRESSION
}
"#;
    for (expression, status, stdout, stderr) in [
        ("divide(2) + divide(1)", 63, "7\n2\n1\n", ""),
        (
            "divide(0) + divide(2147483647 + 1)",
            101,
            "7\n0\n",
            "panic: division by zero\n  at result.sg:3:15\n",
        ),
        (
            "divide(-1)",
            101,
            "7\n-1\n",
            "panic: exit status out of range\n  at result.sg:5:4\n",
        ),
    ] {
        fs::write(
            root.join("result.sg"),
            source.replace("EXPRESSION", expression),
        )
        .unwrap();
        for command in ["--interpret", "direct"] {
            let output = Command::new(env!("CARGO_BIN_EXE_sugu"))
                .current_dir(&root)
                .args([command, "result.sg"])
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(status), "{command}: {output:?}");
            assert_eq!(output.stdout, stdout.as_bytes());
            assert_eq!(output.stderr, stderr.as_bytes());
        }
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn borrowed_row_survives_a_stack_argument_and_reports_overflow_in_the_callee() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("row-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::write(root.join("edit.sg"), include_str!("direct/edit.sg")).unwrap();
    let main = include_str!("direct/main.sg");
    for (flag, status, stdout, stderr) in [
        ("false", 0, "36 37\n36 37\n", ""),
        (
            "true",
            101,
            "36 37\n",
            "panic: integer overflow\n  at ./edit.sg:23:23\n",
        ),
    ] {
        fs::write(root.join("main.sg"), main.replace("false", flag)).unwrap();
        let check = |command: &str| {
            let output = Command::new(env!("CARGO_BIN_EXE_sugu"))
                .current_dir(&root)
                .args([command, "."])
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(status), "{command}: {output:?}");
            assert_eq!(output.stdout, stdout.as_bytes());
            assert_eq!(output.stderr, stderr.as_bytes());
        };
        check("--interpret");
        check("direct");
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn what_is_read_fits_up_to_the_same_byte() {
    use std::io::Write;
    use std::process::Stdio;
    let folder =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("room-{}", std::process::id()));
    fs::create_dir(&folder).unwrap();
    // Two texts leave a few hundred bytes.
    let source = r#"import std::files
import std::input
fn main(args: Array<String>) {
    let text = "a"
    for i in 0..25 { text = text + text }
    let held = [text, String#slice(text, 0, 33554432 - 800)]
    print("ready", Array#len(&held))
    if Array#len(&args) == 0 {
        match input#line() {
            Some(line) => print(String#len(line))
            None => print("end")
        }
        return
    }
    match files#read(args[0]) {
        Ok(found) => print(String#len(found))
        Err(reason) => print("unread")
    }
}"#;
    fs::write(folder.join("a.sg"), source).unwrap();
    let read = |lane: &str, name: &[&str], size: usize| {
        fs::write(folder.join("file"), "x".repeat(size)).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_sugu"))
            .current_dir(&folder)
            .arg(lane)
            .args(MEMORY)
            .args(["--read", ".", "a.sg"])
            .args(name)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let line = "x".repeat(size) + "\nmore\n";
        // A program that has stopped closes the pipe early.
        let _ = child.stdin.take().unwrap().write_all(line.as_bytes());
        child.wait_with_output().unwrap()
    };
    for name in [&[][..], &["file"]] {
        // Halve the range until the last size that fits is known.
        let (mut fits, mut fails) = (1, 800);
        assert!(read("--interpret", name, fits).status.success());
        assert_eq!(read("--interpret", name, fails).status.code(), Some(101));
        while fails - fits > 1 {
            let size = fits.midpoint(fails);
            match read("--interpret", name, size).status.success() {
                true => fits = size,
                false => fails = size,
            }
        }
        for size in [fits - 1, fits, fails, fails + 1] {
            let [run, direct] = ["--interpret", "direct"].map(|lane| read(lane, name, size));
            assert_eq!(run, direct, "{size} {name:?}");
        }
    }
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_program_that_the_generator_refuses_runs_anyway_and_only_once() {
    let folder =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("refused-{}", std::process::id()));
    fs::create_dir(&folder).unwrap();
    // It reads, prints and writes a file, so a second start would show.
    let start = r#"import std::files
import std::input
fn main(args: Array<String>) {
    print("start", Array#len(&args))
    match input#line() {
        Some(line) => print(line)
        None => print("no line")
    }
    match files#create("made", "text") {
        Ok => print("made")
        Err(reason) => print("there already")
    }
"#;
    let many: Vec<_> = (0..17).map(|n| format!("p{n}: Int")).collect();
    let refused = format!(
        "{start}f({})\n}}\nfn f({}) {{}}",
        ["1"; 17].join(", "),
        many.join(", ")
    );
    let fails = format!("{start}print(1 / (Array#len(&args) - 1))\n}}");
    for (source, direct, status) in [(refused, 1, 0), (fails, 101, 101)] {
        fs::write(folder.join("a.sg"), source).unwrap();
        for lane in ["direct", "run"] {
            let _ = fs::remove_file(folder.join("made"));
            fs::write(folder.join("lines"), "one\ntwo\n").unwrap();
            let output = Command::new(env!("CARGO_BIN_EXE_sugu"))
                .current_dir(&folder)
                .args([lane, "--write", ".", "a.sg", "x"])
                .stdin(fs::File::open(folder.join("lines")).unwrap())
                .output()
                .unwrap();
            let expected = if lane == "run" { status } else { direct };
            assert_eq!(output.status.code(), Some(expected), "{lane}: {output:?}");
            let printed: &[u8] = match expected {
                1 => b"",
                _ => b"start 1\none\nmade\n",
            };
            assert_eq!(output.stdout, printed, "{lane}");
            assert_eq!(folder.join("made").exists(), expected != 1, "{lane}");
        }
    }
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn direct_never_uses_the_interpreter() {
    let output = Command::new(env!("CARGO_BIN_EXE_sugu"))
        .args(["direct", "--interpret", "a.sg"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let message = String::from_utf8(output.stderr).unwrap();
    assert!(message.contains("`--interpret` doesn't go with `direct`"));
}
