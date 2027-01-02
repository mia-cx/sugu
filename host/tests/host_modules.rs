//! Modules that a host gives to its scripts. The rules are in `docs/embedding.md`.

use std::cell::RefCell;
use std::rc::Rc;

use sugu::{CallError, CompileError, HostKind, HostType, RegisterError, Runtime, Script, Stop};

#[test]
fn a_call_can_combine_two_integer_rows_into_a_shorter_one() {
    let mut runtime = Runtime::new();
    let script = runtime
        .compile(
            "fn pair(a: Array<Int>, b: Array<Int>, offset: Int) -> Array<Int> {
            a[0] = a[0] + b[0] + offset
            Array#remove(&mut a, 1)
            return move a
        }",
        )
        .unwrap();
    let result: Vec<i32> = runtime
        .call_as(&script, "pair", (vec![8, 2], vec![-4, 6], 1))
        .unwrap();
    assert_eq!(result, [5]);
}

#[test]
fn integer_rows_obey_the_call_budget_and_release_it_after_failure() {
    let mut runtime = Runtime::new();
    let script = runtime
        .compile("fn echo(xs: Array<Int>) -> Array<Int> { return move xs }")
        .unwrap();
    let row = || (vec![0; 128],);
    runtime.set_heap_limit(1);
    assert!(matches!(
        runtime.call_as::<Vec<i32>>(&script, "echo", row()),
        Err(CallError::Panic {
            message: "out of memory",
            ..
        })
    ));
    runtime.set_heap_limit(1 << 20);
    runtime.set_fuel(200);
    assert!(matches!(
        runtime.call_as::<Vec<i32>>(&script, "echo", row()),
        Err(CallError::OutOfFuel)
    ));
    assert_eq!(
        runtime
            .call_as::<Vec<i32>>(&script, "echo", (vec![],))
            .unwrap(),
        []
    );
}

const IMAGE: &str = "\
/// A picture that the app keeps.
move struct Image

/// Why a picture can't be opened.
enum OpenError {
    Missing
    NotAnImage
}

fn open(name: String) -> Result<Image, OpenError>
fn size(image: &Image) -> Int
fn grow(image: &mut Image, by: Int)
fn blend(image: &mut Image, with: &Image)
fn swap(a: &mut Image, b: &mut Image) -> Option<Int>
fn close(image: Image) -> String
fn fail()
";

/// Writes its name down when it is dropped.
struct Photo {
    name: String,
    size: usize,
    dropped: Rc<RefCell<Vec<String>>>,
}

impl HostType for Photo {
    const KIND: HostKind<Self> = HostKind::owned("Image", |photo| photo.size);
}

