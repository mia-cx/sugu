//! Scripts that start other programs, in the interpreter, as a native program and with the
//! direct generator. The expected results come from `docs/alpha.md`.

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// Runs `sh -c` with its first argument and shows everything it gives. A second argument
/// takes the place of `sh`.
const SHOW: &str = r#"
import std::process
fn main(args: Array<String>) {
    let name = "sh"
    if Array#len(&args) > 1 {
        name = args[1]
    }
    print("before")
    match process#run(name, ["-c", args[0], "zero", "a b", "", "*", "$HOME", "é\"'"]) {
        Ok(ran) => print(ran.status, String#len(ran.stdout), String#len(ran.stderr), ran.stdout, ran.stderr)
        Err(reason) => match reason {
            NotAllowed => print("NotAllowed")
            BadArgument => print("BadArgument")
            TooLarge => print("TooLarge")
            Failed => print("Failed")
        }
    }
}
"#;

struct Program(PathBuf);

impl Program {
    fn new(name: &str, source: &str) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("programs-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a.sg"), source).unwrap();
        let program = Program(dir);
        let built = program.sugu(&["build", "a.sg", "-o", "a"]);
        assert!(built.status.success(), "{}", text(&built.stderr));
        program
    }

    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_sugu"));
        command.current_dir(&self.0);
        command.env("XDG_CACHE_HOME", self.0.join(".caches"));
        command
    }

    fn sugu(&self, args: &[&str]) -> Output {
        self.command().args(args).output().unwrap()
    }

    /// The interpreter, the native program and, if this build has it, the direct generator.
    fn lanes(&self) -> Vec<Command> {
        let mut native = Command::new(self.0.join("a"));
        native.current_dir(&self.0);
        let script = |lane| {
            let mut script = self.command();
            script.args([lane, "--run", "sh", "./a.sg"]);
            script
        };
        let mut lanes = vec![script("--interpret"), native];
        if cfg!(generator) {
            lanes.push(script("direct"));
        }
        lanes
    }

    /// What each lane prints after "before".
    fn show(&self, args: &[&str]) -> String {
        let mut shown = self.lanes().into_iter().map(|mut command| {
            // Nothing of this may reach the program.
            let output = command.args(args).stdin(Stdio::null()).output().unwrap();
            assert_eq!(text(&output.stderr), "", "{args:?}");
            assert!(output.status.success());
            let printed = text(&output.stdout);
            printed.strip_prefix("before\n").expect(&printed).to_owned()
        });
        let first = shown.next().unwrap();
        for (lane, other) in shown.enumerate() {
            assert!(
                first == other,
                "{args:?}\n{first}\nlane {}: {other}",
                lane + 1
            );
        }
        first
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

#[test]
fn a_program_gets_exactly_its_arguments_and_gives_everything_back() {
    let program = Program::new("arguments", SHOW);
    let each = r#"for a in "$@"; do printf '<%s>' "$a"; done; printf no >&2; exit 3"#;
    let given = "<a b><><*><$HOME><é\"'>";
    let expected = format!("3 {} 2 {given} no\n", given.len());
    assert_eq!(program.show(&[each]), expected);
    for (script, expected) in [
        ("exit 255", "255 0 0  \n"),
        ("kill -9 $$", "-9 0 0  \n"),
        ("kill -TERM $$", "-15 0 0  \n"),
        // The input is empty, whatever the script itself has.
        ("cat; echo end", "0 4 0 end\n \n"),
        (r"printf 'a\377b\303'", "0 8 0 a\u{fffd}b\u{fffd} \n"),
        (r"printf 'a\000b' | wc -c | tr -d ' \n'", "0 1 0 3 \n"),
        // Nothing but the three standard files is open.
        (
            "for f in 3 4 5 6 7 8 9; do { true >&$f; } 2>/dev/null && echo $f; done; true",
            "0 0 0  \n",
        ),
    ] {
        assert_eq!(program.show(&[script]), expected, "{script}");
    }
}

#[test]
fn large_outputs_arrive_whole_or_end_the_program() {
    let half = 8 << 20;
    let source = SHOW.replace(", ran.stdout, ran.stderr)", ")");
    let program = Program::new("large", &source);
    // Each pipe holds far less than this, so reading one after the other would hang.
    let both = format!("head -c {half} /dev/zero >&2; head -c {half} /dev/zero");
    assert_eq!(program.show(&[&both]), format!("0 {half} {half}\n"));
    assert_eq!(program.show(&[&format!("{both}; printf x")]), "TooLarge\n");
    let start = Instant::now();
    let holds = "sleep 60 & while :; do head -c 1000000 /dev/zero; done";
    assert_eq!(program.show(&[holds]), "TooLarge\n");
    assert!(start.elapsed() < Duration::from_secs(40));
}

#[test]
fn a_name_stands_for_one_program_found_before_the_start() {
    let program = Program::new("names", SHOW);
    let dir = &program.0;
    let tool = dir.join("tool");
    fs::write(&tool, "#!/bin/sh\necho tool\n").unwrap();
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(dir.join("plain"), "").unwrap();
    fs::create_dir(dir.join("open")).unwrap();
    symlink(dir, dir.join("open/up")).unwrap();
    let full = |name: &str| format!("tool={}", dir.join(name).display());
    let (full_tool, full_plain) = (full("tool"), full("plain"));
    let run = |options: &[&str], name: &str, path: &str| {
        let mut command = program.command();
        command.env("PATH", path).args(options);
        let output = command.args(["a.sg", "echo sh", name]).output().unwrap();
        let shown = text(&output.stdout) + &text(&output.stderr);
        (output.status.code().unwrap(), shown)
    };
    let here = dir.to_str().unwrap();
    let sh = "/bin:/usr/bin";
    for (options, name, path, status, wanted) in [
        (&["--run", "sh"][..], "sh", sh, 0, "0 3 0 sh\n"),
        (&["--run", "tool"], "tool", here, 0, "0 5 0 tool\n"),
        (&["--run", &full_tool], "tool", "", 0, "0 5 0 tool\n"),
        (&["--run", &full_tool, "--run", "sh"], "sh", sh, 0, "sh\n"),
        // Only names that were allowed, whatever is there.
        (
            &["--run", "sh"],
            "tool",
            here,
            2,
            "no folder in your PATH has a program `sh`",
        ),
        (&["--run", &full_tool], "sh", sh, 0, "NotAllowed"),
        (&["--run", "sh"], "/bin/sh", sh, 0, "NotAllowed"),
        (&["--run", "sh"], "", sh, 0, "NotAllowed"),
        // A folder that isn't named by its full path doesn't count.
        (
            &["--run", "tool"],
            "tool",
            ".::bin",
            2,
            "no folder in your PATH",
        ),
        (
            &["--run", "plain"],
            "plain",
            here,
            2,
            "no folder in your PATH",
        ),
        (&["--run", &full_plain], "tool", sh, 2, "is not a program"),
        (&["--run", "tool=tool"], "tool", sh, 2, "needs a full path"),
        (&["--run", "/bin/sh"], "sh", sh, 2, "needs a name"),
        (&["--run", "=/bin/sh"], "sh", sh, 2, "needs a name"),
        (
            &["--run", "sh", "--run", "sh=/bin/sh"],
            "sh",
            sh,
            2,
            "more than once",
        ),
        (&[], "sh", sh, 2, "put `--run NAME` before its path"),
        (
            &["--read", "open"],
            "sh",
            sh,
            2,
            "put `--run NAME` before its path",
        ),
        // The script could replace the program.
        (
            &["--write", ".", "--run", &full_tool],
            "tool",
            sh,
            2,
            "replace the program `tool`",
        ),
        (
            &["--write", "open/up", "--run", &full_tool],
            "tool",
            sh,
            2,
            "replace the program",
        ),
        (
            &["--write", "open", "--run", &full_tool],
            "tool",
            sh,
            0,
            "0 5 0 tool\n",
        ),
    ] {
        let mut options = options.to_vec();
        if options.is_empty() {
            options.push("run");
        }
        let (found, shown) = run(&options, name, path);
        assert_eq!(found, status, "{options:?} {name}: {shown}");
        assert!(shown.contains(wanted), "{options:?} {name}: {shown}");
    }
    let output = program.sugu(&["--run"]);
    assert!(text(&output.stderr).contains("`--run` needs the NAME of a program"));
}

#[test]
fn a_native_program_looks_names_up_itself() {
    let program = Program::new("native", SHOW);
    let native = |name: &str, path: Option<&str>| {
        let mut command = Command::new(program.0.join("a"));
        command.env_remove("PATH").args(["echo hi", name]);
        path.map(|path| command.env("PATH", path));
        text(&command.output().unwrap().stdout).replacen("before\n", "", 1)
    };
    assert_eq!(native("sh", Some("/nowhere:/bin")), "0 3 0 hi\n \n");
    for (name, path, wanted) in [
        ("/bin/sh", Some("/bin"), "NotAllowed\n"),
        ("", Some("/bin"), "NotAllowed\n"),
        ("no-such-program", Some("/bin"), "Failed\n"),
        ("sh", Some("bin:.::"), "Failed\n"),
        ("sh", None, "Failed\n"),
    ] {
        assert_eq!(native(name, path), wanted, "{name} {path:?}");
    }
}

#[test]
fn what_was_printed_before_shows_first() {
    let source = r#"
import std::process
fn main() {
    print("one")
    printError("two")
    match process#run("sh", ["-c", "cat log > seen"]) {
        Ok(ran) => print(ran.status)
        Err(reason) => print("no")
    }
}
"#;
    let program = Program::new("order", source);
    for mut command in program.lanes() {
        let log = fs::File::create(program.0.join("log")).unwrap();
        let status = command
            .stdout(log.try_clone().unwrap())
            .stderr(log)
            .status();
        assert!(status.unwrap().success());
        let seen = fs::read_to_string(program.0.join("seen")).unwrap();
        assert_eq!(seen, "one\ntwo\n");
    }
}

