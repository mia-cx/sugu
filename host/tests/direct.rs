//! The first program for the development backend. Both runs have fixed answers.

use std::fs;
use std::path::Path;
use std::process::Command;

#[cfg(feature = "direct")]
#[test]
fn direct_exits_quietly_when_the_reader_has_closed_the_pipe() {
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let output = Command::new(env!("CARGO_BIN_EXE_sugu"))
        .args(["direct", "tests/direct"])
        .stdout(writer)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(141), "{output:?}");
    assert!(output.stderr.is_empty());
}

#[cfg(feature = "direct")]
#[test]
fn an_unsupported_operation_refuses_the_program_before_any_output() {
    let path =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("skip-{}.sg", std::process::id()));
    fs::write(&path, "fn main() { print(7)\nprint(9 * 4) }").unwrap();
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
        check("run");
        #[cfg(feature = "direct")]
        check("direct");
    }
    fs::remove_dir_all(root).unwrap();
}
