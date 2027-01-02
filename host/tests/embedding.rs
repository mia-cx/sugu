//! Black-box checks of the embedding API in `docs/embedding.md`.

use std::cell::RefCell;
use std::rc::Rc;

use sugu::{CallError, CompileError, FileError, RegisterError, Runtime, Span, Value};

fn int(n: i32) -> Option<Value> {
    Some(Value::Int(n))
}

#[test]
fn a_short_slice_keeps_only_its_bytes_and_copies_share_the_budget() {
    let mut runtime = Runtime::new();
    let script = runtime
        .compile(
            r#"
fn title() -> String {
    let line = "abcd" + "efgh"
    let copy = line
    let word = String#slice(copy, 1, 3)
    line = ""
    copy = ""
    return word + "12345678"
}
"#,
        )
        .unwrap();
    // Both the eight-byte line and two-byte slice need their own buffer.
    let two_buffers = 2 * 96;
    runtime.set_heap_limit(two_buffers + 9);
    assert!(matches!(
        runtime.call(&script, "title", &[]),
        Err(CallError::Panic {
            message: "out of memory",
            span: Span { line: 5, .. },
            ..
        })
    ));
    runtime.set_heap_limit(two_buffers + 12);
    assert_eq!(
        runtime.call(&script, "title", &[]).unwrap(),
        Some("bc12345678".into())
    );
}

#[test]
fn fuel_is_spent_before_copying_comparing_printing_or_sending_long_text() {
    let mut runtime = Runtime::new();
    runtime
        .register("send", |_: String| -> Result<(), String> {
            panic!("host saw text before the charge")
        })
        .unwrap();
    let script = runtime
        .compile(
            r#"
fn copy(s: String) { let twice = s + s }
fn compare(s: String) { print(s == s) }
fn show(s: String) { print(1, s) }
fn pass(s: String) { send(s) }
fn echo(s: String) -> String { return s }
fn count(s: String) -> Int { return String#len(s) }
"#,
        )
        .unwrap();
    runtime.set_fuel(20);
    let args = ["a".repeat(4096).into()];
    assert_eq!(runtime.call(&script, "count", &args).unwrap(), int(4096));
    for name in ["copy", "compare", "show", "pass", "echo"] {
        assert!(
            matches!(
                runtime.call(&script, name, &args),
                Err(CallError::OutOfFuel)
            ),
            "{name}"
        );
    }
    assert!(runtime.take_output().is_empty());
}

#[test]
fn reassigning_an_option_fits_the_editors_fuel_budget() {
    let mut runtime = Runtime::new();
    let script = runtime
        .compile(
            r#"
fn sample() -> Option<String> { return None }
fn water() -> Int {
    let slot: Option<String> = Some("initial")
    for i in 0..2200 { slot = sample() }
    match slot {
        Some(text) => return 0
        None => return 1
    }
}
"#,
        )
        .unwrap();
    runtime.set_fuel(20_000);
    assert_eq!(runtime.call(&script, "water", &[]).unwrap(), int(1));
}

#[test]
fn removing_from_the_front_costs_fuel_for_the_elements_shifted() {
    let mut runtime = Runtime::new();
    let script = runtime
        .compile(
            r#"
fn drain(first: Bool) {
    let xs: Array<Int> = []
    while Array#len(&xs) < 4096 { Array#push(&mut xs, 0) }
    while Array#len(&xs) > 0 {
        if first {
            Array#remove(&mut xs, 0)
        } else {
            Array#remove(&mut xs, Array#len(&xs) - 1)
        }
    }
}
"#,
        )
        .unwrap();
    // Both loops fit. Shifting more than eight million elements does not.
    runtime.set_fuel(100_000);
    runtime.call(&script, "drain", &[false.into()]).unwrap();
    assert!(matches!(
        runtime.call(&script, "drain", &[true.into()]),
        Err(CallError::OutOfFuel)
    ));
}

#[test]
fn copying_an_array_costs_storage_and_fuel_even_when_discarded() {
    let mut runtime = Runtime::new();
    let script = runtime
        .compile(
            r#"fn copies() {
    let xs: Array<Int> = []
    while Array#len(&xs) < 64 { Array#push(&mut xs, 0) }
    let n = 0
    while n < 100 {
        Array#copy(&xs)
        n = n + 1
    }
}"#,
        )
        .unwrap();
    let one = 64 * size_of::<sugu::interp::Value>();
    runtime.set_heap_limit(one);
    assert!(matches!(
        runtime.call(&script, "copies", &[]),
        Err(CallError::Panic {
            message: "out of memory",
            span: Span { line: 6, .. },
            ..
        })
    ));
    runtime.set_heap_limit(2 * one);
    runtime.set_fuel(4000);
    assert!(matches!(
        runtime.call(&script, "copies", &[]),
        Err(CallError::OutOfFuel)
    ));
    runtime.set_fuel(10000);
    assert_eq!(runtime.call(&script, "copies", &[]).unwrap(), None);
}

#[test]
fn live_arrays_share_a_budget_and_every_exit_returns_it() {
    let mut runtime = Runtime::new();
    let source = include_str!("../../tests/run/array-cleanup.sg");
    let script = runtime
        .compile(&format!(
            "{source}\n\
        fn fail() {{ let xs = [1]\nlet rows = [move xs, [1 / 0]] }}\n\
        fn grow() {{ let xs: Array<Int> = []\nwhile true {{ Array#push(&mut xs, 0) }} }}"
        ))
        .unwrap();
    runtime.set_heap_limit(0);
    assert!(matches!(
        runtime.call(&script, "main", &[]),
        Err(CallError::Panic {
            message: "out of memory",
            span: Span { line: 6, col: 17 },
            ..
        })
    ));
    runtime.set_heap_limit(2048);
    for (name, reason) in [("grow", "out of memory"), ("fail", "division by zero")] {
        let error = runtime.call(&script, name, &[]).unwrap_err();
        assert!(
            matches!(error, CallError::Panic { message, .. } if message == reason),
            "{error:?}"
        );
    }
    runtime.set_fuel(35);
    assert!(matches!(
        runtime.call(&script, "main", &[]),
        Err(CallError::OutOfFuel)
    ));
    runtime.set_fuel(1_000_000);
    assert_eq!(runtime.call(&script, "main", &[]).unwrap(), None);
    assert_eq!(runtime.take_output(), "2000 4\n");
}

