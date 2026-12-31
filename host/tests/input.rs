//! Programs that read input, take arguments and choose their exit status, as a script and
//! as a native program. The expected results come from `docs/alpha.md`.

use std::ffi::OsStr;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

struct Program(PathBuf);

impl Program {
    fn new(name: &str, source: &str) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("input-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a.sg"), source).unwrap();
        let program = Program(dir);
        let built = program.sugu().args(["build", "a.sg", "-o", "a"]).output();
        let built = built.unwrap();
        assert!(built.status.success(), "{}", text(&built.stderr));
        program
    }

    fn sugu(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_sugu"));
        command.current_dir(&self.0);
        command.env("XDG_CACHE_HOME", self.0.join(".caches"));
        command
    }

    /// The interpreter, the native program and, if this build has it, the direct generator.
    fn lanes(&self) -> Vec<Command> {
        let mut script = self.sugu();
        script.args(["--interpret", "./a.sg"]);
        let mut lanes = vec![script, Command::new(self.0.join("a"))];
        if cfg!(generator) {
            let mut direct = self.sugu();
            direct.args(["direct", "./a.sg"]);
            lanes.push(direct);
        }
        lanes
    }

    /// Status, stdout and stderr of each.
    fn run(&self, args: &[&[u8]], input: &[u8]) -> Vec<(Option<i32>, Vec<u8>, String)> {
        let lanes = self.lanes().into_iter();
        let run = lanes.map(|mut command| {
            let mut child = command
                .args(args.iter().map(|arg| OsStr::from_bytes(arg)))
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            let mut stdin = child.stdin.take().unwrap();
            let input = input.to_vec();
            // A program that doesn't read closes the pipe early.
            let writer = std::thread::spawn(move || drop(stdin.write_all(&input)));
            let Output {
                status,
                stdout,
                stderr,
            } = child.wait_with_output().unwrap();
            writer.join().unwrap();
            (status.code(), stdout, text(&stderr))
        });
        run.collect()
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

const ECHO: &str = r#"
import std::input
fn main() {
    while true {
        match input#line() {
            Some(line) => print(String#len(line), line)
            None => break
        }
    }
    match input#line() {
        Some(line) => print("more")
        None => print("end")
    }
}
"#;

#[test]
fn lines_end_as_the_language_says() {
    let program = Program::new("lines", ECHO);
    // One more than a part that is read at once.
    let long = "x".repeat(65_536);
    let ends_in_next_part = format!("{}\r\nb", &long[1..]);
    let cases: [(&[u8], &[&str]); 14] = [
        (b"", &[]),
        (b"\n", &[""]),
        (b"a\n\nb", &["a", "", "b"]),
        (b"a\nb\n", &["a", "b"]),
        (b"a\r\nb\r\n", &["a", "b"]),
        // Only the last carriage return belongs to the line end.
        (b"a\rb\r\r\n", &["a\rb\r"]),
        (b"a\r", &["a\r"]),
        (b"a\0b\n", &["a\0b"]),
        (long.as_bytes(), &[&long]),
        (ends_in_next_part.as_bytes(), &[&long[1..], "b"]),
        (b"\xff\xfe\n", &["\u{fffd}\u{fffd}"]),
        // A character cut short is one mistake, a surrogate three.
        (b"\xf0\x9f\x98x", &["\u{fffd}x"]),
        (b"\xe2\x82\n\xac", &["\u{fffd}", "\u{fffd}"]),
        (b"\xed\xa0\x80", &["\u{fffd}\u{fffd}\u{fffd}"]),
    ];
    for (input, lines) in cases {
        let mut expected: String = lines
            .iter()
            .map(|line| format!("{} {line}\n", line.len()))
            .collect();
        expected.push_str("end\n");
        for (status, stdout, stderr) in program.run(&[], input) {
            let what = text(&input[..input.len().min(20)]);
            assert_eq!((status, stderr.as_str()), (Some(0), ""), "{what:?}");
            assert!(stdout == expected.as_bytes(), "{what:?}");
        }
    }
}

