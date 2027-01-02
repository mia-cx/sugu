use sugu::{CallError, Runtime};

const PREVIEW: &str = r#"
import std::jobs
fn preview(row: Array<Int>) needs {Jobs} {
    jobs#start(run: halve, with: move row, then: ready)
}
fn halve(row: Array<Int>) -> Array<Int> {
    for n in &mut row { n /= 2 }
    return move row
}
fn ready(row: Array<Int>) -> Array<Int> {
    return move row
}
"#;

fn rejected(runtime: &Runtime, source: &str, wanted: &str) {
    let error = runtime.compile(source).err().expect("must be refused");
    assert!(
        error.to_string().contains(wanted),
        "expected {wanted} in {error}"
    );
}

#[test]
fn jobs_require_a_host_and_two_named_functions_that_agree() {
    let mut runtime = Runtime::new();
    let script = runtime.compile(PREVIEW).unwrap();
    assert!(
        matches!(runtime.call_as::<()>(&script, "preview", (vec![8],)), Err(CallError::MissingService {service, ..}) if service == "Jobs")
    );
    for (from, to, wanted) in [
        ("run: halve", "halve", "jobs#start"),
        ("run: halve", "run: halve()", "name of a function"),
        ("then: ready", "then: missing", "no function"),
        ("with: move row", "with: &row", "by value"),
        ("with: move row", "with: row", "move"),
        ("halve(row: ", "halve(row: &", "by value"),
        ("ready(row: Array<Int>)", "ready(row: Int)", "must take"),
        ("Array<Int>", "Array<Float>", "Int or Array<Int>"),
        ("needs {Jobs}", "needs {Input}", "needs Jobs"),
        (
            "then: ready)",
            "then: ready)\n print(Array#len(&row))",
            "moved",
        ),
    ] {
        rejected(&runtime, &PREVIEW.replace(from, to), wanted);
    }
}

#[test]
fn a_worker_error_shows_the_path_even_through_recursion() {
    let mut runtime = Runtime::new();
    runtime
        .register("log", |_: i32| -> Result<(), String> { Ok(()) })
        .unwrap();
    for (effect, name) in [
        ("print(x)", "print"),
        ("printError(x)", "printError"),
        ("log(x)", "log"),
        ("input#all()", "input#all"),
    ] {
        let source = format!(
            "import std::input\n{PREVIEW}\nfn show(x: Int) {{ if x > 0 {{ next(x - 1) }} else {{ {effect} }} }}\nfn next(x: Int) {{ show(x) }}"
        );
        rejected(
            &runtime,
            &source.replace("for n in", "next(2)\n for n in"),
            &format!("halve → next → show → {name}"),
        );
    }
    for callback in ["halve", "ready"] {
        let start = format!("fn {callback}(row: Array<Int>) -> Array<Int> {{");
        let s = PREVIEW.replace(&start, &format!("{start}\n preview([1])"));
        rejected(&runtime, &s, &format!("{callback} → preview → jobs#start"));
    }
}