#[test]
fn a_library_without_main_returns_every_scalar_type_across_repeated_calls() {
    let mut runtime = Runtime::new();
    let script = runtime
        .compile(
            r#"
fn add(a: Int, b: Int) -> Int {
    return a + b
}
fn is_even(n: Int) -> Bool {
    return n % 2 == 0
}
fn greeting() -> String {
    return "héllo"
}
fn echo(text: String) -> String {
    return text
}
fn nothing() {
}
fn main(n: Int) -> Int {
    return n
}
"#,
        )
        .unwrap();

    for _ in 0..3 {
        assert_eq!(
            runtime.call(&script, "add", &[2.into(), 3.into()]).unwrap(),
            int(5)
        );
    }
    assert_eq!(
        runtime.call(&script, "is_even", &[7.into()]).unwrap(),
        Some(false.into())
    );
    assert_eq!(
        runtime.call(&script, "greeting", &[]).unwrap(),
        Some("héllo".into())
    );
    assert_eq!(runtime.call(&script, "nothing", &[]).unwrap(), None);
    // `main` is an ordinary function in a library.
    assert_eq!(runtime.call(&script, "main", &[9.into()]).unwrap(), int(9));

    // A string from one script stays itself inside another, whose literal
    // table holds different text.
    let other = runtime
        .compile("fn first() -> String {\n return \"beta\"\n}\nfn echo(text: String) -> String {\n return text\n}")
        .unwrap();
    let alpha = runtime.call(&script, "greeting", &[]).unwrap().unwrap();
    assert_eq!(
        runtime.call(&other, "echo", &[alpha]).unwrap(),
        Some("héllo".into())
    );
}

#[test]
fn borrows_stay_inside_the_script() {
    let mut runtime = Runtime::new();
    runtime.register("double", |n: i32| Ok(n * 2)).unwrap();
    let script = runtime.compile(
        "fn edit(n: &mut Int) { print(n)\nn = double(n) }\nfn run(n: Int) -> Int { edit(&mut n)\nreturn n }",
    ).unwrap();
    assert!(matches!(
        runtime.call(&script, "edit", &[3.into()]),
        Err(CallError::Arguments(_))
    ));
    assert!(runtime.take_output().is_empty());
    assert_eq!(runtime.call(&script, "run", &[3.into()]).unwrap(), int(6));
    assert_eq!(runtime.take_output(), "3\n");
}

#[test]
fn struct_values_stay_inside_the_script() {
    let mut runtime = Runtime::new();
    let script = runtime.compile(
        "struct Pixel { r: Int }\nfn make() -> Pixel { print(1)\nreturn Pixel(r: 12) }\nfn red() -> Int { return make().r }"
    ).unwrap();
    assert!(matches!(
        runtime.call(&script, "make", &[]),
        Err(CallError::Arguments(_))
    ));
    assert!(runtime.take_output().is_empty());
    assert_eq!(runtime.call(&script, "red", &[]).unwrap(), int(12));
    assert_eq!(runtime.take_output(), "1\n");
}

#[test]
fn host_functions_run_in_source_order_and_exchange_typed_values() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut runtime = Runtime::new();
    let marks = Rc::clone(&log);
    runtime
        .register("mark", move |n: i32| -> Result<i32, String> {
            marks.borrow_mut().push(n.to_string());
            Ok(n)
        })
        .unwrap();
    let notes = Rc::clone(&log);
    runtime
        .register(
            "note",
            move |text: String, loud: bool| -> Result<(), String> {
                notes
                    .borrow_mut()
                    .push(if loud { text.to_uppercase() } else { text });
                Ok(())
            },
        )
        .unwrap();
    runtime
        .register("shout", |text: String| -> Result<String, String> {
            Ok(format!("{text}!"))
        })
        .unwrap();
    let script = runtime
        .compile(
            r#"
fn pair(a: Int, b: Int) -> Int {
    return a * 10 + b
}
fn run(name: String) -> String {
    let result = pair(b: mark(2), a: mark(1))
    mark(result)
    note(name, true)
    note("quiet", false)
    return shout(name)
}
"#,
        )
        .unwrap();

    let result = runtime.call(&script, "run", &["ada".into()]).unwrap();

    assert_eq!(result, Some("ada!".into()));
    assert_eq!(*log.borrow(), ["2", "1", "12", "ADA", "quiet"]);
}

#[test]
fn invalid_calls_are_rejected_before_anything_runs() {
    let calls = Rc::new(RefCell::new(0));
    let mut runtime = Runtime::new();
    let counter = Rc::clone(&calls);
    runtime
        .register("touch", move || -> Result<(), String> {
            *counter.borrow_mut() += 1;
            Ok(())
        })
        .unwrap();
    let script = runtime
        .compile(
            "fn go(n: Int, label: String) { touch()\n print(label) }\n\
             fn read() -> Result<Int, String> { touch()\n return Ok(1) }\n\
             fn search() -> Option<Int> { touch()\n return None }",
        )
        .unwrap();
    let foreign = Runtime::new()
        .compile("fn go(n: Int, label: String) {\n}")
        .unwrap();

    let rejected = [
        runtime.call(&script, "go", &[1.into()]),
        runtime.call(&script, "go", &[1.into(), 2.into()]),
        runtime.call(&script, "go", &["1".into(), "x".into()]),
        runtime.call(&script, "read", &[]),
        runtime.call(&script, "search", &[]),
        runtime.call(&script, "touch", &[]),
        runtime.call(&script, "missing", &[]),
        runtime.call(&foreign, "go", &[1.into(), "x".into()]),
    ];

    let messages: Vec<String> = rejected
        .iter()
        .map(|r| r.as_ref().unwrap_err().to_string())
        .collect();
    assert_eq!(
        messages,
        [
            "`go` takes 2 argument(s), but 1 were given",
            "argument `label` of `go` expects String, found Int",
            "argument `n` of `go` expects Int, found String",
            "`read` returns a Result, but `call` accepts only scalar results",
            "`search` returns an Option, but `call` accepts only scalar results",
            "the script has no function `touch`",
            "the script has no function `missing`",
            "the script was compiled by another runtime",
        ]
    );
    assert_eq!(*calls.borrow(), 0);
    assert_eq!(runtime.take_output(), "");
}

