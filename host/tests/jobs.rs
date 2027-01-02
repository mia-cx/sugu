use std::cell::Cell;
use std::rc::Rc;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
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

#[test]
fn the_host_chooses_when_to_start_and_whether_to_finish() {
    let owner = std::thread::current().id();
    let mut runtime = Runtime::new();
    let saved = Rc::new(Cell::new(0));
    let seen = saved.clone();
    runtime
        .module("host::editor", "fn save(n: Int)")
        .bind("save", move |n: i32| {
            assert_eq!(owner, std::thread::current().id());
            seen.set(n);
        })
        .register()
        .unwrap();
    runtime
        .register("double", |n: i32| -> Result<i32, String> { Ok(n * 2) })
        .unwrap();
    let source = r#"
import std::jobs as tasks
import host::editor
import std::input
fn request(n: Int) needs {Input, Jobs} {
    if n > 0 { tasks#start(then: save, with: n, run: compute) }
}
fn compute(n: Int) -> Array<Int> { return [n + 1] }
fn save(xs: Array<Int>) {
    print(input#all())
    editor#save(double(xs[0]))
}
"#;
    rejected(
        &runtime,
        &source.replace("Input, Jobs", "Jobs"),
        "needs Input",
    );
    rejected(
        &runtime,
        &source.replace("return [n", "editor#save(n)\n return [n"),
        "compute → editor#save",
    );
    let script = runtime.compile(source).unwrap();
    assert!(
        matches!(runtime.submit(&script, "request", (1,)), Err(CallError::MissingService {service, ..}) if service == "Input")
    );
    runtime.set_input("hello".as_bytes());
    assert!(runtime.submit(&script, "request", (0,)).unwrap().is_none());
    // Later registrations cannot change the program or hide its local functions.
    runtime
        .register("compute", || -> Result<(), String> { panic!() })
        .unwrap();
    let submit = |r: &mut Runtime| r.submit(&script, "request", (3,)).unwrap().unwrap();
    drop(submit(&mut runtime));
    let work = |r: &mut Runtime| submit(r).start().unwrap().join().unwrap();
    drop(work(&mut runtime));
    assert!(matches!(
        work(&mut runtime).finish::<()>(&mut Runtime::new()),
        Err(CallError::ForeignScript)
    ));
    assert!(matches!(
        work(&mut runtime).finish::<i32>(&mut runtime),
        Err(CallError::Arguments(_))
    ));
    let done = work(&mut runtime);
    assert_eq!(saved.get(), 0);
    done.finish::<()>(&mut runtime).unwrap();
    assert_eq!(saved.get(), 8);
    assert_eq!(runtime.take_output(), "hello\n");
}

#[test]
fn cancelled_and_stale_jobs_cannot_finish_and_the_input_can_return() {
    let mut r = Runtime::new();
    let s = r
        .compile(&PREVIEW.replace(
            "fn ready(row: Array<Int>) -> Array<Int> {",
            "fn ready(row: Array<Int>) -> Array<Int> {\n print(1)",
        ))
        .unwrap();
    let submit = |r: &mut Runtime| r.submit(&s, "preview", (vec![8, 6],)).unwrap().unwrap();
    let old = Arc::new(AtomicBool::new(false));
    r.set_stop(Some(old.clone()));
    let job = submit(&mut r);
    old.store(true, Ordering::Relaxed);
    assert!(matches!(job.start(), Err(CallError::Cancelled)));

    let flag = Arc::new(AtomicBool::new(false));
    r.set_stop(Some(flag.clone()));
    let done = submit(&mut r).start().unwrap().join().unwrap();
    r.set_stop(None);
    flag.store(true, Ordering::Relaxed);
    assert!(matches!(
        done.finish::<Vec<i32>>(&mut r),
        Err(CallError::Cancelled)
    ));
    let running = submit(&mut r).start().unwrap();
    while !running.is_finished() {
        std::thread::yield_now();
    }
    running.stop();
    assert!(matches!(running.join(), Err(CallError::Cancelled)));
    assert_eq!(r.take_output(), "");

    let done = submit(&mut r).start().unwrap().join().unwrap();
    r.set_stop(Some(old));
    assert_eq!(done.finish::<Vec<i32>>(&mut r).unwrap(), [4, 3]);
    assert_eq!(r.take_output(), "1\n");
    assert!(matches!(
        r.submit(&s, "preview", (vec![1],)),
        Err(CallError::Cancelled)
    ));
}

#[test]
fn stopping_or_dropping_a_running_worker_sets_the_original_flag() {
    let mut r = Runtime::new();
    r.set_fuel(u64::MAX);
    let source = PREVIEW.replace("for n in &mut row { n /= 2 }", "while true { continue }");
    let plain = r.compile(&source).unwrap();
    let fast = r.compile_entry(&source, "preview").unwrap();
    for s in [&plain, &fast] {
        for join in [true, false] {
            let stop = Arc::new(AtomicBool::new(false));
            r.set_stop(Some(stop.clone()));
            let running = r
                .submit(s, "preview", (vec![2],))
                .unwrap()
                .unwrap()
                .start()
                .unwrap();
            // Give the worker a chance to enter the loop before asking it to stop.
            std::thread::sleep(std::time::Duration::from_millis(5));
            if join {
                running.stop();
                assert!(matches!(running.join(), Err(CallError::Cancelled)));
            } else {
                drop(running);
            }
            assert!(stop.load(Ordering::Relaxed));
        }
    }
}

#[test]
fn each_failure_reaches_the_host_at_the_step_that_caused_it() {
    let mut r = Runtime::new();
    let source = r#"
import std::jobs
fn request(n: Int) {
    jobs#start(run: work, with: n, then: show)
    if n == 1 { print(1 / 0) }
    if n == 2 { jobs#start(run: work, with: n, then: show) }
}
fn work(n: Int) -> Int { return 12 / (n - 3) }
fn show(n: Int) -> Int { return 6 / (n - 12) }
"#;
    let s = r.compile(source).unwrap();
    let submit = |r: &mut Runtime, n: i32| r.submit(&s, "request", (n,));
    assert!(matches!(submit(&mut r, 1), Err(CallError::Panic { .. })));
    assert!(
        matches!(submit(&mut r, 2), Err(CallError::Host {function, ..}) if function == "jobs#start")
    );
    let run = |r: &mut Runtime, n| submit(r, n).unwrap().unwrap().start().unwrap().join();
    assert!(matches!(run(&mut r, 3), Err(CallError::Panic { .. })));
    assert!(matches!(
        run(&mut r, 4).unwrap().finish::<i32>(&mut r),
        Err(CallError::Panic { .. })
    ));
    assert_eq!(run(&mut r, 5).unwrap().finish::<i32>(&mut r).unwrap(), -1);
}

#[test]
fn the_three_calls_and_transfers_spend_one_fuel_budget() {
    let mut r = Runtime::new();
    let s = r
        .compile(&PREVIEW.replace("for n in &mut row { n /= 2 }", ""))
        .unwrap();
    // Each input or transfer of this row costs 100. No one step uses 250.
    for (fuel, stage) in [(150, "submit"), (350, "run"), (550, "then"), (650, "done")] {
        r.set_fuel(fuel);
        let job = r.submit(&s, "preview", (vec![8; 100],));
        if stage == "submit" {
            assert!(matches!(job, Err(CallError::OutOfFuel)));
            continue;
        }
        r.set_fuel(u64::MAX);
        let done = job.unwrap().unwrap().start().unwrap().join();
        if stage == "run" {
            assert!(matches!(done, Err(CallError::OutOfFuel)));
            continue;
        }
        let result = done.unwrap().finish::<Vec<i32>>(&mut r);
        if stage == "then" {
            assert!(matches!(result, Err(CallError::OutOfFuel)));
        } else {
            assert_eq!(result.unwrap(), [8; 100]);
        }
    }
}

#[test]
fn queued_and_in_transit_arrays_count_until_their_storage_is_released() {
    let mut r = Runtime::new();
    let size = sugu::interp::memory(&sugu::ir::Ty::Int) * 100;
    let source = PREVIEW.replace(
        "then: ready)",
        "then: ready)
        let other: Array<Int> = []
        for i in 0..60 { Array#push(&mut other, i) }",
    );
    let s = r.compile(&source).unwrap();
    for limit in [size, size * 3 / 2] {
        r.set_heap_limit(limit);
        assert!(matches!(
            r.submit(&s, "preview", (vec![2; 100],)),
            Err(CallError::Panic {
                message: "out of memory",
                ..
            })
        ));
    }
    let s = r.compile(PREVIEW).unwrap();
    r.set_heap_limit(size);
    assert!(matches!(
        r.submit(&s, "preview", (vec![2; 100],)),
        Err(CallError::Panic {
            message: "out of memory",
            ..
        })
    ));
    r.set_heap_limit(size + 400);
    let queued = r.submit(&s, "preview", (vec![2; 100],)).unwrap().unwrap();
    r.set_heap_limit(1);
    let done = queued.start().unwrap().join().unwrap();
    assert_eq!(done.finish::<Vec<i32>>(&mut r).unwrap(), [1; 100]);
}

#[test]
fn the_host_can_still_cancel_after_the_last_check() {
    let mut r = Runtime::new();
    let script = r.compile(PREVIEW).unwrap();
    let mut picture = vec![10];
    for quit in [true, false] {
        let stop = Arc::new(AtomicBool::new(false));
        r.set_stop(Some(stop.clone()));
        let queued = r.submit(&script, "preview", (vec![8],)).unwrap().unwrap();
        let done = queued.start().unwrap().join().unwrap();
        let draft = done.finish::<Vec<i32>>(&mut r).unwrap();
        if quit {
            stop.store(true, Ordering::SeqCst);
        }
        if stop
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            picture = draft;
        }
        assert_eq!(picture, [if quit { 10 } else { 4 }]);
    }
}

#[test]
fn only_the_named_submitter_can_request_generated_work() {
    let mut r = Runtime::new();
    let source = format!("{PREVIEW}\nfn other(row: Array<Int>) {{ preview(move row) }}");
    for (entry, submitter, generated) in [
        (None, "preview", false),
        (Some("halve"), "preview", false),
        (Some("preview"), "other", false),
        (Some("other"), "preview", false),
        (Some("preview"), "preview", true),
        (Some("other"), "other", true),
    ] {
        let s = match entry {
            Some(name) => r.compile_entry(&source, name),
            None => r.compile(&source),
        }
        .unwrap();
        assert_eq!(s.generated(), cfg!(generator) && entry == Some("halve"));
        let job = r.submit(&s, submitter, (vec![-9, 6],)).unwrap().unwrap();
        let done = job.start().unwrap().join().unwrap();
        assert_eq!(done.generated(), cfg!(generator) && generated);
        assert_eq!(done.finish::<Vec<i32>>(&mut r).unwrap(), [-4, 3]);
    }
}

#[test]
fn selecting_the_worker_happens_after_submission_and_can_fall_back() {
    let mut r = Runtime::new();
    let source = r#"
import std::jobs
fn request(n: Int) {
    if n > 0 {
        jobs#start(run: fast, with: n, then: show)
    } else {
        jobs#start(run: slow, with: n, then: show)
    }
}
fn fast(n: Int) -> Array<Int> { return [12 / (n - 1)] }
fn slow(n: Int) -> Array<Int> {
    let row = [n]
    return Array#copy(&row)
}
fn show(row: Array<Int>) -> Int { return row[0] }
"#;
    let s = r.compile_entry(source, "request").unwrap();
    let run = |r: &mut Runtime, n: i32| {
        r.submit(&s, "request", (n,))
            .unwrap()
            .unwrap()
            .start()
            .unwrap()
            .join()
    };
    assert!(matches!(
        run(&mut r, 1),
        Err(CallError::Panic {
            message: "division by zero",
            span: sugu::Span { line: 10, .. },
            ..
        })
    ));
    for (n, expected) in [(0, 0), (3, 6), (-2, -2)] {
        let done = run(&mut r, n).unwrap();
        assert_eq!(done.generated(), cfg!(generator) && n > 0);
        assert_eq!(done.finish::<i32>(&mut r).unwrap(), expected);
    }
}

#[test]
fn generated_jobs_charge_for_export_before_finishing() {
    let mut r = Runtime::new();
    let source = r#"
import std::jobs
fn request(n: Int) { jobs#start(run: fill, with: n, then: show) }
fn fill(n: Int) -> Array<Int> {
    let row: Array<Int> = []
    for i in 0..n { Array#push(&mut row, i) }
    return move row
}
fn show(row: Array<Int>) -> Int { return row[3] }
"#;
    let plain = r.compile(source).unwrap();
    let fast = r.compile_entry(source, "request").unwrap();
    let run = |r: &mut Runtime, generated: bool| {
        let s = if generated { &fast } else { &plain };
        let here = |stage, error: CallError| (stage, error.to_string());
        let job = r
            .submit(s, "request", (4,))
            .map_err(|e| here("submit", e))?
            .unwrap();
        let done = job.start().unwrap().join().map_err(|e| here("run", e))?;
        assert_eq!(done.generated(), generated && cfg!(generator));
        done.finish::<i32>(r).map_err(|e| here("then", e))
    };
    let mut saw_completion_fail = false;
    for fuel in 0..=80 {
        r.set_fuel(fuel);
        let reference = run(&mut r, false);
        saw_completion_fail |= matches!(reference, Err(("then", _)));
        assert_eq!(reference, run(&mut r, true), "fuel {fuel}");
    }
    assert!(saw_completion_fail);
    assert_eq!(run(&mut r, true), Ok(3));
    let capacity = 4 * sugu::interp::memory(&sugu::ir::Ty::Int);
    for heap in [capacity - 1, capacity, capacity + 15, capacity + 16] {
        r.set_heap_limit(heap);
        let result = run(&mut r, true);
        assert_eq!(result, run(&mut r, false), "heap {heap}");
        if heap < capacity + 16 {
            assert!(matches!(result, Err(("run", _))));
        } else {
            assert_eq!(result, Ok(3));
        }
    }
}