impl Drop for Photo {
    fn drop(&mut self) {
        self.dropped.borrow_mut().push(self.name.clone());
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum OpenError {
    Missing,
    NotAnImage,
}

impl HostType for OpenError {
    const KIND: HostKind<Self> = HostKind::cases(
        "OpenError",
        &[("Missing", Self::Missing), ("NotAnImage", Self::NotAnImage)],
    );
}

struct App {
    runtime: Runtime,
    dropped: Rc<RefCell<Vec<String>>>,
}

impl App {
    fn new() -> Self {
        let dropped = Rc::new(RefCell::new(Vec::new()));
        let mut runtime = Runtime::new();
        let log = dropped.clone();
        let open = move |name: String| match name.as_str() {
            "gone" => Err(OpenError::Missing),
            "text" => Err(OpenError::NotAnImage),
            _ => Ok(Photo {
                size: 100,
                name,
                dropped: log.clone(),
            }),
        };
        runtime
            .module("host::image", IMAGE)
            .bind("open", open)
            .bind("size", |photo: &Photo| photo.size as i32)
            .bind("grow", |photo: &mut Photo, by: i32| {
                photo.size += by as usize
            })
            .bind("blend", |photo: &mut Photo, with: &Photo| {
                photo.size += with.size
            })
            .bind("swap", |a: &mut Photo, b: &mut Photo| {
                std::mem::swap(&mut a.size, &mut b.size);
                Some(1)
            })
            .bind("close", |photo: Photo| photo.name.clone())
            .bind("fail", || -> Result<(), Stop> {
                Err(Stop("no disk".into()))
            })
            .register()
            .unwrap();
        App { runtime, dropped }
    }

    fn compile(&self, body: &str) -> Script {
        let source = format!("import host::image\n{body}");
        let script = self.runtime.compile(&source);
        script.unwrap_or_else(|error| panic!("{error}\n{source}"))
    }

    /// The one diagnostic for a script that isn't allowed.
    fn refused(&self, body: &str) -> String {
        match self.runtime.compile(&format!("import host::image\n{body}")) {
            Err(CompileError::Source(found)) => {
                format!("{} {}", found[0].code.as_str(), found[0].message)
            }
            Err(error) => panic!("{error}"),
            Ok(_) => panic!("accepted: {body}"),
        }
    }

    fn photo(&self, name: &str, size: usize) -> Photo {
        Photo {
            name: name.into(),
            size,
            dropped: self.dropped.clone(),
        }
    }

    /// Which photos were dropped since the last time, in order.
    fn dropped(&self) -> Vec<String> {
        std::mem::take(&mut self.dropped.borrow_mut())
    }
}

#[test]
fn a_script_edits_a_value_of_the_app_in_place_and_gives_it_back() {
    let mut app = App::new();
    let script = app.compile(
        "fn poster(name: String) -> Result<image::Image, image::OpenError> {
            let photo = try image#open(name)
            let by = 4
            if image#size(&photo) >= 100 { by = 8 }
            image#grow(&mut photo, by: by)
            return Ok(move photo)
        }",
    );
    let mut open = |name: &str| {
        let result = app.runtime.call_as(&script, "poster", (name.to_string(),));
        let result: Result<Photo, OpenError> = result.unwrap();
        result.map(|photo| (photo.name.clone(), photo.size))
    };
    assert_eq!(open("cat"), Ok(("cat".into(), 108)));
    assert_eq!(open("gone"), Err(OpenError::Missing));
    assert_eq!(open("text"), Err(OpenError::NotAnImage));
    assert_eq!(app.dropped(), ["cat"]);
}

#[test]
fn a_script_handles_a_failure_and_a_stop_ends_it() {
    let mut app = App::new();
    let script = app.compile(
        "fn why(name: String) -> String {
            match image#open(name) {
                Ok(photo) => return image#close(move photo)
                Err(reason) => match reason {
                    Missing => return \"missing\"
                    NotAnImage => return \"no image\"
                }
            }
        }
        fn stop() {
            let photo = image#open(\"kept\")
            image#fail()
        }",
    );
    for (name, answer) in [("gone", "missing"), ("text", "no image"), ("cat", "cat")] {
        let found: String = app
            .runtime
            .call_as(&script, "why", (name.to_string(),))
            .unwrap();
        assert_eq!(found, answer);
    }
    assert_eq!(app.dropped(), ["cat"]);
    let error = app.runtime.call_as::<()>(&script, "stop", ()).unwrap_err();
    let CallError::Host {
        function, message, ..
    } = error
    else {
        panic!("{error}")
    };
    assert_eq!(
        (function.as_str(), message.as_str()),
        ("host::image#fail", "no disk")
    );
    assert_eq!(app.dropped(), ["kept"]);
}