#[test]
fn host_function_mistakes_are_rejected_at_registration_or_compile_time() {
    let mut runtime = Runtime::new();
    let noop = || -> Result<(), String> { Ok(()) };
    runtime.register("noop", noop).unwrap();
    runtime
        .register("twice", |n: i32| -> Result<i32, String> { Ok(n * 2) })
        .unwrap();

    for name in ["", "two words", "if", "struct", "x//", "9lives"] {
        assert_eq!(
            runtime.register(name, noop),
            Err(RegisterError::InvalidName(name.into()))
        );
    }
    for name in ["print", "noop"] {
        assert_eq!(
            runtime.register(name, noop),
            Err(RegisterError::Taken(name.into()))
        );
    }

    let diagnostics = |source: &str| match runtime.compile(source) {
        Err(CompileError::Source(diagnostics)) => diagnostics
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        _ => panic!("expected source diagnostics for {source:?}"),
    };
    assert_eq!(
        diagnostics("fn twice(n: Int) -> Int {\n return n\n}"),
        ["1:4: error: `twice` is a host function and cannot be redefined"]
    );
    assert_eq!(
        diagnostics("fn f() -> Int {\n return twice(true)\n}"),
        ["2:15: error: argument `#1` of `twice` expects Int, found Bool"]
    );
    assert_eq!(
        diagnostics("fn f() -> Int {\n return noop()\n}"),
        ["2:9: error: `noop` returns no value, so its result cannot be used"]
    );
}

#[test]
fn rejected_source_is_reported_as_data_and_the_runtime_keeps_working() {
    let mut runtime = Runtime::new();

    let Err(CompileError::Source(diagnostics)) = runtime.compile("fn broken( {\n}") else {
        panic!("broken source must not compile");
    };
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].span, Span { line: 1, col: 12 });

    let script = runtime.compile("fn ok() -> Int {\n return 1\n}").unwrap();
    assert_eq!(runtime.call(&script, "ok", &[]).unwrap(), int(1));
}

#[test]
fn runtime_failures_are_returned_and_the_next_call_succeeds() {
    let mut runtime = Runtime::new();
    runtime
        .register("check", |n: i32| -> Result<i32, String> {
            if n < 0 {
                return Err(format!("{n} is negative"));
            }
            Ok(n)
        })
        .unwrap();
    let script = runtime
        .compile(
            r#"
fn run(n: Int, d: Int) -> Int {
    print(n)
    let checked = check(n)
    return checked / d
}
"#,
        )
        .unwrap();

    let host = runtime.call(&script, "run", &[(-1).into(), 1.into()]);
    let divide = runtime.call(&script, "run", &[1.into(), 0.into()]);
    let ok = runtime.call(&script, "run", &[6.into(), 3.into()]);

    match host.unwrap_err() {
        CallError::Host {
            function,
            message,
            span,
        } => {
            assert_eq!(
                (function.as_str(), message.as_str()),
                ("check", "-1 is negative")
            );
            assert_eq!(span, Span { line: 4, col: 19 });
        }
        other => panic!("expected a host error, got {other:?}"),
    }
    assert!(matches!(
        divide.unwrap_err(),
        CallError::Panic {
            message: "division by zero",
            span: Span { line: 5, col: 20 },
            ..
        }
    ));
    assert_eq!(ok.unwrap(), int(2));
    // Output before each failure is kept, not rolled back.
    assert_eq!(runtime.take_output(), "-1\n1\n6\n");
}

#[test]
fn runaway_loops_and_recursion_stop_deterministically() {
    let ticks = Rc::new(RefCell::new(0));
    let mut runtime = Runtime::new();
    let counter = Rc::clone(&ticks);
    runtime
        .register("tick", move || -> Result<bool, String> {
            *counter.borrow_mut() += 1;
            Ok(true)
        })
        .unwrap();
    let source = String::from(
        r#"
fn spin() {
    while tick() {
    }
}
fn forever() -> Int {
    return forever()
}
fn even(n: Int) -> Bool {
    if n == 0 {
        return true
    }
    return odd(n - 1)
}
fn odd(n: Int) -> Bool {
    if n == 0 {
        return false
    }
    return even(n - 1)
}
"#,
    );
    let script = runtime.compile(&source).unwrap();

    runtime.set_fuel(100);
    let first = runtime.call(&script, "spin", &[]);
    let first_ticks = ticks.replace(0);
    let second = runtime.call(&script, "spin", &[]);
    assert!(matches!(first, Err(CallError::OutOfFuel)));
    assert!(matches!(second, Err(CallError::OutOfFuel)));
    assert!(first_ticks > 0);
    assert_eq!(ticks.replace(0), first_ticks, "fuel must be deterministic");

    runtime.set_fuel(0);
    assert!(matches!(
        runtime.call(&script, "spin", &[]),
        Err(CallError::OutOfFuel)
    ));
    assert_eq!(*ticks.borrow(), 0);

    // The loop and its first iteration use both units before the condition runs.
    runtime.set_fuel(2);
    assert!(matches!(
        runtime.call(&script, "spin", &[]),
        Err(CallError::OutOfFuel)
    ));
    assert_eq!(*ticks.borrow(), 0);

    runtime.set_fuel(u64::MAX);
    assert!(matches!(
        runtime.call(&script, "forever", &[]),
        Err(CallError::Panic {
            message: "call depth limit exceeded",
            span: Span { line: 7, col: 12 },
            ..
        })
    ));
    // 10000 active calls, counting the entry call, is the limit.
    assert_eq!(
        runtime.call(&script, "even", &[9999.into()]).unwrap(),
        Some(false.into())
    );
    assert!(matches!(
        runtime.call(&script, "even", &[10000.into()]),
        Err(CallError::Panic {
            message: "call depth limit exceeded",
            ..
        })
    ));
}

#[test]
fn deep_recursion_through_nested_blocks_fits_a_default_thread_stack() {
    // Many nested blocks per call; with deep recursion this would overflow
    // a 2 MiB stack, Rust's default for spawned threads, if blocks or calls
    // recursed in Rust.
    let mut source = String::from("fn dive(n: Int) -> Int {\nif n == 0 {\nreturn 0\n}\n");
    source.push_str(&"if true {\n".repeat(120));
    source.push_str("return dive(n - 1) + 1\n");
    source.push_str(&"}\n".repeat(120));
    source.push_str("return -1\n}\n");

    let dive = std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(move || {
            let mut runtime = Runtime::new();
            runtime.set_fuel(10_000_000);
            let script = runtime.compile(&source).unwrap();
            runtime.call(&script, "dive", &[9999.into()]).unwrap()
        })
        .unwrap()
        .join()
        .unwrap();

    assert_eq!(dive, int(9999));
}

