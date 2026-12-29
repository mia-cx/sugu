//! Black-box checks of the compiler's commands. `conformance.rs` covers the language.

use std::fs;
use std::path::PathBuf;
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
    for command in ["help", "-h", "--help", "--version", "-V"] {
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
    for command in ["help", "--version"] {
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
