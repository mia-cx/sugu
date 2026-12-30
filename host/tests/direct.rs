//! The first program for the development backend. Both runs have fixed answers.

use std::fs;
use std::path::Path;
use std::process::Command;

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
        let output = Command::new(env!("CARGO_BIN_EXE_sugu"))
            .current_dir(&root)
            .args(["run", "."])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(status), "{output:?}");
        assert_eq!(output.stdout, stdout.as_bytes());
        assert_eq!(output.stderr, stderr.as_bytes());
    }
    fs::remove_dir_all(root).unwrap();
}