#[test]
fn a_test_lists_its_calls_and_starts_nothing() {
    let program = Program::new("tests", "fn main() {}\n");
    let test = |body: &str| {
        let source = format!(
            r#"
import std::process
fn call(name: String, arg: String) -> process::Call {{
    let ran = process::Output(status: 0, stdout: name, stderr: "")
    return process::Call(name: name, args: ["x", arg], result: Ok(ran))
}}
fn go(name: String, arg: String) -> Bool {{
    match process#run(name, ["x", arg]) {{
        Ok(ran) => return ran.stdout == name
        Err(reason) => return false
    }}
}}
test "t" {{
    let calls = [call("touch", "made"), call("b", "")]
    let none: Array<process::Call> = []
{body}
}}
fn main() {{}}
"#
        );
        fs::write(program.0.join("a.sg"), source).unwrap();
        let output = program.sugu(&["test", "a.sg"]);
        assert!(!program.0.join("made").exists());
        text(&output.stdout) + &text(&output.stderr)
    };
    let both = "expect(go(\"touch\", \"made\"), true)\nexpect(go(\"b\", \"\"), true)";
    let inside = |body: &str| format!("provide {{Programs = &calls}} {{\n{body}\n}}");
    for body in [
        inside(both),
        format!("{}\nexpect(Array#len(&calls), 2)", inside(both)),
        // The nearest block counts, and each block starts its list from the beginning.
        inside(&format!("{}\n{both}", inside(both))),
        format!("for i in 0..2 {{\n{}\n}}", inside(both)),
    ] {
        let shown = test(&body);
        assert_eq!(shown, "1 passed, 0 failed\n", "{body}");
    }
    let wrong = |first: &str| inside(&format!("expect({first}, true)"));
    for (body, wanted) in [
        (
            wrong("go(\"touch\", \"other\")"),
            r#"expected the program "touch" ["x", "made"], got "touch" ["x", "other"]"#,
        ),
        (
            wrong("go(\"b\", \"\")"),
            r#"expected the program "touch" ["x", "made"], got "b" ["x", ""]"#,
        ),
        (
            wrong("go(\"touch\", \"made\")"),
            r#"the program "b" ["x", ""] never started"#,
        ),
        (
            inside(&format!("{both}\nexpect(go(\"c\", \"\"), true)")),
            r#"no more programs were expected, got "c" ["x", ""]"#,
        ),
        (
            "provide {Programs = &none} { expect(go(\"b\", \"\"), true) }".into(),
            "no more programs were expected",
        ),
        // Every way out of the block.
        (inside("expect(1 + 0, 1)\nreturn"), "\"touch\""),
        (
            format!("while true {{\n{}\n}}", inside("expect(1 + 0, 1)\nbreak")),
            "never started",
        ),
        (
            format!(
                "for i in 0..1 {{\n{}\n}}",
                inside("expect(1 + 0, 1)\ncontinue")
            ),
            "never started",
        ),
        (
            inside("if 1 + 0 == 1 {\nexpect(1 + 0, 1)\nreturn\n}"),
            "never started",
        ),
        ("expect(go(\"b\", \"\"), true)".into(), "Programs = &calls"),
        (
            "provide {Programs = &mut calls} { expect(1 + 0, 1) }".into(),
            "&",
        ),
        (
            "let n = [1]\nprovide {Programs = &n} { expect(1 + 0, 1) }".into(),
            "programs are an Array<process::Call>, found Array<Int>",
        ),
        (
            inside("Array#push(&mut calls, call(\"c\", \"\"))\nexpect(1 + 0, 1)"),
            "`provide` lends it",
        ),
    ] {
        let shown = test(&body);
        assert!(shown.contains(wanted), "{body}\n{shown}");
    }
}