#[test]
fn parentheses_and_the_operator_around_them_share_the_nesting_limit() {
    // The function body and the returned expression use the first two levels.
    let nested = |parens: usize| {
        let source = format!(
            "fn f() -> Int {{ return 1 + {}2{} }}",
            "(".repeat(parens),
            ")".repeat(parens)
        );
        Runtime::new().compile(&source).map(|_| ())
    };
    assert!(nested(197).is_ok());
    assert!(matches!(nested(198), Err(CompileError::Source(_))));
}

/// Every kind of expression and statement that nests through functions of its own in the
/// compiler, as deep as the limit allows.
fn deepest_programs() -> impl Iterator<Item = (&'static str, String)> {
    let program = |body: String| {
        format!(
            "import std::text
struct S {{
    v: Int
}}
fn first(n: Option<Int>) -> Int {{ return 0 }}
fn of(s: &S) -> Int {{ return s.v }}
fn deep() {{
let m: Map<Int, Int> = Map()
let xs = [0]
let z = 0
{body}}}"
        )
    };
    let expressions = [
        ("Map#getOr(&m, 1, ", ")", 198),
        ("xs[", "]", 198),
        ("m[", "]", 198),
        ("Array#len(&[", "])", 99),
        ("first(Array#find(&xs, ", "))", 99),
        ("first(Map#get(&m, ", "))", 99),
        ("first(Some(", "))", 99),
        ("String#len(String#fromInt(", "))", 99),
        ("Float#round(Float#fromInt(", "))", 99),
        ("of(&S(v: ", "))", 99),
        ("Array#len(&text#split(\"a\", String#fromInt(", ")))", 66),
    ];
    let statements = [
        ("for i@ in 0..1 {\n", "}\n"),
        ("for x@ in &xs {\n", "}\n"),
        ("for k@, v@ in &m {\n", "}\n"),
        ("if let Some(v@) = Map#get(&m, 1) { z = 1 } else {\n", "}\n"),
    ];
    let expressions = expressions.into_iter().map(move |(open, close, n)| {
        let value = format!("{}0{}", open.repeat(n), close.repeat(n));
        (open, program(format!("z = {value}\n")))
    });
    let statements = statements.into_iter().map(move |(open, close)| {
        let opened: String = (0..198)
            .map(|i| open.replace('@', &i.to_string()))
            .collect();
        (
            open,
            program(format!("{opened}z = 2\n{}", close.repeat(198))),
        )
    });
    expressions.chain(statements)
}

#[test]
fn excessive_compiler_nesting_returns_diagnostics_without_aborting_the_host() {
    const CHILD_CASE: &str = "SUGU_COMPILE_NESTING_CHILD";
    if let Ok(case) = std::env::var(CHILD_CASE) {
        std::thread::Builder::new()
            .stack_size(2 << 20)
            .spawn(move || {
                let mut expression = match case.as_str() {
                    "invalid" => "missing",
                    "boolean" => "true",
                    _ => "1",
                }
                .to_owned();
                for _ in 0..70 {
                    expression = match case.as_str() {
                        "boolean" => format!("({expression}){}", " and true".repeat(70)),
                        "calls" => format!("id(({expression}){})", " + 1".repeat(70)),
                        _ => format!("({expression}){}", " + 1".repeat(70)),
                    };
                }
                if case == "syntax" {
                    expression.push_str(" + @");
                }
                let ty = if case == "boolean" { "Bool" } else { "Int" };
                let source = format!(
                    "fn id(n: Int) -> Int {{ return n }}\nfn run() -> {ty} {{ return {expression} }}"
                );
                let mut runtime = Runtime::new();
                let Err(CompileError::Source(diagnostics)) = runtime.compile(&source) else {
                    panic!("excessive nesting must return source diagnostics");
                };
                assert!(diagnostics[0].message.contains("nesting is too deep"));
                assert_eq!(diagnostics[0].span.line, 2);
                // Ordinary composite expressions still compile, and a rejected
                // script leaves the same runtime usable.
                let expression = format!("(1{}){}", " + 1".repeat(40), " + 1".repeat(40));
                let source = format!("fn ok() -> Int {{ return {expression} }}");
                let script = runtime.compile(&source).unwrap();
                assert_eq!(runtime.call(&script, "ok", &[]).unwrap(), int(81));
                // The deepest nesting the limit allows fits this stack too.
                let expression = format!("{}7{}", "id(".repeat(197), ")".repeat(197));
                let source = format!(
                    "fn id(n: Int) -> Int {{ return n }}\nfn deep() -> Int {{ return {expression} }}"
                );
                let script = runtime.compile(&source).unwrap();
                assert_eq!(runtime.call(&script, "deep", &[]).unwrap(), int(7));
                // So do values in strings, each of which takes two levels.
                let deep = |n| {
                    let text = format!("{}7{}", "\"\\(".repeat(n), ")\"".repeat(n));
                    runtime.compile(&format!("fn text() -> String {{ return {text} }}"))
                };
                let Err(CompileError::Source(diagnostics)) = deep(100) else {
                    panic!("100 strings must be too deep");
                };
                assert!(diagnostics[0].message.contains("nesting is too deep"));
                let script = deep(98).unwrap();
                let text = runtime.call(&script, "text", &[]).unwrap();
                assert_eq!(text, Some(Value::String("7".into())));
                // A single-statement arm may contain another match.
                let arms = "match &flag { On => ".repeat(196);
                let ends = " }".repeat(196);
                let source = format!(
                    "enum Flag {{ On }}\nfn nested() -> Int {{ let flag = Flag#On\n{arms}return 7{ends} }}"
                );
                let script = runtime.compile(&source).unwrap();
                assert_eq!(runtime.call(&script, "nested", &[]).unwrap(), int(7));
                if case == "calls" {
                    for (kind, source) in deepest_programs() {
                        // An overflow ends the process, so this says what caused it.
                        eprintln!("nesting `{kind}`");
                        runtime.compile(&source).unwrap();
                    }
                }
            })
            .unwrap()
            .join()
            .unwrap();
        return;
    }

    // Stack overflow aborts the whole process, so isolate each probe and
    // assert that the public API returns normally on an ordinary host stack.
    for case in ["arithmetic", "invalid", "boolean", "calls", "syntax"] {
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "excessive_compiler_nesting_returns_diagnostics_without_aborting_the_host",
                "--nocapture",
            ])
            .env(CHILD_CASE, case)
            .output()
            .unwrap();
        assert!(
            child.status.success(),
            "{case}: {}\n{}",
            String::from_utf8_lossy(&child.stdout),
            String::from_utf8_lossy(&child.stderr)
        );
    }
}

