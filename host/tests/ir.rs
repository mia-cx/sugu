//! Contracts that let backends reuse checked code after unrelated edits.

use std::fs;
use std::process::{Command, Output};

use sugu::ir::Program;
use sugu::{Span, compile, emit_c, interp, native};

#[test]
fn inserting_a_function_does_not_change_calls_to_existing_functions() {
    let source = "fn main() { show() }\nfn show() { print(42) }";
    let before = compile(source, &[], true).unwrap();
    let after = compile(&format!("fn extra() {{}}\n{source}"), &[], true).unwrap();
    assert_eq!(
        before.modules[""].functions["main"].callees,
        after.modules[""].functions["main"].callees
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
    for (program, line) in [(before, 3), (after, 5)] {
        let Err((_, interp::Trap::Panic { message, span })) = interp::run(program, &mut Vec::new())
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
    for (symbol, path) in main.callees.iter_mut().zip(["a::b", "a_b"]) {
        symbol.module = path.into();
    }
    for (path, text, prefix) in [("a::b", "nested", extra), ("a_b", "flat", "")] {
        let source = format!("{prefix}fn show(text: String) {{ print(text)\nprint(\"{text}\") }}");
        add_module(&mut program, path, &source, "show");
    }
    program
}

/// Compiles `source` on its own and links it in as `path`, exporting one of
/// its functions.
fn add_module(program: &mut Program, path: &str, source: &str, export: &str) {
    let mut library = compile(source, &[], false).unwrap();
    let mut module = library.modules.remove("").unwrap();
    module.functions.get_mut(export).unwrap().exported = true;
    program.modules.insert(path.into(), module);
}

/// Builds and runs a program natively. Each module's panics name `PATH.sg`.
fn run_native(name: &str, program: &Program) -> Output {
    let dir = std::env::temp_dir().join(format!("sugu-{name}-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let units = emit_c::emit(program, |module| format!("{module}.sg"));
    native::build(&units, &[], &dir.join("main")).unwrap();
    let output = Command::new(dir.join("main")).output().unwrap();
    fs::remove_dir_all(dir).unwrap();
    output
}

#[test]
fn module_edits_preserve_other_modules_and_literal_arguments_cross_calls() {
    let before = linked("");
    let after = linked("fn extra() { print(\"unused\") }\n");
    assert_eq!(before.modules[""], after.modules[""]);
    assert_eq!(before.modules["a_b"], after.modules["a_b"]);

    let expected = b"left\nnested\nright\nflat\n";
    let mut out = Vec::new();
    assert!(interp::run(before, &mut out).is_ok());
    assert_eq!(out, expected);

    let output = run_native("modules", &after);
    assert!(output.status.success());
    assert_eq!(output.stdout, expected);
}

/// `main` calls `a::b#ping(calls)`, which bounces between two modules until
/// that many calls are active, not counting `main`.
fn bouncing(calls: u32) -> Program {
    let source =
        format!("fn main() {{ print(ping({calls})) }}\nfn ping(n: Int) -> Int {{ return n }}");
    let mut program = compile(&source, &[], true).unwrap();
    let root = program.modules.get_mut("").unwrap();
    root.functions.get_mut("main").unwrap().callees[0].module = "a::b".into();
    for (path, name, other, target) in [
        ("a::b", "ping", "pong", "a_b"),
        ("a_b", "pong", "ping", "a::b"),
    ] {
        let source = format!(
            "fn {name}(n: Int) -> Int {{\n  if n == 1 {{ return 7 }}\n  return {other}(n - 1)\n}}\n\
             fn {other}(n: Int) -> Int {{ return n }}"
        );
        add_module(&mut program, path, &source, name);
        let module = program.modules.get_mut(path).unwrap();
        module.functions.get_mut(name).unwrap().callees[0].module = target.into();
    }
    program
}

#[test]
fn the_call_depth_limit_counts_across_modules() {
    // `main` is a call too, so 9,999 more reach the limit of 10,000.
    let output = run_native("depth-ok", &bouncing(9_999));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "7\n");
    let mut out = Vec::new();
    assert!(interp::run(bouncing(9_999), &mut out).is_ok());
    assert_eq!(out, b"7\n");

    // `ping` runs the odd calls and makes the even ones, so the refused
    // 10,000th call is in `a::b`.
    let output = run_native("depth-over", &bouncing(10_000));
    assert_eq!(output.status.code(), Some(101));
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "panic: call depth limit exceeded\n  at a::b.sg:3:10\n"
    );
    let Err((module, interp::Trap::Panic { message, span })) =
        interp::run(bouncing(10_000), &mut Vec::new())
    else {
        panic!("expected a panic");
    };
    assert_eq!(&*module, "a::b");
    assert_eq!(message, "call depth limit exceeded");
    assert_eq!(span, Span { line: 3, col: 10 });
}
