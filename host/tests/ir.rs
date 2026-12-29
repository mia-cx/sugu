//! Contracts that let backends reuse checked code after unrelated edits.

use std::fs;
use std::process::Command;

use sugu::ir::{Callee, Program, Stmt};
use sugu::{Span, compile, emit_c, interp, native};

#[test]
fn inserting_a_function_does_not_change_calls_to_existing_functions() {
    let source = "fn main() { show() }\nfn show() { print(42) }";
    let before = compile(source, &[], true).unwrap();
    let after = compile(&format!("fn extra() {{}}\n{source}"), &[], true).unwrap();
    assert_eq!(
        before.modules[""].functions["main"].body,
        after.modules[""].functions["main"].body
    );
}

#[test]
fn moving_a_function_changes_reported_locations_but_preserves_its_body() {
    let source = "fn main() { fail(0) }\nfn fail(d: Int) { let x = -d\n  print(x / d)\n}";
    let before = compile(source, &[], true).unwrap();
    let after = compile(&source.replace("\nfn fail", "\n\n\n  fn fail"), &[], true).unwrap();
    assert_eq!(
        before.modules[""].functions["fail"].body,
        after.modules[""].functions["fail"].body
    );
    for (program, line) in [(&before, 3), (&after, 5)] {
        let Err(interp::Trap::Panic { message, span }) = interp::run(program, &mut Vec::new())
        else {
            panic!("expected division by zero");
        };
        assert_eq!(message, "division by zero");
        assert_eq!(span, Span { line, col: 11 });
    }
}

// Until the checker reads packages, stand in for import resolution by
// giving the two calls their canonical module paths.
fn linked(extra: &str) -> Program {
    let source = "fn main() { show(\"left\")\nshow(\"right\") }\nfn show(text: String) {}";
    let mut program = compile(source, &[], true).unwrap();
    let root = program.modules.get_mut("").unwrap();
    let main = root.functions.get_mut("main").unwrap();
    for (stmt, path) in main.body.iter_mut().zip(["a::b", "a_b"]) {
        let Stmt::Call {
            callee: Callee::Fn(symbol),
            ..
        } = stmt
        else {
            panic!("expected a call");
        };
        symbol.module = path.into();
    }
    for (path, text, prefix) in [("a::b", "nested", extra), ("a_b", "flat", "")] {
        let source = format!("{prefix}fn show(text: String) {{ print(text)\nprint(\"{text}\") }}");
        let mut library = compile(&source, &[], false).unwrap();
        program
            .modules
            .insert(path.into(), library.modules.remove("").unwrap());
    }
    program
}

#[test]
fn module_edits_preserve_other_modules_and_literal_arguments_cross_calls() {
    let before = linked("");
    let after = linked("fn extra() { print(\"unused\") }\n");
    assert_eq!(before.modules[""], after.modules[""]);
    assert_eq!(before.modules["a_b"], after.modules["a_b"]);

    let expected = b"left\nnested\nright\nflat\n";
    let mut out = Vec::new();
    assert!(interp::run(&after, &mut out).is_ok());
    assert_eq!(out, expected);

    let dir = std::env::temp_dir().join(format!("sugu-modules-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let exe = dir.join("main");
    native::build(&emit_c::emit(&after, "main.sg"), &dir.join("main.sg"), &exe).unwrap();
    let output = Command::new(exe).output().unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, expected);
}
