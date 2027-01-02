//! Black-box checks of the compiler's commands. `conformance.rs` covers the language.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    directory: PathBuf,
    source: PathBuf,
}

impl Fixture {
    fn new(source: &str) -> Self {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "sugu-test-{}-{timestamp}-{}",
            std::process::id(),
            NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&directory).unwrap();
        let source_path = directory.join("program with spaces.sg");
        fs::write(&source_path, source).unwrap();
        Self {
            directory,
            source: source_path,
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.directory).expect("remove this test's scratch directory");
    }
}

fn success(output: &Output) {
    assert!(
        output.status.success(),
        "status: {}\nstdout: {}\nstderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn programs_in_the_agent_reference_check_and_pass_their_tests() {
    let guide = Command::new(env!("CARGO_BIN_EXE_sugu"))
        .arg("guide")
        .output()
        .unwrap();
    success(&guide);
    let guide = String::from_utf8(guide.stdout).unwrap();
    assert_eq!(guide, include_str!("../../docs/for-agents.md"));
    // Its readers may have nothing but this text.
    assert!(
        !guide.replace("](https://", "").contains("]("),
        "a relative link"
    );
    check_examples(&guide);
    check_examples(include_str!("../../docs/cookbook.md"));
}

fn check_examples(markdown: &str) {
    let mut programs = markdown.split("```sugu\n").skip(1).peekable();
    assert!(programs.peek().is_some(), "no Sugu programs found");
    for program in programs {
        let (source, _) = program.split_once("\n```").expect("closing fence");
        let fixture = Fixture::new(source);
        for command in ["check", "test"] {
            let output = Command::new(env!("CARGO_BIN_EXE_sugu"))
                .arg(command)
                .arg(&fixture.source)
                .output()
                .unwrap();
            success(&output);
        }
    }
}

#[test]
fn commands_accept_paths_with_spaces() {
    // Proves source and output paths reach the C compiler and messages unsplit.
    let fixture = Fixture::new("fn main() { print(1 / 0) }");
    let executable = fixture.directory.join("native with spaces");
    let build = Command::new(env!("CARGO_BIN_EXE_sugu"))
        .args(["build", "--no-cache"])
        .arg(&fixture.source)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    success(&build);
    let run = Command::new(env!("CARGO_BIN_EXE_sugu"))
        .arg("run")
        .arg(&fixture.source)
        .output()
        .unwrap();
    let expected = format!(
        "panic: division by zero\n  at {}:1:21\n",
        fixture.source.display()
    );
    for output in [run, Command::new(executable).output().unwrap()] {
        assert_eq!(output.status.code(), Some(101));
        assert_eq!(String::from_utf8(output.stderr).unwrap(), expected);
    }
}

#[test]
fn help_and_version_reject_extra_arguments_as_usage_errors() {
    // Proves valid commands with extra arguments remain recognizable in diagnostics.
    for command in ["help", "-h", "--help", "guide", "--version", "-V"] {
        let output = Command::new(env!("CARGO_BIN_EXE_sugu"))
            .args([command, "extra"])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        let diagnostic = String::from_utf8(output.stderr).unwrap();
        assert!(diagnostic.contains("takes no arguments"), "{diagnostic}");
        assert!(!diagnostic.contains("unknown command"), "{diagnostic}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn help_and_version_report_output_failure_without_panicking() {
    // Proves an unwritable output stream is an ordinary error for informational commands.
    for command in ["help", "guide", "--version"] {
        let full = fs::OpenOptions::new()
            .write(true)
            .open("/dev/full")
            .unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_sugu"))
            .arg(command)
            .stdout(full)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1));
        let diagnostic = String::from_utf8(output.stderr).unwrap();
        assert!(diagnostic.contains("cannot write output"), "{diagnostic}");
        assert!(!diagnostic.contains("panicked"), "{diagnostic}");
    }
}

#[test]
fn building_cannot_destroy_the_input_program() {
    // Proves accidentally choosing the source as the output leaves the source intact.
    let source = "fn main() { print(42) }";
    let fixture = Fixture::new(source);
    let output = Command::new(env!("CARGO_BIN_EXE_sugu"))
        .args(["build", "--no-cache"])
        .arg(&fixture.source)
        .arg("-o")
        .arg(&fixture.source)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert_eq!(fs::read_to_string(&fixture.source).unwrap(), source);
}

#[cfg(target_os = "linux")]
fn track_storage(fixture: &Fixture, flags: &[&str]) -> PathBuf {
    let emitted = Command::new(env!("CARGO_BIN_EXE_sugu"))
        .args(["emit", "c"])
        .arg(&fixture.source)
        .output()
        .unwrap();
    success(&emitted);
    fs::write(fixture.directory.join("program.c"), emitted.stdout).unwrap();
    let program = fixture.directory.join("arrays");
    let built = Command::new(std::env::var_os("CC").unwrap_or_else(|| "cc".into()))
        .args(["-std=c11", "-I"])
        .arg(&fixture.directory)
        .args(flags)
        .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/storage.c"))
        .arg("-o")
        .arg(&program)
        .output()
        .unwrap();
    success(&built);
    program
}

#[test]
#[cfg(target_os = "linux")]
fn native_arrays_free_every_buffer_and_report_growth_failure_at_the_literal() {
    let fixture = Fixture::new(include_str!("../../tests/run/array-cleanup.sg"));
    let program = track_storage(&fixture, &["-O1", "-fsanitize=address", "-no-pie"]);
    let result = Command::new(&program)
        .env("ASAN_OPTIONS", "detect_leaks=1")
        .output()
        .unwrap();
    success(&result);
    assert_eq!(result.stdout, b"2000 4\n");
    // At most two buffers survive from the last edit. During the next edit
    // we hold the outer array, its two rows and one replacement or spare.
    let [peak_buffers, ..] = storage(&result);
    assert!((1..=6).contains(&peak_buffers));
    let failed = Command::new(program)
        .env("FAIL_GROW", "1")
        .output()
        .unwrap();
    assert_eq!(failed.status.code(), Some(101), "{failed:?}");
    assert_eq!(
        String::from_utf8(failed.stderr).unwrap(),
        format!(
            "panic: out of memory\n  at {}:6:17\n",
            fixture.source.display()
        )
    );
}

#[cfg(target_os = "linux")]
fn storage(result: &Output) -> [usize; 5] {
    String::from_utf8_lossy(&result.stderr)
        .split_whitespace()
        .map(|s| s.parse().unwrap())
        .collect::<Vec<_>>()
        .try_into()
        .unwrap()
}

const UNDO: &str = include_str!("../../examples/undo.sg");

#[test]
fn undo_restores_only_the_last_eight_edits_across_the_end_of_the_ring() {
    // Each tile has been inverted twice, then the first three once more.
    let fixture = Fixture::new(&UNDO.replace("edit(65536, 20000)", "edit(1, 35)"));
    let program = fixture.directory.join("undo");
    let compiler = || Command::new(env!("CARGO_BIN_EXE_sugu"));
    success(
        &compiler()
            .arg("build")
            .arg(&fixture.source)
            .arg("-o")
            .arg(&program)
            .output()
            .unwrap(),
    );
    for result in [
        compiler().arg("run").arg(&fixture.source).output().unwrap(),
        Command::new(program).output().unwrap(),
    ] {
        success(&result);
        assert_eq!(
            String::from_utf8(result.stdout).unwrap(),
            "\
17 edits, 8 undo slots
35 edits, 8 undo slots
Undo tile 2 pixel 0 red 253 -> 2
Undo tile 1 pixel 0 red 254 -> 1
Undo tile 0 pixel 0 red 255 -> 0
Undo tile 15 pixel 0 red 15 -> 240
Undo tile 14 pixel 0 red 14 -> 241
Undo tile 13 pixel 0 red 13 -> 242
Undo tile 12 pixel 0 red 12 -> 243
Undo tile 11 pixel 0 red 11 -> 244
"
        );
    }
}

#[test]
#[cfg(target_os = "linux")]
fn discarded_options_and_early_returns_release_their_owners() {
    let fixture = Fixture::new(include_str!("../../tests/run/options.sg"));
    let program = track_storage(&fixture, &["-O2"]);
    let result = Command::new(program).output().unwrap();
    success(&result);
    let [_, empty, used, ..] = storage(&result);
    assert_eq!(empty, 0);
    assert!(used > 0);
}

#[test]
#[cfg(target_os = "linux")]
fn native_maps_reuse_slots_and_free_owned_keys_and_values() {
    let fixture = Fixture::new(
        r#"
fn first() -> String {
    let names: Map<String, Array<String>> = Map()
    names["ab" + "c"] = ["x" + "y"]
    names["a" + "bc"] = ["new" + " value"]
    for key in &names { return key + names[key][0] }
    return "empty"
}
fn main() {
    let m: Map<Int, Int> = Map()
    for i in 0..1024 { m[i] = i }
    print(Map#len(&m))
    let total = 0
    for i in 0..32768 {
        let key = i * 101 % 1024
        match Map#remove(&mut m, key) {
            Some(n) => total = total + n
            None => return
        }
        m[key] = key
    }
    print(total)
    print(first())
}
"#,
    );
    let program = track_storage(
        &fixture,
        &["-O2", "-fsanitize=address,undefined", "-no-pie"],
    );
    let result = Command::new(program).output().unwrap();
    success(&result);
    assert_eq!(result.stdout, b"1024\n16760832\nabcnew value\n");
    let [_, before, after, _, allocations] = storage(&result);
    assert_eq!(before, after);
    assert_eq!(allocations, 0);
}

#[test]
#[cfg(target_os = "linux")]
fn joining_many_parts_allocates_just_the_result() {
    let fixture = Fixture::new(
        r#"fn main() {
    let parts = ["a", "", "é", "b", "c"]
    print(Array#len(&parts))
    print(String#join(&parts, " / "))
}"#,
    );
    let program = track_storage(&fixture, &["-O2"]);
    let result = Command::new(program).output().unwrap();
    success(&result);
    assert_eq!(result.stdout, "5\na /  / é / b / c\n".as_bytes());
    let [.., allocations] = storage(&result);
    assert_eq!(allocations, 1);
}

#[test]
#[cfg(target_os = "linux")]
fn enum_payloads_are_freed_on_early_return_break_and_fallback() {
    for source in [
        include_str!("../../tests/run/enums.sg"),
        include_str!("../../tests/run/discard.sg"),
    ] {
        let fixture = Fixture::new(source);
        let program = track_storage(
            &fixture,
            &["-O1", "-fsanitize=address,undefined", "-no-pie"],
        );
        let output = Command::new(program).output().unwrap();
        success(&output);
        let [peak_buffers, ..] = storage(&output);
        assert!(peak_buffers > 0);
    }
}

#[test]
#[cfg(target_os = "linux")]
fn shared_text_survives_its_first_owner_and_frees_its_last_buffer() {
    let fixture = Fixture::new(include_str!("../../tests/run/text-owners.sg"));
    let program = track_storage(
        &fixture,
        &["-O1", "-fsanitize=address,undefined", "-no-pie"],
    );
    let result = Command::new(program)
        .env("ASAN_OPTIONS", "detect_leaks=1")
        .output()
        .unwrap();
    success(&result);
    assert_eq!(
        result.stdout,
        b"label 2 label 2 label 2 label 2! row 1\nlabel 2. / label 2!.\n"
    );
    let [buffers, ..] = storage(&result);
    assert!(buffers > 0);
}

#[test]
#[cfg(target_os = "linux")]
fn last_text_owner_can_free_the_bytes_before_its_caller_returns() {
    let fixture = Fixture::new(
        r#"struct Label { text: String }
struct Row { label: Label }

fn consume(row: Row) {
    let copy = row
    copy.label.text = ""
    print("released")
}

fn choose(a: Row, b: Row, original: &Row, early: Bool) -> Row {
    a.label.text = ""
    if early { return original }
    return b
}

fn copies() {
    let row = Row(label: Label(text: String#fromInt(7)))
    for i in 0..3 {
        let saved = row
        if i == 1 { row = choose(row, row, &row, true) }
        print(saved.label.text, row.label.text)
    }
    row = choose(row, row, &row, false)
    print(row.label.text)
}

fn main() {
    let first = Row(label: Label(text: String#fromInt(42)))
    consume(first)
    copies()
}"#,
    );
    let program = track_storage(
        &fixture,
        &["-O1", "-fsanitize=address,undefined", "-no-pie"],
    );
    let native = Command::new(program).output().unwrap();
    let interpreted = Command::new(env!("CARGO_BIN_EXE_sugu"))
        .arg("run")
        .arg(&fixture.source)
        .output()
        .unwrap();
    for result in [&native, &interpreted] {
        success(result);
        assert_eq!(result.stdout, b"released\n7 7\n7 7\n7 7\n7\n");
    }
    let [_, after_replacement, ..] = storage(&native);
    assert_eq!(after_replacement, 0);
}

#[test]
#[cfg(target_os = "linux")]
fn undo_storage_stays_bounded_before_teardown() {
    let fixture = Fixture::new(UNDO);
    let program = track_storage(&fixture, &["-O2"]);
    let result = Command::new(program).output().unwrap();
    success(&result);
    assert!(
        result
            .stdout
            .starts_with(b"10000 edits, 8 undo slots\n20000 edits, 8 undo slots\n")
    );
    let [buffers, halfway, end, peak, _] = storage(&result);
    eprintln!("undo bytes at 10k {halfway}, at 20k {end}, peak {peak} in {buffers} buffers");
    let tile = 256 * 256 * 4;
    let pixels = (16 + 8) * tile;
    assert!(halfway >= pixels && end >= pixels);
    assert!(end <= halfway + 16 * tile);
}

#[test]
fn emitted_c_works_under_optimization_and_undefined_behavior_checks() {
    // Proves the emitted artifact itself works independently of the build command.
    let fixture = Fixture::new(
        "fn fib(n: Int) -> Int {\nif n < 2 { return n }\nreturn fib(n - 1) + fib(n - 2)\n}\nfn main() { print(fib(10)) }",
    );
    let emitted = Command::new(env!("CARGO_BIN_EXE_sugu"))
        .args(["emit", "c"])
        .arg(&fixture.source)
        .output()
        .unwrap();
    success(&emitted);
    let c_source = fixture.directory.join("emitted.c");
    fs::write(&c_source, emitted.stdout).unwrap();
    for (name, flags) in [
        ("optimized", vec!["-O2"]),
        (
            "checked",
            vec!["-O1", "-fsanitize=undefined", "-fno-sanitize-recover=all"],
        ),
    ] {
        let executable = fixture.directory.join(name);
        let compiled = Command::new(std::env::var_os("CC").unwrap_or_else(|| "cc".into()))
            .args(["-std=c11", "-Wall", "-Wextra"])
            .args(flags)
            .arg(&c_source)
            .arg("-o")
            .arg(&executable)
            .output()
            .unwrap();
        success(&compiled);
        let output = Command::new(executable).output().unwrap();
        success(&output);
        assert_eq!(output.stdout, b"55\n");
        assert!(output.stderr.is_empty());
    }
}

#[test]
fn a_build_says_nothing_about_the_c_it_generated() {
    // GCC takes the literal for something this program frees, and warns.
    let fixture = Fixture::new(
        r#"fn main() {
    let n = 0
    while n < 5 {
        n = n + 1
        let words = [String#fromInt(n), "x"]
        let more = Array#copy(&words)
        print(String#join(&more, "-"))
    }
}"#,
    );
    let built = Command::new(env!("CARGO_BIN_EXE_sugu"))
        .args(["build", "--no-cache"])
        .arg(&fixture.source)
        .arg("-o")
        .arg(fixture.directory.join("quiet"))
        .output()
        .unwrap();
    success(&built);
    assert_eq!(String::from_utf8_lossy(&built.stderr), "");
}

#[test]
fn generated_c_causes_no_other_warnings() {
    for source in [
        include_str!("../../tests/run/results.sg"),
        include_str!("../../tests/run/options.sg"),
        include_str!("../../tests/run/text-owners.sg"),
        include_str!("../../tests/run/for-array.sg"),
    ] {
        let fixture = Fixture::new(source);
        let emitted = Command::new(env!("CARGO_BIN_EXE_sugu"))
            .args(["emit", "c"])
            .arg(&fixture.source)
            .output()
            .unwrap();
        success(&emitted);
        let c = fixture.directory.join("program.c");
        fs::write(&c, emitted.stdout).unwrap();
        // Not every program needs every helper of a type, and one assigns a variable to
        // itself on purpose. The other two are the false ones from the test above.
        let compiled = Command::new(std::env::var_os("CC").unwrap_or_else(|| "cc".into()))
            .args([
                "-std=c11",
                "-O2",
                "-DSUGU_COUNTED=1",
                "-Wall",
                "-Wextra",
                "-Werror",
            ])
            .args(["-Wno-unused-function", "-Wno-self-assign"])
            .args(["-Wno-stringop-overflow", "-Wno-free-nonheap-object"])
            // Clang doesn't know those two.
            .arg("-Wno-unknown-warning-option")
            .arg("-c")
            .arg(&c)
            .arg("-o")
            .arg(fixture.directory.join("program.o"))
            .output()
            .unwrap();
        success(&compiled);
    }
}

#[cfg(unix)]
#[test]
fn a_script_runs_by_its_path_or_starts_itself() {
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("script-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let text = "#!/usr/bin/env sugu\nfn main() {\n    print(\"hi\")\n    print(1 / 0)\n}\n";
    fs::write(dir.join("script.sg"), text).unwrap();
    // Without an extension, as shell scripts usually are. Copied by another
    // process, because Linux refuses to run a file that is open for writing, and
    // a process started by a test beside this one would briefly inherit ours.
    let script = dir.join("script");
    let copied = Command::new("cp")
        .arg(dir.join("script.sg"))
        .arg(&script)
        .status();
    assert!(copied.unwrap().success());
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();

    let sugu = Path::new(env!("CARGO_BIN_EXE_sugu"));
    let command = |program: &Path, args: &[&str]| {
        Command::new(program)
            .args(args)
            .current_dir(&dir)
            .env("PATH", sugu.parent().unwrap())
            .output()
            .unwrap()
    };
    let env = Path::new("/usr/bin/env");
    let runs = [
        (command(sugu, &["run", "script.sg"]), "script.sg"),
        (command(sugu, &["script.sg"]), "script.sg"),
        (command(sugu, &["./script"]), "./script"),
        (command(env, &["./script"]), "./script"),
    ];
    // Linux allows any bytes in a name. macOS doesn't.
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::ffi::OsStrExt;
        let odd = dir.join(std::ffi::OsStr::from_bytes(b"odd-\xff.sg"));
        fs::write(&odd, "fn main() { print(1) }").unwrap();
        let run = Command::new(sugu).arg(&odd).output().unwrap();
        assert_eq!(run.stdout, b"1\n", "{run:?}");
    }
    let unknown = command(sugu, &["script"]);
    let with_argument = command(sugu, &["script.sg", "more"]);
    // Written like an option, so never a program.
    fs::copy(dir.join("script.sg"), dir.join("-x.sg")).unwrap();
    let option = command(sugu, &["-x.sg"]);
    // Anywhere but at the very start it is not a script line.
    fs::write(dir.join("late.sg"), format!("\n{text}")).unwrap();
    let late = command(sugu, &["late.sg"]);
    fs::remove_dir_all(&dir).unwrap();

    for (run, path) in runs {
        assert_eq!(run.status.code(), Some(101), "{run:?}");
        assert_eq!(run.stdout, b"hi\n");
        let stderr = String::from_utf8(run.stderr).unwrap();
        assert_eq!(
            stderr,
            format!("panic: division by zero\n  at {path}:4:13\n")
        );
    }
    assert_eq!(unknown.status.code(), Some(2));
    assert_eq!(with_argument.status.code(), Some(2));
    assert_eq!(option.status.code(), Some(2));
    assert_eq!(late.status.code(), Some(1));
}

/// Runs a program on a terminal that `script` provides, and stops it while it
/// is still busy. Only what it wrote by then arrives.
#[cfg(target_os = "linux")]
#[test]
fn a_terminal_shows_each_line_at_once() {
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("tty-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let source = "fn main() {\nprint(\"first\")\nwhile true { let x = 1 }\n}\n";
    fs::write(dir.join("a.sg"), source).unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_sugu"))
        .args(["build", "--no-cache", "a.sg", "-o", "program"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(built.status.success(), "{built:?}");
    let run = |command: &mut Command| {
        let output = command.current_dir(&dir).output().unwrap();
        String::from_utf8(output.stdout).unwrap()
    };
    let shown = run(Command::new("script").args(["-qc", "timeout 0.5 ./program", "/dev/null"]));
    assert_eq!(shown.trim_end(), "first");
    // Into a pipe, it waits until there is more to write.
    assert_eq!(run(Command::new("timeout").args(["0.5", "./program"])), "");
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn a_program_only_loads_the_libraries_that_it_needs() {
    let fixture = Fixture::new("fn main() {\n    print(7)\n}\n");
    let executable = fixture.directory.join("small");
    let built = Command::new(env!("CARGO_BIN_EXE_sugu"))
        .args(["build", "--no-cache"])
        .arg(&fixture.source)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(built.status.success(), "{built:?}");
    let program = fs::read(executable).unwrap();
    let names = |library: &[u8]| program.windows(library.len()).any(|part| part == library);
    assert!(names(b"libc.so"));
    // Each one more takes memory and time in every program.
    assert!(!names(b"libm.so"));
}

const COMPILER: &str = env!("CARGO_BIN_EXE_sugu");

/// Runs a program in every lane that this build has, with `args`, and gives the status,
/// stdout and stderr that all of them agree on.
fn ends(dir: &Path, program: &str, args: &[&str]) -> (Option<i32>, String, String) {
    let native = dir.join("native");
    let build = Command::new(COMPILER)
        .args(["build", "--no-cache", "-o"])
        .args([&native, &dir.join(program)])
        .status();
    assert!(build.unwrap().success());
    let mut lanes = vec![
        Command::new(native),
        Command::new(COMPILER),
        Command::new(COMPILER),
    ];
    lanes[1].arg("--interpret").arg(dir.join(program));
    lanes[2].arg("run").arg(dir.join(program));
    if cfg!(generator) {
        let mut direct = Command::new(COMPILER);
        direct.arg("direct").arg(dir.join(program));
        lanes.push(direct);
    }
    let mut ends = lanes.into_iter().map(|mut lane| {
        let output = lane
            .env("XDG_CACHE_HOME", dir.join("cache"))
            .args(args)
            .output();
        let output = output.unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (
            output.status.code(),
            text(output.stdout),
            text(output.stderr),
        )
    });
    let first = ends.next().unwrap();
    for (lane, end) in ends.enumerate() {
        assert_eq!(first, end, "lane {}", lane + 1);
    }
    first
}

#[test]
fn a_script_gets_512_mib_or_what_the_command_line_allows() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("memory-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    // Growing takes room for the old and the new list, so this needs several times as many MiB
    // as the numbers have.
    let source = "import std::text\n\
        fn main(args: Array<String>) -> Result<Nothing, String> {\n\
        let mib = try text#parseInt(args[0])\nlet xs = [0.0]\n\
        while Array#len(&xs) < mib * 131072 { Array#push(&mut xs, 1.0) }\n\
        print(\"done\")\nreturn Ok()\n}";
    fs::write(dir.join("a.sg"), source).unwrap();
    let run = |args: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_sugu"));
        let output = command.current_dir(&dir).args(args).output().unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (
            output.status.code(),
            text(output.stdout),
            text(output.stderr),
        )
    };
    let done = (Some(0), "done\n".to_string(), String::new());
    // This takes more than the 64 MiB of an embedded script.
    assert_eq!(run(&["--memory", "64", "a.sg", "16"]).0, Some(101));
    assert_eq!(run(&["a.sg", "16"]), done);
    for lane in [&[][..], &["--interpret"]] {
        let (status, out, err) = run(&[lane, &["--memory", "2", "a.sg", "1"]].concat());
        assert_eq!((status, out.as_str()), (Some(101), ""), "{err}");
        assert!(err.starts_with("panic: out of memory\n  at a.sg:"), "{err}");
        let hint = "  The limit is 2 MiB. `--memory MIB` before the path sets another\n";
        assert!(err.ends_with(hint), "{err}");
        assert_eq!(
            run(&[lane, &["--memory", "16", "a.sg", "1"]].concat()),
            done
        );
    }
    // A text has a longest length of its own, which more memory doesn't change.
    let joined = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/panic/string-size.sg");
    for lane in [&[][..], &["--interpret"]] {
        let (status, _, err) =
            run(&[lane, &["--memory", "9000", joined.to_str().unwrap()]].concat());
        assert_eq!(status, Some(101), "{err}");
        assert!(err.starts_with("panic: out of memory\n"), "{err}");
    }
    for (args, message) in [
        (&["--memory"][..], "needs a number of MiB"),
        (&["--memory", "0", "a.sg"], "and not `0`"),
        (&["--memory", "2G", "a.sg"], "and not `2G`"),
        (
            &["--memory", "1", "--memory", "2", "a.sg"],
            "more than once",
        ),
    ] {
        let (status, _, err) = run(args);
        assert_eq!(status, Some(2), "{err}");
        assert!(err.contains(message), "{err}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_error_from_main_is_printed_and_gives_a_status() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("main-{}", std::process::id()));
    fs::create_dir_all(dir.join("p")).unwrap();
    let end = |status, out: &str, err: &str| (Some(status), out.to_string(), err.to_string());
    fs::write(
        dir.join("a.sg"),
        "import std::text\n\
         fn main(args: Array<String>) -> Result<Nothing, String> {\n\
         print(\"starts\")\n\
         if args[0] == \"again\" {\nmatch main([\"x\"]) {\nOk => {}\n\
         Err(message) => return Err(\"inner: \" + message)\n}\n}\n\
         let n = try text#parseInt(args[0]) else Err(\"no number:\\n\" + args[0])\n\
         print(n)\nreturn Ok()\n}",
    )
    .unwrap();
    assert_eq!(ends(&dir, "a.sg", &["12"]), end(0, "starts\n12\n", ""));
    assert_eq!(
        ends(&dir, "a.sg", &["x"]),
        end(1, "starts\n", "no number:\nx\n")
    );
    // A program that calls its own `main` gets the result, and nothing is printed.
    assert_eq!(
        ends(&dir, "a.sg", &["again"]),
        end(1, "starts\nstarts\n", "inner: no number:\nx\n")
    );
    // The cache knows how a package starts, also when only one of its files changes.
    let write = |file: &str, text: &str| fs::write(dir.join("p").join(file), text).unwrap();
    let word = |word| {
        write(
            "lib.sg",
            &format!("export fn word() -> String {{ return \"{word}\" }}"),
        )
    };
    word("one");
    let fails = "import lib\nfn main() -> Result<Nothing, String> { return Err(lib#word()) }";
    write("main.sg", fails);
    assert_eq!(ends(&dir, "p", &[]), end(1, "", "one\n"));
    assert_eq!(ends(&dir, "p", &[]), end(1, "", "one\n"));
    word("two");
    assert_eq!(ends(&dir, "p", &[]), end(1, "", "two\n"));
    write(
        "main.sg",
        "import lib\nfn main(args: Array<String>) -> Int { return String#len(lib#word() + args[0]) }",
    );
    assert_eq!(ends(&dir, "p", &["abcd"]), end(7, "", ""));
    write(
        "main.sg",
        "import lib\nfn main(args: Array<String>) -> Result<Nothing, String> { return Err(lib#word() + args[0]) }",
    );
    assert_eq!(ends(&dir, "p", &["!"]), end(1, "", "two!\n"));
    // With a status of its own, 1 is what the script found and 2 is an error.
    write(
        "main.sg",
        "import lib\nfn main(args: Array<String>) -> Result<Int, String> {\n\
         if args[0] == \"!\" {\nreturn Err(lib#word())\n}\nreturn Ok(String#len(args[0]))\n}",
    );
    assert_eq!(ends(&dir, "p", &["!"]), end(2, "", "two\n"));
    assert_eq!(ends(&dir, "p", &[""]), end(0, "", ""));
    assert_eq!(ends(&dir, "p", &["a"]), end(1, "", ""));
    write("main.sg", "import lib\nfn main() { print(lib#word()) }");
    assert_eq!(ends(&dir, "p", &[]), end(0, "two\n", ""));
    write("main.sg", fails);
    assert_eq!(ends(&dir, "p", &[]), end(1, "", "two\n"));
    fs::remove_dir_all(dir).unwrap();
}