#[test]
fn a_nul_character_never_reaches_a_program() {
    let source = r#"
import std::input
import std::process
fn main() {
    let args = ["-c", "echo started"]
    match input#line() {
        Some(line) => Array#push(&mut args, line)
        None => {}
    }
    match process#run("sh", move args) {
        Ok(ran) => print(ran.stdout)
        Err(reason) => match reason {
            BadArgument => print("BadArgument")
            else => print("wrong")
        }
    }
}
"#;
    let program = Program::new("nul", source);
    for (line, wanted) in [("a\0b\n", "BadArgument\n"), ("ab\n", "started\n\n")] {
        fs::write(program.0.join("line"), line).unwrap();
        for mut command in program.lanes() {
            let input = fs::File::open(program.0.join("line")).unwrap();
            let output = command.stdin(input).output().unwrap();
            assert_eq!(text(&output.stdout), wanted, "{command:?}");
        }
    }
}

#[test]
fn an_ignored_signal_never_hides_that_a_program_ran() {
    let program = Program::new("signal", SHOW);
    for command in program.lanes() {
        let mut ignoring = Command::new("sh");
        ignoring
            .args(["-c", "trap '' CHLD; exec \"$@\"", "sh"])
            .arg(command.get_program())
            .args(command.get_args())
            .current_dir(&program.0)
            .arg("exit 7");
        let output = ignoring.output().unwrap();
        assert_eq!(text(&output.stdout), "before\n7 0 0  \n", "{command:?}");
    }
}

