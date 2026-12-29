//! Contracts that let backends reuse checked code after unrelated edits.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

use sugu::ir::Program;
use sugu::{Span, compile, interp, native, package};

#[test]
fn a_later_call_cannot_change_an_earlier_value_argument() {
    use sugu::ir::{Operand, Rvalue, Stmt};
    let source = "fn next() -> Int { return 7 }\nfn main() { let x = 1\n print(x, next(), x) }";
    let mut program = compile(source, &[], true).unwrap();
    // Until the source language can express mutation inside a call, model
    // the write at the point where next() runs.
    let main = program
        .modules
        .get_mut("")
        .unwrap()
        .functions
        .get_mut("main")
        .unwrap();
    let call = main
        .body
        .iter()
        .position(|stmt| {
            matches!(
                stmt,
                Stmt::Assign {
                    value: Rvalue::Call { .. },
                    ..
                }
            )
        })
        .unwrap();
    let x = main.locals.iter().position(|l| l.name == "x").unwrap();
    main.body.insert(
        call,
        Stmt::Assign {
            dst: x,
            value: Rvalue::Use(Operand::Int(2)),
        },
    );
    let mut output = Vec::new();
    assert!(interp::run(program, &mut output).is_ok());
    assert_eq!(output, b"1 7 2\n");
}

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

/// A package on disk, removed when dropped.
struct Package(PathBuf);

impl Package {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!("sugu-{name}-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        for (path, source) in files {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, source).unwrap();
        }
        Package(root)
    }

    fn compile(&self) -> Program {
        package::compile(&self.0).unwrap()
    }

    /// Interprets the package. A panic is its message, module and position.
    fn interpret(&self) -> (String, Option<(String, String, Span)>) {
        let mut out = Vec::new();
        let panic = match interp::run(self.compile(), &mut out) {
            Ok(()) => None,
            Err((module, interp::Trap::Panic { message, span })) => {
                Some((message.to_string(), module.to_string(), span))
            }
            Err(_) => panic!("expected success or a panic"),
        };
        (String::from_utf8(out).unwrap(), panic)
    }

    fn run_native(&self) -> Output {
        let exe = self.0.join("program");
        let inputs = package::build_inputs(&self.0, false).unwrap();
        assert!(native::build(&inputs, &exe, false).unwrap());
        Command::new(exe).output().unwrap()
    }
}

impl Drop for Package {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn module_edits_preserve_other_modules_and_literal_arguments_cross_calls() {
    let main = "import a::b\nimport a_b\nfn main() {\n  b#show(\"left\")\n  a_b#show(\"right\")\n}";
    let nested = "export fn show(text: String) {\n  print(text)\n  print(\"nested\")\n}";
    let flat = "export fn show(text: String) {\n  print(text)\n  print(\"flat\")\n}";
    let edited = format!("fn extra() {{ print(\"unused\") }}\n{nested}");
    let files = |nested| [("main.sg", main), ("a/b.sg", nested), ("a_b.sg", flat)];

    let before = Package::new("before", &files(nested)).compile();
    let package = Package::new("after", &files(&edited));
    let after = package.compile();
    assert_ne!(before.modules["a::b"], after.modules["a::b"]);
    assert_eq!(before.modules["main"], after.modules["main"]);
    assert_eq!(before.modules["a_b"], after.modules["a_b"]);

    let expected = "left\nnested\nright\nflat\n";
    assert_eq!(package.interpret(), (expected.into(), None));
    let output = package.run_native();
    assert!(output.status.success());
    assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
}

/// `ping` and `pong` call each other until `calls` calls are active, not
/// counting `main`.
fn bouncing(name: &str, calls: u32) -> Package {
    let main = format!("import a::b\nfn main() {{\n  print(b#ping({calls}))\n}}");
    let bounce = |module: &str, name: &str, other: &str| {
        let alias = module.rsplit("::").next().unwrap();
        format!(
            "import {module}\nexport fn {name}(n: Int) -> Int {{\n  if n == 1 {{ return 7 }}\n  \
             return {alias}#{other}(n - 1)\n}}"
        )
    };
    Package::new(
        name,
        &[
            ("main.sg", &main),
            ("a/b.sg", &bounce("a_b", "ping", "pong")),
            ("a_b.sg", &bounce("a::b", "pong", "ping")),
        ],
    )
}

#[test]
fn the_call_depth_limit_counts_across_modules() {
    // `main` is a call too, so 9,999 more reach the limit of 10,000.
    let package = bouncing("depth-ok", 9_999);
    assert_eq!(package.interpret(), ("7\n".into(), None));
    assert_eq!(package.run_native().stdout, b"7\n");

    // `ping` runs the odd calls and makes the even ones, so the refused
    // 10,000th call is in `a::b`.
    let package = bouncing("depth-over", 10_000);
    let message = "call depth limit exceeded";
    let panic = (message.into(), "a::b".into(), Span { line: 4, col: 10 });
    assert_eq!(package.interpret(), (String::new(), Some(panic)));
    let output = package.run_native();
    assert_eq!(output.status.code(), Some(101));
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        format!(
            "panic: {message}\n  at {}:4:10\n",
            package.0.join("a/b.sg").display()
        )
    );
}
