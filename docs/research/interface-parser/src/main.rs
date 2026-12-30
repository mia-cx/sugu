//! Check one version of the Sugu parser against Rust and the compiler, then optionally time it.
mod parse;

use std::fmt::Write;
use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;
use sugu::{Runtime, Value, interface::Interface};

const DATA: &str = "/// A café menu ☕
struct Menu {
    item: Item
    available: Bool
}

struct Item { price: Int }

move struct Orders {
    tables: Array<Array<Menu>>
}

fn insert(orders: &mut Orders, menu: &Menu,) -> Bool
fn names() -> Array<String>
";
const ERRORS: &[(&str, &str)] = &[
    ("fn f(", "unexpected-token 1:6"),
    ("/ stray slash", "unexpected-token 1:1"),
    ("fn f(x Int)", "unexpected-token 1:8"),
    ("fn f(x: Int y: Int)", "unexpected-token 1:13"),
    ("fn f(x: Array<Int)", "unexpected-token 1:18"),
    ("fn f() fn g()", "unexpected-token 1:8"),
    ("struct T {}", "empty-struct 1:8"),
    ("struct T { x: Int }\nfn T()", "duplicate-name 1:8"),
    ("fn print()", "duplicate-name 1:4"),
    ("fn f()\nfn f()", "duplicate-name 2:4"),
    ("fn f(a: Int, a: Bool)", "duplicate-name 1:14"),
    ("struct T { x: Int\n x: Bool }", "duplicate-name 2:2"),
    (
        "struct T { x: Int }\nstruct T { y: Int }",
        "duplicate-name 2:8",
    ),
    ("fn f(a: &Absent)", "unknown-type 1:10"),
    ("fn f(a: &Array<Missing>)", "unknown-type 1:16"),
    ("fn f() -> Missing", "unknown-type 1:11"),
    ("struct T { child: Missing }", "unknown-type 1:19"),
    ("/// orphan\n", "stray-docs 1:1"),
];

fn run(command: &mut Command) -> String {
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "{command:?}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

// Interface exposes spans for functions only. Struct positions come from the
// written example above, independently of both experimental implementations.
fn production(source: &str, structs: &[&str]) -> String {
    match Interface::parse("example", source) {
        Ok(interface) => {
            assert_eq!(interface.structs.len(), structs.len());
            let mut positions = structs.iter().map(|s| s.to_string()).collect::<Vec<_>>();
            for function in &interface.exports {
                positions.push(format!("{}:{}", function.span.line, function.span.col));
            }
            format!("{}\n{interface}", positions.join(" "))
        }
        Err(errors) => {
            let error = &errors[0];
            format!(
                "{} {}:{}",
                error.code.as_str(),
                error.span.line,
                error.span.col
            )
        }
    }
}

fn native(sugu: &Path, work: &Path, parser: &str, body: &str) -> Command {
    let source = work.join("driver.sg");
    let app = work.join("app");
    std::fs::write(&source, format!("{parser}\nfn main() {{\n{body}\n}}\n")).unwrap();
    run(Command::new(sugu)
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&app));
    Command::new(app)
}

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("../../../target"));
    let sugu = target.join("release/sugu");
    let work = root
        .join("target")
        .join(format!("run-{}", std::process::id()));
    std::fs::create_dir_all(&work).unwrap();
    let mut runtime = Runtime::new();
    let parser = if std::env::args().any(|arg| arg == "--before") {
        include_str!("../before.sg")
    } else {
        include_str!("../parse.sg")
    };
    let script = runtime.compile(parser).unwrap();
    let mut interpreted = |source: &str| {
        let result = runtime.call(&script, "parse", &[source.into()]).unwrap();
        let Some(Value::String(text)) = result else {
            panic!("parse must return text")
        };
        text
    };

    let mut body = String::new();
    let mut output = String::new();
    let mut check = |source: &str, expected: &str| {
        assert_eq!(parse::parse(source), expected, "Rust on {source:?}");
        assert_eq!(interpreted(source), expected, "Sugu on {source:?}");
        writeln!(body, "print(parse({source:?}))").unwrap();
        writeln!(output, "{expected}").unwrap();
    };
    // Hold the original grammar and workload fixed as the standard library grows.
    let modules = [
        ("math", include_str!("../math.txt")),
        ("text", include_str!("../text.txt")),
        ("data", DATA),
    ];
    for (name, source) in modules {
        let structs: &[&str] = if name == "data" {
            &["2:8", "7:8", "9:13"]
        } else {
            &[]
        };
        let expected = production(source, structs);
        assert!(expected.contains('\n'), "{name} failed: {expected}");
        check(source, &expected);
    }
    assert_eq!(production("", &[]), "\n");
    check("", "\n");
    for &(source, expected) in ERRORS {
        assert_eq!(
            production(source, &[]),
            expected,
            "production on {source:?}"
        );
        check(source, expected);
    }
    assert_eq!(run(&mut native(&sugu, &work, parser, &body)), output);
    println!(
        "All {} interfaces agree in Rust, the interpreter and native Sugu.",
        modules.len() + 1 + ERRORS.len()
    );

    if std::env::args().any(|arg| arg == "--time") {
        let echo = runtime
            .compile("fn echo(s: String) -> String { return s }")
            .unwrap();
        for (name, source) in modules {
            let compiler = batch(1000, || {
                Interface::parse("example", black_box(source)).unwrap()
            });
            let rust = batch(5000, || parse::parse(black_box(source)));
            let host = batch(1000, || {
                runtime.call(&echo, "echo", &[source.into()]).unwrap()
            });
            let vm = batch(20, || {
                runtime.call(&script, "parse", &[source.into()]).unwrap()
            });
            let count = 5000;
            let body = format!(
                "let total = 0\nfor i in 0..{count} {{ total = total + String#len(parse({source:?})) }}\nprint(total)"
            );
            let mut app = native(&sugu, &work, parser, &body);
            let want = format!("{}\n", count * parse::parse(source).len());
            let native = median(count, || assert_eq!(run(&mut app), want));
            println!(
                "{name} ({} bytes), µs/module: compiler {compiler:.2}, Rust subset {rust:.2}, native {native:.2}, interpreter {vm:.2}, echo {host:.2}",
                source.len()
            );
        }
    }
    std::fs::remove_dir_all(work).unwrap();
}

fn batch<T>(count: usize, mut call: impl FnMut() -> T) -> f64 {
    median(count, || {
        for _ in 0..count {
            black_box(call());
        }
    })
}

fn median(count: usize, mut run: impl FnMut()) -> f64 {
    run();
    let mut times = [0.0; 9];
    for time in &mut times {
        let start = Instant::now();
        run();
        *time = start.elapsed().as_secs_f64() * 1e6 / count as f64;
    }
    times.sort_by(f64::total_cmp);
    times[times.len() / 2]
}
