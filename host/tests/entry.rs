//! An app can request machine code without changing a script's results or limits.
use sugu::{CallError, Runtime, Script};

#[test]
fn the_entry_owns_its_arguments_and_recovers_after_a_failed_call() {
    let source = "
fn divide(xs: Array<Int>, n: Int) -> Array<Int> {
    xs[0] = xs[0] / n
    return move xs
}
fn edit(a: Array<Int>, b: Array<Int>, n: Int, extra: Int) -> Array<Int> {
    Array#push(&mut a, b[0] + extra)
    return divide(move a, n)
}";
    let mut rt = Runtime::new();
    let script = rt.compile_entry(source, "edit").unwrap();
    assert_eq!(script.generated(), cfg!(generator));
    let call =
        |rt: &mut Runtime, n| rt.call_as::<Vec<i32>>(&script, "edit", (vec![-12], vec![7], n, -10));
    assert!(matches!(
        call(&mut rt, 0),
        Err(CallError::Panic {
            message: "division by zero",
            span: sugu::Span { line: 3, .. },
            ..
        })
    ));
    assert_eq!(call(&mut rt, 3).unwrap(), [-4, -3]);
    assert!(matches!(
        rt.call_as::<i32>(&script, "edit", (vec![2], vec![3], 1, 2)),
        Err(CallError::Arguments(_))
    ));
    assert!(matches!(
        Runtime::new().call_as::<Vec<i32>>(&script, "edit", (vec![2], vec![3], 1, 2)),
        Err(CallError::ForeignScript)
    ));
}

#[test]
fn every_budget_stops_at_the_same_step_as_the_interpreter() {
    let source = "
fn ratio(n: Int) -> Int { return 12 / n }
fn apply(xs: Array<Int>, n: Int) -> Array<Int> {
    let out: Array<Int> = []
    for i in 0..Array#len(&xs) {
        if i == 1 { continue }
        Array#push(&mut out, xs[i] + ratio(n))
    }
    return move out
}";
    let mut rt = Runtime::new();
    let reference = rt.compile(source).unwrap();
    assert!(!reference.generated());
    let script = rt.compile_entry(source, "apply").unwrap();
    assert_eq!(script.generated(), cfg!(generator));
    let run = |rt: &mut Runtime, script: &Script, n| {
        rt.call_as::<Vec<i32>>(script, "apply", (vec![1, 2, 3], n))
            .map_err(|error| error.to_string())
    };
    // Sweep across the charges for import, the first and later iterations,
    // a call that can panic, growth of the output and the final export.
    for n in [0, 2] {
        for fuel in 0..=100 {
            rt.set_fuel(fuel);
            assert_eq!(
                run(&mut rt, &script, n),
                run(&mut rt, &reference, n),
                "fuel {fuel}, divisor {n}"
            );
        }
    }
    assert_eq!(run(&mut rt, &script, 2).unwrap(), [7, 9]);
    let item = sugu::interp::memory(&sugu::ir::Ty::Int);
    rt.set_fuel(u64::MAX);
    for heap in [0, 3 * item - 1, 3 * item, 5 * item - 1, 5 * item] {
        rt.set_heap_limit(heap);
        assert_eq!(
            run(&mut rt, &script, 2),
            run(&mut rt, &reference, 2),
            "heap {heap}"
        );
    }
    assert_eq!(run(&mut rt, &script, 2).unwrap(), [7, 9]);
}

#[test]
fn a_runaway_loop_keeps_neither_its_rows_nor_the_next_calls_budget() {
    let mut rt = Runtime::new();
    let script = rt
        .compile_entry(
            "
fn run(xs: Array<Int>, n: Int) -> Array<Int> {
    while n == 1 {}
    while n == 2 { continue }
    return move xs
}",
            "run",
        )
        .unwrap();
    assert_eq!(script.generated(), cfg!(generator));
    rt.set_fuel(100);
    for n in [1, 2] {
        assert!(matches!(
            rt.call_as::<Vec<i32>>(&script, "run", (vec![5], n)),
            Err(CallError::OutOfFuel)
        ));
    }
    // Import costs one. The first statement must see 2^32, not a truncated zero.
    rt.set_fuel((1 << 32) + 1);
    assert_eq!(
        rt.call_as::<Vec<i32>>(&script, "run", (vec![5], 0))
            .unwrap(),
        [5]
    );
}