/// Set in the child process of `print_writes_to_runtime_output_not_stdout`.
const CHILD: &str = "SUGU_EMBED_STDOUT_CHILD";
const MARKER: &str = "printed-by-sugu";

#[test]
fn print_writes_to_runtime_output_not_stdout() {
    if std::env::var_os(CHILD).is_some() {
        let mut runtime = Runtime::new();
        let script = runtime
            .compile(&format!("fn shout() {{\n print(\"{MARKER}\")\n}}"))
            .unwrap();
        runtime.call(&script, "shout", &[]).unwrap();
        assert_eq!(runtime.take_output(), format!("{MARKER}\n"));
        return;
    }
    // Rerun just this test in a child process with capture off, so any
    // write to the process's stdout would reach the pipe read here.
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "print_writes_to_runtime_output_not_stdout",
            "--nocapture",
        ])
        .env(CHILD, "1")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&child.stdout);
    assert!(child.status.success(), "child failed:\n{stdout}");
    assert!(
        stdout.contains("1 passed"),
        "the child must run the test:\n{stdout}"
    );
    assert!(
        !stdout.contains(MARKER),
        "print leaked to stdout:\n{stdout}"
    );
}

#[test]
fn embedded_scripts_are_standalone() {
    let refusal = |source: &str| match Runtime::new().compile(source) {
        Err(CompileError::Source(errors)) => errors[0].to_string(),
        other => panic!("expected a source error, got {:?}", other.map(|_| ())),
    };
    let reason = "imports and exports need a package directory, not a single file; only `std::` modules work here";
    assert_eq!(
        refusal("import net::http\nfn f() {\n    http#get()\n}\n"),
        format!("1:8: error: {reason}")
    );
    assert_eq!(
        refusal("fn f() {\n}\nexport fn g() {\n}\n"),
        format!("3:1: error: {reason}")
    );
    assert_eq!(
        refusal("fn f() {\n    http#get()\n}\n"),
        "2:5: error: no import names a module `http`"
    );
}

/// The least fuel with which `go` in this script ends.
fn least_fuel(source: &str) -> u64 {
    least_fuel_up_to(source, 500)
}

fn least_fuel_up_to(source: &str, most: u64) -> u64 {
    let mut runtime = Runtime::new();
    let script = runtime.compile(source).unwrap();
    (0..most)
        .find(|fuel| {
            runtime.set_fuel(*fuel);
            runtime.call(&script, "go", &[]).is_ok()
        })
        .expect("the function ends")
}

fn list(count: usize, each: impl Fn(usize) -> String, between: &str) -> String {
    (0..count).map(each).collect::<Vec<_>>().join(between)
}

#[test]
fn copying_a_struct_costs_fuel_for_its_size() {
    let needed = |fields: usize, copy: &str| {
        let types = list(fields, |n| format!("f{n}: Int"), "\n");
        let values = list(fields, |n| format!("f{n}: 1"), ", ");
        least_fuel(&format!(
            "struct Big {{\n{types}\n}}\nmove struct Box {{\nbig: Big\nxs: Array<Int>\n}}\n\
             fn same(a: Big) -> Int {{ return a.f0 }}\n\
             fn go() -> Int {{\nlet a = Big({values})\nlet box = Box(big: a, xs: [])\n{copy}\nreturn 1\n}}",
        ))
    };
    for copy in ["let b = a", "same(a)", "let b = box.big"] {
        let one = needed(1, copy) - needed(1, "");
        for (fields, units) in [(8, 0), (9, 1), (16, 1), (17, 2), (100, 12)] {
            let cost = needed(fields, copy) - needed(fields, "");
            assert_eq!(cost - one, units, "{copy}: {fields} fields");
        }
    }
}

#[test]
fn copying_nested_structs_costs_fuel_for_every_level() {
    let needed = |depth: usize, copy: &str| {
        let types = list(
            depth,
            |n| format!("struct S{} {{\ninner: S{n}\n}}", n + 1),
            "\n",
        );
        let value = (1..=depth).fold("S0(inner: 1)".into(), |inner: String, n| {
            format!("S{n}(inner: {inner})")
        });
        least_fuel(&format!(
            "struct S0 {{\ninner: Int\n}}\n{types}\n\
             fn go() -> Int {{\nlet a = {value}\n{copy}\nreturn 1\n}}"
        ))
    };
    let cost = |depth| needed(depth, "let b = a") - needed(depth, "");
    for (depth, units) in [(7, 0), (8, 1), (30, 3)] {
        assert_eq!(cost(depth) - cost(0), units, "{depth} structs around one");
    }
}

#[test]
fn many_values_in_one_statement_cost_fuel() {
    for (count, units) in [(8, 0), (9, 1), (17, 2), (100, 12)] {
        let build = |count: usize| {
            let types = list(count, |n| format!("f{n}: Int"), "\n");
            let values = list(count, |n| format!("f{n}: 1"), ", ");
            format!(
                "struct Big {{\n{types}\n}}\nfn go() -> Int {{\nlet a = Big({values})\nreturn 1\n}}"
            )
        };
        let call = |count: usize| {
            let params = list(count, |n| format!("p{n}: Int"), ", ");
            let args = list(count, |_| "1".into(), ", ");
            format!("fn f({params}) {{}}\nfn go() -> Int {{\nf({args})\nreturn 1\n}}")
        };
        let print = |count: usize| {
            let args = list(count, |_| "1".into(), ", ");
            format!("fn go() -> Int {{\nprint({args})\nreturn 1\n}}")
        };
        for (what, source) in [
            ("a constructor", &build as &dyn Fn(usize) -> String),
            ("a call", &call),
            ("print", &print),
        ] {
            let cost = least_fuel(&source(count)) - least_fuel(&source(1));
            assert_eq!(cost, units, "{what} with {count} values");
        }
    }
}