#[test]
fn every_value_is_dropped_exactly_once_however_the_call_ends() {
    let mut app = App::new();
    let script = app.compile(
        "move struct Pair { a: image::Image
            b: image::Image }
        fn new(name: String) -> image::Image {
            match image#open(name) {
                Ok(photo) => return move photo
                Err(reason) => return new(\"other\")
            }
        }
        fn ends() {
            let a = new(\"a\")
            if true { let b = new(\"b\") }
            let c = new(\"c\")
            image#grow(&mut a, by: 1)
        }
        fn replaces() {
            let a = new(\"a\")
            a = new(\"b\")
            image#grow(&mut a, by: 1)
        }
        fn keeps() -> image::Image {
            let pair = Pair(a: new(\"a\"), b: new(\"b\"))
            let list = [new(\"c\"), new(\"d\")]
            let gone = Array#remove(&mut list, 0)
            let named: Map<String, image::Image> = Map()
            named[\"e\"] = new(\"e\")
            image#blend(&mut pair.a, with: &pair.b)
            image#blend(&mut list[0], with: &named[\"e\"])
            return move gone
        }
        fn panics(n: Int) -> Int {
            let a = new(\"a\")
            let some: Option<image::Image> = Some(new(\"b\"))
            return 1 / n
        }
        fn spins() {
            let a = new(\"a\")
            while true { image#grow(&mut a, by: 0) }
        }
        fn collects() {
            let all: Array<image::Image> = []
            while true { Array#push(&mut all, new(\"x\")) }
        }",
    );
    app.runtime.call_as::<()>(&script, "ends", ()).unwrap();
    assert_eq!(app.dropped().len(), 3);
    app.runtime.call_as::<()>(&script, "replaces", ()).unwrap();
    assert_eq!(app.dropped(), ["a", "b"]);

    let kept: Photo = app.runtime.call_as(&script, "keeps", ()).unwrap();
    assert_eq!(kept.name, "c");
    let mut dropped = app.dropped();
    dropped.sort();
    assert_eq!(dropped, ["a", "b", "d", "e"]);
    drop(kept);
    assert_eq!(app.dropped(), ["c"]);

    let error = app
        .runtime
        .call_as::<i32>(&script, "panics", (0,))
        .unwrap_err();
    assert!(error.to_string().contains("division by zero"), "{error}");
    assert_eq!(app.dropped().len(), 2);

    app.runtime.set_fuel(1000);
    let error = app.runtime.call_as::<()>(&script, "spins", ()).unwrap_err();
    assert!(matches!(error, CallError::OutOfFuel), "{error}");
    assert_eq!(app.dropped(), ["a"]);

    // Ten of them fit, next to the list itself.
    app.runtime.set_fuel(1_000_000);
    app.runtime.set_heap_limit(1_000 + 16 * 1_000);
    let error = app
        .runtime
        .call_as::<()>(&script, "collects", ())
        .unwrap_err();
    assert!(error.to_string().contains("out of memory"), "{error}");
    let opened = app.dropped().len();
    assert!((11..=170).contains(&opened), "{opened}");
}

#[test]
fn the_bytes_of_values_count_together_while_the_script_has_them() {
    let mut app = App::new();
    let script = app.compile(
        "fn grow(photo: image::Image, by: Int) -> image::Image {
            image#grow(&mut photo, by: by)
            return move photo
        }
        fn swap(a: image::Image, b: image::Image) -> Int {
            image#swap(&mut a, &mut b)
            return image#size(&a)
        }
        fn again(name: String) -> Int {
            let total = 0
            for i in 0..50 {
                match image#open(name) {
                    Ok(photo) => total = total + image#size(&photo)
                    Err(reason) => return -1
                }
            }
            return total
        }",
    );
    app.runtime.set_heap_limit(1_000);
    let photo = app.photo("a", 900);
    let photo: Photo = app.runtime.call_as(&script, "grow", (photo, 100)).unwrap();
    assert_eq!(photo.size, 1_000);
    let mut fails = |photo: Photo, by| {
        let result = app.runtime.call_as::<Photo>(&script, "grow", (photo, by));
        let error = result.err().expect("over the limit");
        assert!(error.to_string().contains("out of memory"), "{error}");
    };
    // It grows too much, or is too large from the start.
    fails(photo, 1);
    let photo = Photo {
        name: "b".into(),
        size: 1_001,
        dropped: app.dropped.clone(),
    };
    fails(photo, 0);
    assert_eq!(app.dropped(), ["a", "b"]);

    // Together they stay the same, although one of them grows by 800.
    let (a, b) = (app.photo("a", 100), app.photo("b", 900));
    assert_eq!(
        app.runtime.call_as::<i32>(&script, "swap", (a, b)).unwrap(),
        900
    );
    // What is dropped doesn't count anymore.
    let total = app
        .runtime
        .call_as::<i32>(&script, "again", ("x".to_string(),));
    assert_eq!(total.unwrap(), 5_000);
}

#[test]
fn a_panic_of_the_host_drops_what_the_script_had() {
    let mut app = App::new();
    app.runtime
        .module("host::bad", "fn crash()")
        .bind("crash", || -> () { panic!("on purpose") })
        .register()
        .unwrap();
    let script = app.compile(
        "import host::bad
        fn go(photo: image::Image) { bad#crash() }
        fn fine() -> Int { return 1 }",
    );
    let photo = app.photo("a", 1);
    let call = std::panic::AssertUnwindSafe(|| app.runtime.call_as::<()>(&script, "go", (photo,)));
    assert!(std::panic::catch_unwind(call).is_err());
    assert_eq!(app.dropped(), ["a"]);
    assert_eq!(app.runtime.call_as::<i32>(&script, "fine", ()).unwrap(), 1);
}

#[test]
fn the_rules_for_values_that_only_move_hold_for_the_app_too() {
    let app = App::new();
    for (body, wanted) in [
        (
            "fn f(a: image::Image) {\nlet b = move a\nimage#grow(&mut a, by: 1)\n}",
            "moved",
        ),
        ("fn f(a: image::Image) {\nlet b = a\n}", "move"),
        (
            "fn f(a: image::Image) {\nimage#blend(&mut a, with: &a)\n}",
            "conflict",
        ),
        (
            "fn f(a: image::Image) {\nimage#swap(&mut a, &mut a)\n}",
            "conflict",
        ),
        (
            "fn f(a: &image::Image) {\nimage#grow(&mut a, by: 1)\n}",
            "`a`",
        ),
        ("fn f(a: image::Image) {\nimage#grow(&a, by: 1)\n}", "&mut"),
        (
            "fn f(a: image::Image) {\nimage#grow(&mut a, with: 1)\n}",
            "with",
        ),
        (
            "fn f(a: image::Image) {\nimage#grow(&mut a)\n}",
            "missing argument `by`",
        ),
        ("fn f() {\nlet a = image::Image()\n}", "only the app"),
        ("fn f(a: image::Image) {\nprint(a)\n}", "print"),
        (
            "fn f(a: image::Image) {\nprint(a.size)\n}",
            "no field `size`",
        ),
        (
            "fn f(a: image::Image, b: image::Image) -> Bool {\nreturn a == b\n}",
            "cannot be copied",
        ),
        ("struct S { a: image::Image }\nfn f() {}", "move struct"),
        ("fn f() {\nimage#paint()\n}", "does not export `paint`"),
        (
            "import host::sound\nfn f() {}",
            "no module named `host::sound`",
        ),
    ] {
        let found = app.refused(body);
        assert!(found.contains(wanted), "{body}\n{found}");
    }
}

#[test]
fn a_binding_that_does_not_match_fails_at_the_start_and_changes_nothing() {
    let mut runtime = Runtime::new();
    let module = |runtime: &mut Runtime, interface: &str| -> Vec<String> {
        let error = runtime
            .module("host::image", interface)
            .bind("size", |photo: &Photo| photo.size as i32)
            .bind("open", |_: String| -> Result<Photo, OpenError> {
                Err(OpenError::Missing)
            })
            .register();
        match error {
            Err(RegisterError::Module { problems, .. }) => problems,
            other => panic!("{other:?}"),
        }
    };
    let types = "move struct Image\nenum OpenError {\nMissing\nNotAnImage\n}\n";
    let (size, open) = (
        "fn size(image: &Image) -> Int\n",
        "fn open(name: String) -> Result<Image, OpenError>\n",
    );
    for (interface, wanted) in [
        (
            format!("{types}{open}"),
            "`size` is bound, but the interface doesn't have it",
        ),
        (
            format!("{types}{size}{open}fn more()\n"),
            "the interface has `more`, but nothing is bound to it",
        ),
        (
            format!("{types}{open}fn size(image: &mut Image) -> Int\n"),
            "the interface has `size(image: &mut host::image::Image) -> Int`, but the Rust function is `size(&Image) -> Int`",
        ),
        (
            format!("{types}{open}fn size(image: &Image)\n"),
            "`size(&Image) -> Int`",
        ),
        (
            format!("{types}{size}fn open(name: Int) -> Result<Image, OpenError>\n"),
            "`open(String)",
        ),
        (
            format!("{types}{size}fn open(name: String) -> Option<Image>\n"),
            "`open(String)",
        ),
        // The cases have to be the same, in the same order.
        (
            format!("move struct Image\nenum OpenError {{\nNotAnImage\nMissing\n}}\n{size}{open}"),
            "OpenError { Missing NotAnImage }",
        ),
        (
            format!("{types}struct Point {{ x: Int }}\n{size}{open}"),
            "`Point` has contents",
        ),
        (format!("{types}{size}{open}fn"), "interface:"),
        (format!("struct Image\n{size}"), "interface:"),
        (
            format!(
                "{types}{size}fn open(name: String) -> Result<Image, OpenError> needs {{Input}}\n"
            ),
            "`open` needs Input",
        ),
    ] {
        let problems = module(&mut runtime, &interface);
        assert!(
            problems.iter().any(|p| p.contains(wanted)),
            "{interface}\n{problems:#?}"
        );
        assert!(runtime.compile("import host::image\nfn f() {}").is_err());
    }

    // An enum is copied, so there is nothing to lend.
    let color = "enum OpenError {\nMissing\nNotAnImage\n}\n";
    let lent = "`red` borrows OpenError";
    for mode in ["&", "&mut "] {
        let interface = format!("{color}fn red(c: {mode}OpenError) -> Bool");
        let module = runtime.module("host::paint", &interface);
        let found = match mode {
            "&" => module.bind("red", |c: &OpenError| *c == OpenError::Missing),
            _ => module.bind("red", |c: &mut OpenError| *c == OpenError::Missing),
        };
        let found = found.register().unwrap_err().to_string();
        assert!(found.contains(lent), "{found}");
    }
    // Without cases, it still isn't a type that belongs to the host.
    #[derive(Clone, PartialEq)]
    struct Nothing;
    impl HostType for Nothing {
        const KIND: HostKind<Self> = HostKind::cases("Image", &[]);
    }
    let found = runtime
        .module("host::none", "move struct Image\nfn a(image: Image)")
        .bind("a", |_: Nothing| ())
        .register();
    assert!(
        matches!(found, Err(RegisterError::Module { .. })),
        "{found:?}"
    );

    // Two Rust types can't both be the same type of the script.
    struct Other;
    impl HostType for Other {
        const KIND: HostKind<Self> = HostKind::owned("Image", |_| 0);
    }
    let found = runtime
        .module(
            "host::two",
            "move struct Image\nfn a(image: &Image)\nfn b(image: &Image)",
        )
        .bind("a", |_: &Photo| ())
        .bind("b", |_: &Other| ())
        .register();
    let Err(RegisterError::Module { problems, .. }) = found else {
        panic!("{found:?}")
    };
    assert!(
        problems[0].contains("Photo` and `") && problems[0].contains("Other`"),
        "{problems:?}"
    );
    assert_eq!(problems.len(), 1);

    for name in ["image", "host::", "host::a::b", "std::image", "host::9"] {
        let found = runtime.module(name, "").register();
        assert_eq!(found, Err(RegisterError::InvalidName(name.into())));
    }
    runtime.module("host::empty", "").register().unwrap();
    let again = runtime.module("host::empty", "").register();
    assert_eq!(again, Err(RegisterError::Taken("host::empty".into())));
}

#[test]
fn a_call_with_other_types_runs_nothing() {
    let mut app = App::new();
    let script = app.compile(
        "fn size(photo: image::Image) -> Int {\nprint(\"ran\")\nreturn image#size(&photo)\n}\n\
         fn look(photo: &image::Image) {}",
    );
    let arguments = |error: CallError| match error {
        CallError::Arguments(message) => message,
        other => panic!("{other}"),
    };
    let error = app
        .runtime
        .call_as::<i32>(&script, "size", (1,))
        .unwrap_err();
    assert_eq!(
        arguments(error),
        "the script's `size` isn't a `size(Int) -> Int`"
    );
    let photo = app.photo("a", 1);
    let error = app
        .runtime
        .call_as::<bool>(&script, "size", (photo,))
        .unwrap_err();
    assert_eq!(
        arguments(error),
        "the script's `size` isn't a `size(Image) -> Bool`"
    );
    let photo = app.photo("b", 1);
    let error = app
        .runtime
        .call_as::<()>(&script, "look", (photo,))
        .unwrap_err();
    arguments(error);
    assert_eq!(app.runtime.take_output(), "");
    assert_eq!(app.dropped(), ["a", "b"]);
}

#[test]
fn text_inside_an_option_or_result_costs_fuel_too() {
    let mut runtime = Runtime::new();
    runtime
        .module("host::text", "fn give(text: Option<String>)")
        .bind("give", |_: Option<String>| ())
        .register()
        .unwrap();
    let script = runtime
        .compile(
            "import host::text
            fn send(text: Option<String>) { text#give(text) }
            fn back(text: Option<String>) -> Option<String> { return text }",
        )
        .unwrap();
    // One unit for each 64 bytes, and a few for the statements.
    let text = |units: usize| (Some("x".repeat(units * 64)),);
    for (fuel, fits) in [(90, false), (120, true)] {
        runtime.set_fuel(fuel);
        let sent = runtime.call_as::<()>(&script, "send", text(100));
        assert_eq!(sent.is_ok(), fits, "{sent:?}");
        let back = runtime.call_as::<Option<String>>(&script, "back", text(100));
        assert_eq!(back.is_ok(), fits, "{back:?}");
    }
}

#[test]
fn a_value_is_dropped_where_its_owner_ends_and_not_later() {
    let mut app = App::new();
    let log = app.dropped.clone();
    app.runtime
        .module("host::log", "fn gone() -> Int")
        .bind("gone", move || log.borrow().len() as i32)
        .register()
        .unwrap();
    // Each part gives how many are gone right after it.
    for (part, gone) in [
        ("if true { let a = new() }", 1),
        ("for i in 0..3 { let a = new() }", 3),
        ("let a = new()\na = new()", 1),
        ("new()", 1),
        ("if true { let a: Option<image::Image> = Some(new()) }", 1),
        ("if true { let a = Pair(a: new(), b: new()) }", 2),
        ("if true { let a = [new(), new()] }", 2),
        ("let a = [new(), new()]\nArray#remove(&mut a, 0)", 1),
        ("image#close(new())", 1),
        ("take(new())", 1),
        (
            "match image#open(\"x\") {\nOk(photo) => {}\nErr(reason) => {}\n}",
            1,
        ),
        ("let a = new()\nif true { let b = move a }", 1),
        ("let a = new()\nwhile true {\nlet b = new()\nbreak\n}", 1),
    ] {
        let source = format!(
            "import host::log
            move struct Pair {{ a: image::Image
                b: image::Image }}
            fn new() -> image::Image {{
                match image#open(\"x\") {{
                    Ok(photo) => return move photo
                    Err(reason) => return new()
                }}
            }}
            fn take(photo: image::Image) {{}}
            fn go() -> Int {{\n{part}\nreturn log#gone()\n}}"
        );
        let script = app.compile(&source);
        let found = app.runtime.call_as::<i32>(&script, "go", ()).unwrap();
        assert_eq!(found, gone, "{part}");
        app.dropped();
    }
}

#[test]
fn a_function_that_only_succeeds_or_fails_gives_nothing() {
    let mut runtime = Runtime::new();
    let mut saved = Vec::new();
    runtime
        .module(
            "host::disk",
            "enum OpenError {\nMissing\nNotAnImage\n}\nfn save(name: String) -> Result<Nothing, OpenError>\nfn wipe() -> Result<Nothing, OpenError>",
        )
        .bind("save", move |name: String| {
            if saved.contains(&name) {
                return Err(OpenError::NotAnImage);
            }
            saved.push(name);
            Ok(())
        })
        .bind("wipe", || -> Result<Result<(), OpenError>, Stop> { Err(Stop("no".into())) })
        .register()
        .unwrap();
    let script = runtime
        .compile(
            "import host::disk
            fn twice(a: String, b: String) -> Result<Nothing, disk::OpenError> {
                try disk#save(a)
                try disk#save(b)
                return Ok()
            }
            fn wipe() -> Result<Nothing, disk::OpenError> { return disk#wipe() }",
        )
        .unwrap();
    let mut twice = |a: &str, b: &str| -> Result<(), OpenError> {
        let names = (a.to_string(), b.to_string());
        runtime.call_as(&script, "twice", names).unwrap()
    };
    assert_eq!(twice("a", "b"), Ok(()));
    assert_eq!(twice("c", "a"), Err(OpenError::NotAnImage));
    let error = runtime.call_as::<Result<(), OpenError>>(&script, "wipe", ());
    assert!(matches!(error, Err(CallError::Host { .. })));
    let error = runtime.call_as::<Result<i32, OpenError>>(&script, "wipe", ());
    assert!(matches!(error, Err(CallError::Arguments(_))));
}

#[test]
fn cancelling_during_a_callback_drops_the_job_once() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    let mut app = App::new();
    let stop = Arc::new(AtomicBool::new(false));
    app.runtime.set_stop(Some(stop.clone()));
    app.runtime
        .module("host::job", "fn stop()")
        .bind("stop", move || stop.store(true, Ordering::Relaxed))
        .register()
        .unwrap();
    let script = app.compile(
        "import host::job
        fn go(photo: image::Image) -> image::Image {
            print(1)
            job#stop()
            print(2)
            return move photo
        }",
    );
    for name in ["active", "never started"] {
        let photo = app.photo(name, 1);
        let got = app.runtime.call_as::<Photo>(&script, "go", (photo,));
        assert!(matches!(got, Err(CallError::Cancelled)));
    }
    assert_eq!(app.dropped(), ["active", "never started"]);
    assert_eq!(app.runtime.take_output(), "1\n");
}