#[test]
fn unrelated_host_calls_do_not_prevent_generation() {
    use std::{cell::Cell, rc::Rc};
    let mut rt = Runtime::new();
    let calls = Rc::new(Cell::new(0));
    let seen = calls.clone();
    rt.register("tick", move || -> Result<(), String> {
        seen.set(seen.get() + 1);
        Ok(())
    })
    .unwrap();
    let source = "
fn echo(xs: Array<Int>) -> Array<Int> { return move xs }
fn save() -> Array<Int> {
    tick()
    return [1]
}
fn again(n: Int) -> Array<Int> {
    if n == 0 { return [7] }
    return again(n - 1)
}
fn copy(xs: Array<Int>) -> Array<Int> { return Array#copy(&xs) }";
    let script = rt.compile_entry(source, "echo").unwrap();
    assert_eq!(script.generated(), cfg!(generator));
    assert_eq!(rt.call_as::<Vec<i32>>(&script, "save", ()).unwrap(), [1]);
    assert_eq!(calls.get(), 1);
    for name in ["save", "again", "copy", "missing"] {
        assert!(
            !rt.compile_entry(source, name).unwrap().generated(),
            "{name}"
        );
    }
    let script = rt.compile_entry(source, "again").unwrap();
    assert_eq!(
        rt.call_as::<Vec<i32>>(&script, "again", (4000,)).unwrap(),
        [7]
    );
}

#[test]
fn a_long_chain_of_calls_uses_the_interpreter_on_an_app_thread() {
    std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(|| {
            // The first branch visits the shared leaf before the much deeper path.
            let mut source = String::from("fn leaf() -> Array<Int> { return [7] }\n");
            for i in 1..=15 {
                let prev = if i == 1 {
                    "leaf".to_string()
                } else {
                    format!("step{}", i - 1)
                };
                source.push_str(&format!(
                    "fn step{i}() -> Array<Int> {{ return {prev}() }}\n"
                ));
            }
            source.push_str(
                "fn choose(n: Int) -> Array<Int> {
            if n == 0 { return leaf() }
            return step15()
        }",
            );
            let mut rt = Runtime::new();
            let short = rt.compile_entry(&source, "step15").unwrap();
            assert_eq!(short.generated(), cfg!(generator));
            assert_eq!(rt.call_as::<Vec<i32>>(&short, "step15", ()).unwrap(), [7]);
            let deep = rt.compile_entry(&source, "choose").unwrap();
            assert!(!deep.generated());
            assert_eq!(rt.call_as::<Vec<i32>>(&deep, "choose", (1,)).unwrap(), [7]);
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn the_host_can_stop_a_loop_and_reuse_its_script() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::{thread, time::Duration};

    let source = "
fn inner(xs: Array<Int>, n: Int) -> Array<Int> {
    while n == 1 {}
    while n == 2 { continue }
    return move xs
}
fn outer(xs: Array<Int>, n: Int) -> Array<Int> {
    return inner(move xs, n)
}";
    let mut rt = Runtime::new();
    // Leave time for the other thread to run even in a tight generated loop.
    rt.set_fuel(1_000_000_000);
    let plain = rt.compile_entry(source, "outer").unwrap();
    rt.set_stop(Some(Arc::new(AtomicBool::new(false))));
    let checked = rt.compile_entry(source, "outer").unwrap();
    assert_eq!(checked.generated(), cfg!(generator));
    let interpreted = rt.compile(source).unwrap();
    // A flag supplied after compilation must also stop an unchecked entry.
    for script in [&checked, &plain, &interpreted] {
        let run = |rt: &mut Runtime, n| rt.call_as::<Vec<i32>>(script, "outer", (vec![5], n));
        for n in [1, 2] {
            let stop = Arc::new(AtomicBool::new(false));
            rt.set_stop(Some(stop.clone()));
            let cancel = thread::spawn(move || {
                thread::sleep(Duration::from_millis(5));
                stop.store(true, Ordering::Relaxed);
            });
            let result = run(&mut rt, n);
            cancel.join().unwrap();
            assert!(matches!(result, Err(CallError::Cancelled)), "{result:?}");
            assert!(matches!(run(&mut rt, 0), Err(CallError::Cancelled)));
            rt.set_stop(Some(Arc::new(AtomicBool::new(false))));
            assert_eq!(run(&mut rt, 0).unwrap(), [5]);
        }
        rt.set_stop(None);
        assert_eq!(run(&mut rt, 0).unwrap(), [5]);
    }
}