#[test]
fn looking_up_a_key_costs_no_more_than_promised() {
    // docs/alpha.md: seven keys of 100 bytes cost at most 18 extra units.
    let script = |lookup: &str| {
        let fill = list(7, |n| format!("m[\"{n:0>100}\"] = {n}"), "\n");
        format!(
            "fn go() -> Int {{\nlet m: Map<String, Int> = Map()\n{fill}\n{lookup}\nreturn 1\n}}"
        )
    };
    let without = least_fuel_up_to(&script(""), 2_000);
    for n in 0..7 {
        let key = format!("{n:0>100}");
        let cost = least_fuel_up_to(&script(&format!("let x = m[\"{key}\"]")), 2_000) - without;
        // The search, and at most three statements around it.
        assert!((4..=18 + 3).contains(&cost), "key {n} costs {cost}");
    }
}

#[test]
fn a_map_sorts_every_value_that_can_leave_it() {
    let source = |floats: usize| {
        let fields: String = (0..floats).map(|i| format!("f{i}: Float\n")).collect();
        format!(
            "struct Big {{\n{fields}}}\nfn sorted(map: &mut Map<Int, Big>) {{\n\
             Map#sortBy(&mut map, by: .key)\n}}\nfn main() {{}}"
        )
    };
    let runtime = Runtime::new();
    runtime.compile(&source(511)).unwrap();
    // An option of this struct is larger than any type may be.
    let error = runtime.compile(&source(512)).err().unwrap().to_string();
    assert!(error.contains("Option takes 4104 bytes here"), "{error}");
}

#[test]
fn an_app_cannot_call_what_the_compiler_adds() {
    let mut runtime = Runtime::new();
    let source = "import std::json\nfn read(text: String) -> Result<Int, json::Error> {\n    \
        let all: Array<Int> = try json#decode(text)\n    \
        return Ok(Array#sum(&all))\n}";
    let script = runtime.compile(source).unwrap();
    for name in ["0peek", "0skipSpace", "0read0"] {
        let error = runtime.call(&script, name, &[]).unwrap_err();
        assert!(
            matches!(&error, CallError::UnknownFunction(found) if found == name),
            "{error:?}"
        );
    }
}