#[test]
fn all_keeps_the_unread_input_including_line_ends() {
    let program = Program::new(
        "all",
        r#"
import std::input
fn main() {
    print(input#line() ?? "end")
    print(input#all())
    print(input#all(), input#line() ?? "end")
}
"#,
    );
    // Cross a buffer boundary after the first line. An incomplete UTF-8 sequence
    // counts as one replacement character.
    let body = "x".repeat(65_536);
    let mut input = format!("head\r\n{body}\r\n\0").into_bytes();
    input.extend_from_slice(b"\xe2\x82\n");
    let expected = format!("head\n{body}\r\n\0�\n\n end\n");
    for (status, stdout, stderr) in program.run(&[], &input) {
        assert_eq!((status, stderr.as_str()), (Some(0), ""));
        assert!(stdout == expected.as_bytes());
    }
}

#[test]
fn arguments_and_the_exit_status_go_through_main() {
    let program = Program::new(
        "status",
        r#"
fn main(args: Array<String>) -> Int {
    for arg in &args {
        print(String#len(arg), arg)
    }
    printError("last", Array#len(&args))
    return Array#len(&args) * 100 - 100
}
"#,
    );
    // Options after the path belong to the program.
    for run in program.run(&[b"--json", b"\xff"], b"") {
        let expected = (
            Some(100),
            "6 --json\n3 \u{fffd}\n".as_bytes().to_vec(),
            "last 2\n".to_string(),
        );
        assert_eq!(run, expected);
    }
    for (count, status) in [(1, Some(0)), (3, Some(200)), (4, Some(101)), (0, Some(101))] {
        for (found, _, stderr) in program.run(&vec![b"" as &[u8]; count], b"") {
            assert_eq!(found, status, "{count} arguments");
            let out_of_range = stderr.contains("panic: exit status out of range\n  at ");
            assert_eq!(out_of_range, status == Some(101), "{stderr}");
        }
    }
}

#[test]
fn a_main_without_parameters_refuses_arguments() {
    let program = Program::new("refuse", "fn main() { print(1) }");
    for run in program.run(&[b"x"], b"") {
        let message = "this program takes no arguments\n".to_string();
        assert_eq!(run, (Some(2), Vec::new(), message));
    }
}

#[test]
fn output_shows_before_the_program_waits() {
    let program = Program::new(
        "prompt",
        r#"
import std::input
fn main() {
    print("name?")
    match input#line() {
        Some(name) => print("hi", name)
        None => print("nobody")
    }
}
"#,
    );
    for mut command in program.lanes() {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        // This would wait forever if the question were still in a buffer.
        assert_eq!(lines.next().unwrap().unwrap(), "name?");
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(b"Mia\n").unwrap();
        assert_eq!(lines.next().unwrap().unwrap(), "hi Mia");
        assert!(child.wait().unwrap().success());
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_failed_write_stops_the_program_at_once() {
    let program = Program::new(
        "unwritten",
        r#"
import std::input
fn main(args: Array<String>) -> Int {
    print("question")
    if Array#len(&args) > 0 { printError("problem") }
    match input#line() {
        Some(line) => print(line)
        None => print("end")
    }
    return 17
}
"#,
    );
    let full = || fs::File::options().write(true).open("/dev/full").unwrap();
    for mut command in program.lanes() {
        // The input stays open, so a program that reads would wait forever.
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(full())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take();
        let output = child.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert!(text(&output.stderr).contains("cannot write"));
        drop(stdin);
    }
    for mut command in program.lanes() {
        let mut child = command
            .arg("x")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(full())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take();
        let output = child.wait_with_output().unwrap();
        // Nobody can be told more than this.
        let shown = (output.status.code(), text(&output.stdout));
        assert_eq!(shown, (Some(1), "question\n".into()));
        drop(stdin);
    }
}

#[test]
fn a_reader_that_leaves_ends_the_program_quietly() {
    let program = Program::new(
        "closed",
        "fn main() { for i in 0..1000000 { print(\"line\", i) } }",
    );
    for mut command in program.lanes() {
        let mut child = command
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        drop(child.stdout.take());
        let output = child.wait_with_output().unwrap();
        // A shell shows 141 for both.
        let status = output.status;
        let shown = status.code().or(status.signal().map(|signal| 128 + signal));
        assert_eq!((shown, text(&output.stderr)), (Some(141), String::new()));
    }
}

#[test]
fn a_test_can_provide_both_services_and_keeps_the_map() {
    let source = |body: &str| {
        format!(
            "import std::files\nimport std::input\ntest \"t\" {{\nlet m: Map<String, String> = Map()\nm[\"a\"] = \"file\"\n\
             provide {{Input = \"line\", FileRead = &m}} {{\n{body}\n}}\n}}\nfn main() {{}}\n"
        )
    };
    let good = "expect(input#line(), Some(\"line\"))\nexpect(files#read(\"a\"), Ok(\"file\"))\n\
                provide {Input = \"inner\"} {\nexpect(files#read(\"a\"), Ok(\"file\"))\nexpect(input#line(), Some(\"inner\"))\n}";
    let program = Program::new("both", &source(good));
    let output = program.sugu().args(["test", "a.sg"]).output().unwrap();
    assert_eq!(text(&output.stdout), "1 passed, 0 failed\n");
    // Each value is what it was when its turn came.
    let order = "import std::files\nimport std::input\nfn pick(s: &mut String) -> Int {\ns = \"new\"\nreturn 0\n}\n\
                 test \"t\" {\nlet s = \"old\"\nlet m: Map<String, String> = Map()\nlet a = [move m]\n\
                 provide {Input = s, FileRead = &a[pick(&mut s)]} {\nexpect(input#line(), Some(\"old\"))\n}\n}\nfn main() {}\n";
    fs::write(program.0.join("a.sg"), order).unwrap();
    let output = program.sugu().args(["test", "a.sg"]).output().unwrap();
    assert_eq!(text(&output.stdout), "1 passed, 0 failed\n", "{output:?}");
    // Nothing can change the files while a block has them.
    for change in [
        "m[\"b\"] = \"\"",
        "Map#remove(&mut m, \"a\")",
        "m = Map()",
        "let n = move m",
    ] {
        fs::write(
            program.0.join("a.sg"),
            source(&format!("expect(input#line(), None)\n{change}")),
        )
        .unwrap();
        let output = program.sugu().args(["test", "a.sg"]).output().unwrap();
        let stderr = text(&output.stderr);
        assert_eq!(
            output.status.code(),
            Some(1),
            "{change}: {}",
            text(&output.stdout)
        );
        assert!(stderr.contains("`m`"), "{change}: {stderr}");
    }
}

#[test]
fn a_block_that_writes_files_has_the_map_for_itself() {
    let source = |services: &str, body: &str| {
        format!(
            "import std::files\ntest \"t\" {{\nlet m: Map<String, String> = Map()\nlet n: Map<String, String> = Map()\n\
             provide {{{services}}} {{\n{body}\n}}\nexpect(Map#len(&m), 1)\n}}\nfn main() {{}}\n"
        )
    };
    let write = "expect(files#create(\"a\", \"x\"), Ok())";
    let program = Program::new("writes", &source("FileWrite = &mut m", write));
    let test = |services: &str, body: &str| {
        fs::write(program.0.join("a.sg"), source(services, body)).unwrap();
        let output = program.sugu().args(["test", "a.sg"]).output().unwrap();
        text(&output.stdout) + &text(&output.stderr)
    };
    let both = "FileRead = &m, FileWrite = &mut m";
    let turned = "FileWrite = &mut m, FileRead = &m";
    let read = "expect(files#read(\"a\"), Ok(\"x\"))";
    let missing = "expect(files#read(\"a\"), Err(files::ReadError#Missing))";
    let inner = format!("{write}\nprovide {{FileRead = &n}} {{ {missing} }}");
    for (services, body) in [
        ("FileWrite = &mut m", write.to_string()),
        (both, format!("{write}\n{read}")),
        (turned, format!("{write}\n{read}")),
        (
            "FileRead = &n, FileWrite = &mut m",
            format!("{write}\n{missing}"),
        ),
        (both, inner),
    ] {
        assert_eq!(
            test(services, &body),
            "1 passed, 0 failed\n",
            "{services} {body}"
        );
    }
    // Each loan holds, in every order and beside every other service.
    let three = ["Programs = &c", "FileRead = &m", "FileWrite = &mut m"];
    for order in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        let services = order.map(|n| three[n]).join(", ");
        let ask = |body: &str| {
            let list = "let c: Array<process::Call> = []\nprovide";
            let source = source(&services, body).replace("provide", list);
            let source = format!("import std::process\n{source}");
            fs::write(program.0.join("a.sg"), source).unwrap();
            let output = program.sugu().args(["test", "a.sg"]).output().unwrap();
            text(&output.stdout) + &text(&output.stderr)
        };
        let fine = format!("{write}\n{read}\nexpect(Array#len(&c), 0)");
        assert_eq!(ask(&fine), "1 passed, 0 failed\n", "{services}");
        for (body, wanted) in [
            ("m[\"b\"] = \"\"", "`provide` writes to `m`"),
            ("expect(Map#len(&m), 0)", "`provide` writes to `m`"),
            ("c = []", "`c` can't change while `provide` lends it"),
            (
                "Array#remove(&mut c, 0)",
                "`c` can't change while `provide` lends it",
            ),
        ] {
            let shown = ask(&format!("{write}\n{body}"));
            assert!(shown.contains(wanted), "{services} {body}\n{shown}");
        }
    }
    // Two maps in one value are two folders, in either order.
    let parts = |services: &str, body: &str| {
        let pair = "move struct Pair {\na: Map<String, String>\nb: Map<String, String>\n}\n";
        let new = "let p = Pair(a: move m, b: move n)\nm = Map()\nn = Map()\nm[\"x\"] = \"\"";
        let source = source(services, body).replace("provide", &format!("{new}\nprovide"));
        fs::write(program.0.join("a.sg"), format!("{source}{pair}")).unwrap();
        let output = program.sugu().args(["test", "a.sg"]).output().unwrap();
        text(&output.stdout) + &text(&output.stderr)
    };
    let beside = format!("{write}\n{missing}\nexpect(Map#len(&p.a), 0)");
    for services in [
        "FileWrite = &mut p.b, FileRead = &p.a",
        "FileRead = &p.a, FileWrite = &mut p.b",
    ] {
        assert_eq!(
            parts(services, &beside),
            "1 passed, 0 failed\n",
            "{services}"
        );
        for body in [
            "expect(Map#len(&p.b), 0)",
            "expect(p.b[\"a\"], \"\")",
            "expect(Map#len(&p.a), 0)\nlet q = move p",
        ] {
            let shown = parts(services, body);
            let wanted = "look at it after the block";
            assert!(shown.contains(wanted), "{services} {body}\n{shown}");
        }
    }
    for (services, body, wanted) in [
        (
            "FileWrite = &mut m",
            "expect(Map#len(&m), 0)",
            "look at it after the block",
        ),
        (
            "FileWrite = &mut m",
            "m[\"b\"] = \"\"",
            "look at it after the block",
        ),
        (both, "expect(Map#len(&m), 0)", "look at it after the block"),
        (
            "FileWrite = &mut m",
            "provide {FileRead = &m} { expect(1 + 0, 1) }",
            "look at it after the block",
        ),
        ("FileWrite = &m", write, "&mut"),
        ("FileRead = &mut m", missing, "&"),
        ("FileRead = &m", write, "FileWrite = &mut files"),
        (
            "FileWrite = &mut m, FileWrite = &mut n",
            write,
            "provided twice",
        ),
    ] {
        let shown = test(services, body);
        assert!(shown.contains(wanted), "{services} {body}\n{shown}");
    }
}

#[test]
fn a_test_that_fails_inside_provide_says_why() {
    let source = "import std::input\ntest \"t\" {\nlet a = \"a\"\nprovide {Input = a + \"b\"} {\nexpect(input#line(), Some(\"x\"))\n}\n}\nfn main() {}\n";
    let program = Program::new("fails", source);
    let output = program.sugu().args(["test", "a.sg"]).output().unwrap();
    assert_eq!(
        text(&output.stdout),
        "a.sg:5:1: failed: \"t\": field `Some`: expected \"x\", got \"ab\"\n0 passed, 1 failed\n"
    );
}

#[test]
fn a_test_reads_what_the_nearest_block_provides() {
    let source = r#"
import std::input
fn next() -> String {
    match input#line() {
        Some(line) => return line
        None => return "end"
    }
}
test "blocks" {
    let text = "a\nb\nc"
    provide {Input = text} {
        text = "changed"
        expect(next(), "a")
        for i in 0..2 {
            provide {Input = "inner"} {
                expect(next(), "inner")
                if i == 0 { continue }
                expect(next(), "end")
                break
            }
        }
        expect(next(), "b")
        provide {Input = ""} { expect(next(), "end") }
        expect(next(), "c")
        expect(next(), "end")
    }
}
fn main() {}
"#;
    let program = Program::new("provide", source);
    let output = program.sugu().args(["test", "a.sg"]).output().unwrap();
    assert_eq!(text(&output.stdout), "1 passed, 0 failed\n");
}