#[test]
fn a_file_that_this_user_cannot_run_is_no_program() {
    let program = Program::new("mode", SHOW);
    let [first, second] = ["one", "two"].map(|name| program.0.join(name));
    for (folder, mode) in [(&first, 0o611), (&second, 0o755)] {
        fs::create_dir(folder).unwrap();
        fs::write(folder.join("tool"), "#!/bin/sh\necho second\n").unwrap();
        let mode = fs::Permissions::from_mode(mode);
        fs::set_permissions(folder.join("tool"), mode).unwrap();
    }
    // The administrator may run what anyone may run.
    if Command::new(first.join("tool")).output().is_ok() {
        return;
    }
    let path = format!("{}:{}", first.display(), second.display());
    let mut native = Command::new(program.0.join("a"));
    let mut script = program.command();
    script.args(["--run", "tool", "a.sg"]);
    for command in [&mut native, &mut script] {
        let output = command.env("PATH", &path).args(["x", "tool"]).output();
        let printed = text(&output.unwrap().stdout);
        assert_eq!(printed, "before\n0 7 0 second\n \n");
    }
    let named = format!("tool={}", first.join("tool").display());
    let output = program.sugu(&["--run", &named, "a.sg", "x", "tool"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(text(&output.stderr).contains("is not a program"));
}

#[test]
fn more_arguments_than_any_system_takes_cost_no_memory() {
    // Each of them is the same text, so a list of them is small.
    let source = r#"
import std::process
fn main() {
    let text = "0123456789abcdef"
    for i in 0..16 { text = text + text }
    let args = ["-c", "echo started"]
    for i in 0..4000 { Array#push(&mut args, text) }
    match process#run("sh", move args) {
        Ok(ran) => print(ran.stdout)
        Err(reason) => match reason {
            Failed => print("Failed")
            else => print("wrong")
        }
    }
}
"#;
    let program = Program::new("many", source);
    for command in program.lanes() {
        // 4 GB of copies would not fit into this.
        let mut limited = Command::new("sh");
        limited
            .args(["-c", "ulimit -v 2000000; exec \"$@\"", "sh"])
            .arg(command.get_program())
            .args(command.get_args())
            .current_dir(&program.0);
        let output = limited.output().unwrap();
        assert_eq!(text(&output.stdout), "Failed\n", "{command:?} {output:?}");
    }
}