#[test]
fn rejected_json_values_release_their_storage_before_the_next_key() {
    let mut runtime = Runtime::new();
    let script = runtime
        .compile(
            r#"import std::json
fn count(text: String) -> Int {
    let data: Result<Map<String, Array<Int>>, json::Error> = json#decode(text)
    match move data {
        Ok(rows) => return Array#len(&rows["ok"]) + Array#len(&rows["bad"])
        Err(e) => return -1
    }
}"#,
        )
        .unwrap();
    // Either array fits along with the map and its keys. Both together don't.
    let items = "1,".repeat(511);
    let text = format!(r#"{{"bad":[{items}1,false],"ok":[{items}1],"bad":[]}}"#);
    runtime.set_heap_limit(768 * size_of::<sugu::interp::Value>());
    assert_eq!(
        runtime.call(&script, "count", &[text.into()]).unwrap(),
        int(512)
    );
}

#[test]
fn maps_count_toward_the_heap_limit_and_reuse_removed_entries() {
    let mut runtime = Runtime::new();
    let script = runtime
        .compile(
            "fn grow(n: Int) -> Int {\nlet m: Map<Int, Int> = Map()\n\
             for i in 0..n { m[i] = i }\nreturn Map#len(&m)\n}\n\
             fn churn(n: Int) -> Int {\nlet m: Map<Int, Int> = Map()\n\
             for i in 0..n {\nm[i] = i\nMap#remove(&mut m, i)\n}\nreturn Map#len(&m)\n}",
        )
        .unwrap();
    runtime.set_fuel(100_000_000);
    runtime.set_heap_limit(64 << 10);
    assert_eq!(
        runtime.call(&script, "grow", &[100.into()]).unwrap(),
        int(100)
    );
    let error = runtime.call(&script, "grow", &[10_000.into()]).unwrap_err();
    assert!(error.to_string().contains("out of memory"), "{error}");
    assert_eq!(
        runtime.call(&script, "churn", &[10_000.into()]).unwrap(),
        int(0)
    );
}

#[test]
fn a_host_decides_whether_a_script_gets_input() {
    let mut runtime = Runtime::new();
    let script = runtime
        .compile(
            "import std::input\nfn pure() -> Int { return 7 }\n\
             fn next() -> String {\nmatch input#line() {\nSome(line) => return line\nNone => return \"end\"\n}\n}\n\
             fn show() { print(\"before\")\nprintError(next()) }",
        )
        .unwrap();
    // Only the function that is called counts, and nothing of it runs.
    assert_eq!(runtime.call(&script, "pure", &[]).unwrap(), int(7));
    let refused = runtime.call(&script, "show", &[]).unwrap_err();
    assert!(
        matches!(&refused, CallError::MissingService { function, service }
        if function == "show" && service == "Input")
    );
    assert_eq!(runtime.take_output(), "");

    runtime.set_input(&b"a\nb\nc"[..]);
    runtime.call(&script, "show", &[]).unwrap();
    assert_eq!(runtime.take_output(), "before\n");
    assert_eq!(runtime.take_errors(), "a\n");
    // The next call goes on after the line that was read.
    for line in ["b", "c", "end", "end"] {
        let next = runtime.call(&script, "next", &[]).unwrap();
        assert_eq!(next, Some(Value::from(line)));
    }
}

#[test]
fn a_line_end_takes_no_memory() {
    let mut runtime = Runtime::new();
    let script = runtime
        .compile("import std::input\nfn go() { input#line() }")
        .unwrap();
    // One text of a byte, and the same bytes with either line end.
    let part = "x".repeat(65_535);
    let boundary = format!("{part}\r\n");
    for (limit, input) in [
        (97, "a\n"),
        (97, "a\r\n"),
        (0, "\n"),
        (0, "\r\n"),
        (65_535 + 96, &boundary),
    ] {
        runtime.set_heap_limit(limit);
        runtime.set_input(std::io::Cursor::new(input.to_string()));
        runtime.call(&script, "go", &[]).unwrap();
    }
    runtime.set_heap_limit(97);
    for input in ["ab\n", "a\r", "a\r\r\n"] {
        runtime.set_input(input.as_bytes());
        let error = runtime.call(&script, "go", &[]).unwrap_err();
        assert!(error.to_string().contains("out of memory"), "{input:?}");
    }
}

#[test]
fn reading_stops_at_the_heap_limit_even_if_input_never_ends() {
    let mut runtime = Runtime::new();
    runtime.set_heap_limit(10_000);
    for read in ["line", "all"] {
        let script = runtime
            .compile(&format!("import std::input\nfn go() {{ input#{read}() }}"))
            .unwrap();
        runtime.set_input(std::io::repeat(b'x'));
        let error = runtime.call(&script, "go", &[]).unwrap_err();
        assert!(error.to_string().contains("out of memory"), "{error}");
    }
}

#[test]
fn a_host_gives_files_after_the_rules_for_names() {
    use std::{cell::RefCell, rc::Rc};
    let mut runtime = Runtime::new();
    let script = runtime
        .compile(
            "import std::files\nfn go(name: String) -> String {\nmatch files#read(name) {\nOk(text) => return text\nErr(reason) => match reason {\nDisallowed => return \"disallowed\"\nMissing => return \"missing\"\nTooLarge => return \"too large\"\nelse => return \"else\"\n}\n}\n}",
        )
        .unwrap();
    let refused = runtime.call(&script, "go", &["a".into()]).unwrap_err();
    assert!(matches!(&refused, CallError::MissingService { service, .. } if service == "FileRead"));

    let asked = Rc::new(RefCell::new(Vec::new()));
    let log = asked.clone();
    runtime.set_files(move |name| {
        log.borrow_mut().push(name.to_string());
        match name {
            "a/b" => Ok("text".into()),
            "large" => Ok("x".repeat((64 << 20) + 1)),
            _ => Err(FileError::Missing),
        }
    });
    for (name, answer) in [
        ("a/b", "text"),
        ("large", "too large"),
        ("none", "missing"),
        ("../a", "disallowed"),
        ("a\0", "disallowed"),
        ("", "disallowed"),
    ] {
        let found = runtime.call(&script, "go", &[name.into()]).unwrap();
        assert_eq!(found, Some(answer.into()), "{name:?}");
    }
    // The host never hears of a name that isn't allowed.
    assert_eq!(*asked.borrow(), ["a/b", "large", "none"]);

    // The text counts like a line of input.
    runtime.set_heap_limit(4 + 95);
    let error = runtime.call(&script, "go", &["a/b".into()]).unwrap_err();
    assert!(error.to_string().contains("out of memory"), "{error}");
}

#[test]
fn a_host_writes_files_after_the_rules_for_names() {
    use std::{cell::RefCell, rc::Rc};
    use sugu::WriteError;
    let mut runtime = Runtime::new();
    let script = runtime
        .compile(
            "import std::files\nfn go(name: String) -> Result<Nothing, Int> {\n\
             match files#create(name, \"new\") {\nOk => {}\nErr(reason) => match reason {\n\
             AlreadyExists => return Err(1)\nDisallowed => return Err(2)\nelse => return Err(3)\n}\n}\n\
             match files#overwrite(\"log\", name) {\nOk => return Ok()\nErr(reason) => return Err(4)\n}\n}",
        )
        .unwrap();
    let go = |runtime: &mut Runtime, name: &str| -> Result<Result<(), i32>, CallError> {
        runtime.call_as(&script, "go", (name.to_string(),))
    };
    runtime.set_files(|_| Err(FileError::Missing));
    let refused = go(&mut runtime, "a").unwrap_err();
    assert!(
        matches!(&refused, CallError::MissingService { service, .. } if service == "FileWrite")
    );

    let asked = Rc::new(RefCell::new(Vec::new()));
    let log = asked.clone();
    runtime.set_writer(move |name, text, mode| {
        log.borrow_mut().push(format!("{mode:?} {name} {text}"));
        match name {
            "taken" => Err(WriteError::AlreadyExists),
            "broken" => Err(WriteError::Failed),
            _ => Ok(()),
        }
    });
    for (name, wanted) in [
        ("a/b", Ok(())),
        ("taken", Err(1)),
        ("../a", Err(2)),
        ("a\0", Err(2)),
        ("broken", Err(3)),
    ] {
        assert_eq!(go(&mut runtime, name).unwrap(), wanted, "{name:?}");
    }
    let asked = asked.take();
    assert_eq!(
        asked,
        [
            "Create a/b new",
            "Overwrite log a/b",
            "Create taken new",
            "Create broken new"
        ]
    );
}

#[test]
fn a_folder_on_disk_can_be_the_writer() {
    let folder = std::env::temp_dir().join(format!("sugu-writer-{}", std::process::id()));
    std::fs::create_dir(&folder).unwrap();
    let mut runtime = Runtime::new();
    let disk = sugu::Folder::open(&folder).unwrap();
    runtime.set_writer(move |name, text, mode| disk.write(name, text, mode));
    let script = runtime
        .compile("import std::files\nfn go() -> Bool {\nmatch files#create(\"a\", \"text\") {\nOk => return true\nErr(e) => return false\n}\n}")
        .unwrap();
    let done: Vec<bool> = [(); 2]
        .map(|()| runtime.call_as(&script, "go", ()).unwrap())
        .into();
    assert_eq!(done, [true, false]);
    assert_eq!(std::fs::read_to_string(folder.join("a")).unwrap(), "text");

    // Names that the hidden files could have themselves.
    let disk = sugu::Folder::open(&folder).unwrap();
    for n in 0..20 {
        let name = format!(".sugu-{}-{n}", std::process::id());
        assert_eq!(disk.write(&name, "text", sugu::WriteMode::Create), Ok(()));
        assert_eq!(std::fs::read_to_string(folder.join(name)).unwrap(), "text");
    }
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn decimal_numbers_cross_and_stay_finite() {
    let mut runtime = Runtime::new();
    runtime
        .register("odd", |n: i32| -> Result<f64, String> {
            Ok([f64::INFINITY, f64::NAN, -0.0, 0.1][n as usize])
        })
        .unwrap();
    let script = runtime
        .compile(
            "fn half(x: Float) -> Float { return x / 2.0 }\n\
             fn shown(x: Float) -> String { return String#fromFloat(x) }\n\
             fn inside(x: Option<Float>) -> Result<Float, Float> {\n\
             match x {\nSome(n) => return Ok(n * -0.0)\nNone => return Err(1.5)\n}\n}\n\
             fn from(n: Int) -> Float { return odd(n) }",
        )
        .unwrap();
    assert_eq!(
        runtime.call(&script, "half", &[3.0.into()]).unwrap(),
        Some(Value::Float(1.5))
    );
    let half: f64 = runtime.call_as(&script, "half", (1e-3,)).unwrap();
    assert_eq!(half, 0.0005);
    for odd in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN] {
        let wanted = "argument `x` of `half` has a number that isn't finite";
        let error = runtime.call(&script, "half", &[odd.into()]).unwrap_err();
        assert!(matches!(error, CallError::Arguments(message) if message == wanted));
        let error = runtime.call_as::<Result<f64, f64>>(&script, "inside", (Some(odd),));
        assert!(matches!(error, Err(CallError::Arguments(_))));
    }
    // No side sees the sign of a zero.
    let shown = runtime.call(&script, "shown", &[(-0.0).into()]).unwrap();
    assert_eq!(shown, Some(Value::String("0.0".into())));
    let zero = runtime.call_as::<Result<f64, f64>>(&script, "inside", (Some(2.0),));
    assert!(zero.unwrap().unwrap().is_sign_positive());
    assert_eq!(
        runtime
            .call_as::<Result<f64, f64>>(&script, "inside", (None::<f64>,))
            .unwrap(),
        Err(1.5)
    );
    for (n, wanted) in [(2, Ok(0.0)), (3, Ok(0.1)), (0, Err(())), (1, Err(()))] {
        let result = runtime.call_as::<f64>(&script, "from", (n,));
        if let Err(CallError::Host { message, .. }) = &result {
            assert_eq!(message, "gave a number that isn't finite");
        }
        assert_eq!(result.map_err(|_| ()), wanted);
    }
}

#[test]
fn a_host_decides_what_a_program_is() {
    let mut runtime = Runtime::new();
    let script = runtime
        .compile(
            "import std::process\nfn go(name: String, arg: String) -> Result<String, Int> {\n\
             match process#run(name, [arg, \"\"]) {\nOk(ran) => return Ok(ran.stdout + ran.stderr + String#fromInt(ran.status))\n\
             Err(reason) => match reason {\nNotAllowed => return Err(1)\nBadArgument => return Err(2)\nelse => return Err(3)\n}\n}\n}",
        )
        .unwrap();
    let go =
        |runtime: &mut Runtime, name: &str, arg: &str| -> Result<Result<String, i32>, CallError> {
            runtime.call_as(&script, "go", (name.to_string(), arg.to_string()))
        };
    let refused = go(&mut runtime, "a", "").unwrap_err();
    assert!(matches!(&refused, CallError::MissingService { service, .. } if service == "Programs"));
    runtime.set_programs(|name, args| match name {
        name if name.starts_with("echo") => Ok(sugu::Ran {
            status: -9,
            stdout: args.join("|"),
            stderr: "!".into(),
        }),
        "broken" => Err(sugu::RunError::Failed),
        _ => Err(sugu::RunError::NotAllowed),
    });
    for (name, arg, wanted) in [
        ("echo", "a b", Ok("a b|!-9".to_string())),
        ("broken", "", Err(3)),
        ("sh", "", Err(1)),
        // The host never sees a NUL.
        ("echo", "a\0b", Err(2)),
        ("echo\0", "", Err(1)),
    ] {
        assert_eq!(
            go(&mut runtime, name, arg).unwrap(),
            wanted,
            "{name} {arg:?}"
        );
    }
}

#[test]
fn a_host_lists_folders_with_a_function_of_its_own() {
    use sugu::{Entry, EntryKind, ListError};
    let mut runtime = Runtime::new();
    let script = runtime
        .compile(
            "import std::files\nfn go(folder: String) -> Result<String, String> {\n\
             match files#list(folder) {\nOk(entries) => {\nlet all = \"\"\n\
             for entry in &entries { all += entry.name + \";\" }\nreturn Ok(all)\n}\n\
             Err(reason) => match reason {\nNotAFolder => return Err(\"no folder\")\n\
             BadName => return Err(\"bad name\")\nFailed => return Err(\"failed\")\n\
             else => return Err(\"other\")\n}\n}\n}",
        )
        .unwrap();
    let go = |runtime: &mut Runtime, folder: &str| -> Result<String, String> {
        runtime
            .call_as(&script, "go", (folder.to_string(),))
            .unwrap()
    };
    runtime.set_files(|name| Ok(name.into()));
    assert_eq!(go(&mut runtime, "."), Err("failed".into()));
    let entry = |name: &str| Entry {
        name: name.into(),
        kind: EntryKind::File,
    };
    runtime.set_lister(move |name| match name {
        "." => Ok(vec![entry("b"), entry("B"), entry("a")]),
        "a" => Err(ListError::NotAFolder),
        // A host can't smuggle a path in.
        "wrong" => Ok(vec![entry("x"), entry("../y")]),
        _ => panic!("asked for {name}"),
    });
    assert_eq!(go(&mut runtime, "."), Ok("B;a;b;".into()));
    assert_eq!(go(&mut runtime, "a"), Err("no folder".into()));
    assert_eq!(go(&mut runtime, "wrong"), Err("bad name".into()));
    assert_eq!(go(&mut runtime, "../a"), Err("other".into()));
}

#[test]
fn recursion_without_a_loop_can_be_cancelled() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::{thread, time::Duration};

    let mut rt = Runtime::new();
    let script = rt
        .compile(
            "
fn fib(n: Int) -> Int {
    if n < 2 { return n }
    return fib(n - 1) + fib(n - 2)
}",
        )
        .unwrap();
    rt.set_fuel(10_000_000);
    let stop = Arc::new(AtomicBool::new(false));
    rt.set_stop(Some(stop.clone()));
    let cancel = thread::spawn(move || {
        thread::sleep(Duration::from_millis(5));
        stop.store(true, Ordering::Relaxed);
    });
    let result = rt.call(&script, "fib", &[40.into()]);
    cancel.join().unwrap();
    assert!(matches!(result, Err(CallError::Cancelled)), "{result:?}");
    rt.set_stop(None);
    assert_eq!(
        rt.call(&script, "fib", &[5.into()]).unwrap(),
        Some(5.into())
    );
}

#[test]
fn a_cancelled_read_does_not_resume_the_script() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    let mut rt = Runtime::new();
    let stop = Arc::new(AtomicBool::new(false));
    rt.set_stop(Some(stop.clone()));
    rt.set_files(move |_| {
        stop.store(true, Ordering::Relaxed);
        Ok("late".into())
    });
    let script = rt
        .compile(
            r#"
import std::files
fn read() -> String {
    match files#read("a") {
        Ok(text) => return text
        Err(reason) => return "missing"
    }
}"#,
        )
        .unwrap();
    assert!(matches!(
        rt.call(&script, "read", &[]),
        Err(CallError::Cancelled)
    ));
}
