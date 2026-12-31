//! The standard library: its own tests, and how programs import it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("library-{name}-{}", std::process::id()));
        for (file, text) in files {
            let path = dir.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        Folder(dir)
    }

    fn sugu(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_sugu"))
            .args(args)
            .current_dir(&self.0)
            .env("XDG_CACHE_HOME", self.0.join(".caches"))
            .output()
            .unwrap()
    }

    /// The exit status with stdout, or with stderr when stdout is empty.
    fn answer(&self, args: &[&str]) -> (Option<i32>, String) {
        let output = self.sugu(args);
        let text = if output.stdout.is_empty() {
            output.stderr
        } else {
            output.stdout
        };
        (output.status.code(), String::from_utf8(text).unwrap())
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn callers_can_use_every_signature_that_the_built_in_types_publish() {
    let dir = Folder::new("built-ins", &[("program.sg", "")]);
    let mut source = String::from("struct Row { field: Int }\nfn main() {}\n");
    for owner in ["Array", "Map", "String", "Float"] {
        let (status, full) = dir.answer(&["interface", owner]);
        assert_eq!(status, Some(0), "{full}");
        let (status, short) = dir.answer(&["interface", "--no-docs", owner]);
        assert_eq!(status, Some(0), "{short}");
        assert!(full.contains("/// "), "{full}");
        assert_eq!(
            full.lines()
                .filter(|l| !l.starts_with("///"))
                .collect::<Vec<_>>(),
            short.lines().collect::<Vec<_>>()
        );
        assert!(short.starts_with(&format!("// {owner}\nfn ")), "{short}");
        for line in short.lines().filter(|line| line.starts_with("fn ")) {
            source.push_str(&forward_call(owner, line));
        }
    }
    fs::write(dir.0.join("program.sg"), &source).unwrap();
    assert_eq!(
        dir.answer(&["check", "program.sg"]),
        (Some(0), String::new()),
        "{source}"
    );
}

// Make a concrete wrapper with the published signature and forward its arguments
// by name. Selectors are written at the call site and cannot be parameters.
fn forward_call(owner: &str, line: &str) -> String {
    let (element, selector) = match (owner, line.starts_with("fn sortBy(")) {
        ("Array", true) => ("Row", ", by: .field"),
        ("Map", true) => ("Int", ", by: .key"),
        _ => ("Int", ""),
    };
    let concrete = line
        .replace('T', element)
        .replace('K', "String")
        .replace('V', "Int")
        .replace(" = false", "")
        .replace(", by: .field", "")
        .replace(", by: .key | .value", "");
    let declaration = format!("struct Row {{ field: Int }}\n{concrete}\n");
    let parsed = sugu::interface::Interface::parse("", &declaration).unwrap();
    let export = &parsed.exports[0];
    let name = &export.name;
    let sig = &export.signature;
    let args = sig
        .params
        .iter()
        .zip(&sig.modes)
        .map(|((key, _), mode)| format!("{key}: {}{key}", mode.prefix()))
        .collect::<Vec<_>>();
    let mut wrapper = format!("fn {owner}_{name}{sig} {{\n");
    if line.contains(" = false") {
        let short = args[..args.len() - 1].join(", ");
        wrapper.push_str(&format!("{owner}#{name}({short}{selector})\n"));
    }
    let selector = selector.replace(".key", ".value");
    let give = if sig.ret.is_some() { "return " } else { "" };
    wrapper + &format!("{give}{owner}#{name}({}{selector})\n}}\n", args.join(", "))
}

#[test]
fn a_local_path_takes_precedence_over_a_built_in_type() {
    let dir = Folder::new("local", &[("Array", "export fn own() {}")]);
    assert_eq!(
        dir.answer(&["interface", "Array"]),
        (Some(0), "// Array\nfn own()\n".into())
    );
}

#[test]
fn every_module_passes_its_tests_and_ships() {
    let std = Path::new(env!("CARGO_MANIFEST_DIR")).join("std");
    let dir = Folder::new("own", &[("a.sg", "")]);
    let path = std.to_str().unwrap();
    let (passed, failures) = sugu::testing::run(sugu::library_tests().unwrap());
    assert!(passed > 0);
    let failed: Vec<_> = failures.iter().map(|f| (&f.test, &f.message)).collect();
    assert!(failed.is_empty(), "{failed:?}");
    assert_eq!(dir.sugu(&["fmt", "--check", path]).status.code(), Some(0));
    let (_, shipped) = dir.answer(&["interface", "std"]);
    for file in fs::read_dir(std).unwrap() {
        let file = file.unwrap().path();
        let name = file.file_stem().unwrap().to_str().unwrap();
        assert!(
            shipped.contains(&format!("std::{name}\n")),
            "{name}: {shipped}"
        );
    }
}

#[test]
fn typed_json_is_listed_with_or_without_documentation() {
    let dir = Folder::new("decode-interface", &[("a.sg", "")]);
    let signature = "fn decode(source: String) -> Result<T, Error>";
    for name in ["std::json", "std"] {
        let (_, full) = dir.answer(&["interface", name]);
        let (_, short) = dir.answer(&["interface", "--no-docs", name]);
        for listing in [&full, &short] {
            assert_eq!(listing.lines().filter(|l| *l == signature).count(), 1);
        }
        assert!(full.contains("try json#decode(source)"));
        assert!(!short.contains("///"));
    }
}

/// All decoders in a module share their readers, which can't tell whose turn it is.
#[test]
fn running_out_of_memory_names_the_decoder_that_runs() {
    let fields: String = (0..16).map(|i| format!("f{i}: Option<String>\n")).collect();
    // Small as text, and large as rows.
    let source = format!(
        r#"
import std::json
struct Row {{
    {fields}
}}
fn number(text: String) -> Result<Int, json::Error> {{ return json#decode(text) }}
fn some(text: String) -> Result<Array<Row>, json::Error> {{ return json#decode(text) }}
fn more(text: String) -> Result<Array<Row>, json::Error> {{ return json#decode(text) }}
fn size(rows: Result<Array<Row>, json::Error>) -> Int {{
    match move rows {{
        Ok(all) => return Array#len(&all)
        Err(e) => return e.at
    }}
}}
fn main(args: Array<String>) {{
    let parts: Array<String> = []
    for i in 0..100000 {{ Array#push(&mut parts, "{{}}") }}
    let text = "[" + String#join(&parts, ",") + "]"
    print(size(some("[]")), size(more("[{{}}]")), size(some("x")))
    if Array#len(&args) == 0 {{ print(size(some(text))) }} else {{ print(size(more(text))) }}
}}
"#
    );
    let dir = Folder::new("places", &[("a.sg", &source)]);
    let place = |name: &str| {
        let (line, text) = source
            .lines()
            .enumerate()
            .find(|(_, line)| line.starts_with(&format!("fn {name}(")))
            .unwrap();
        format!("{}:{}", line + 1, text.find("json#decode").unwrap() + 1)
    };
    let stops = |output: Output, name: &str| {
        let text = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.stdout, b"0 1 0\n", "{text}");
        let mut lines = text.lines();
        assert_eq!(lines.next(), Some("panic: out of memory"));
        let expected = format!("a.sg:{}", place(name));
        assert!(lines.next().unwrap().ends_with(&expected), "{text}");
    };
    let native = cfg!(target_os = "linux") && {
        let built = dir.sugu(&["build", "a.sg", "-o", "a"]);
        assert!(built.status.success(), "{built:?}");
        true
    };
    for (name, given) in [("some", &[][..]), ("more", &["x"])] {
        for lane in ["run", "--interpret"] {
            let command = if lane == "run" {
                &["run"][..]
            } else {
                &["run", lane]
            };
            let limit = ["--memory", "24", "a.sg"];
            stops(dir.sugu(&[command, &limit, given].concat()), name);
        }
        if native {
            let script = format!("ulimit -v 24000 && exec ./a {}", given.join(" "));
            let mut shell = Command::new("sh");
            let output = shell.current_dir(&dir.0).args(["-c", &script]).output();
            stops(output.unwrap(), name);
        }
    }
}

#[cfg(generator)]
#[test]
fn wide_json_rows_run_as_machine_code() {
    let fields: String = (0..40).map(|i| format!("f{i}: Option<String>\n")).collect();
    let source = format!(
        r#"
import std::json
struct Row {{
    {fields}
}}
struct Box {{
    row: Row
}}
fn main() -> Result<Nothing, String> {{
    let text = "[{{\"row\":{{\"f0\":\"old\"}},\"row\":{{\"f39\":\"end\"}}}}]"
    let rows: Array<Box> = try json#decode(text) else e => Err(e.reason)
    if let Some(first) = rows[0].row.f0 {{
        print(first)
    }}
    if let Some(last) = rows[0].row.f39 {{
        print(last)
    }}
    return Ok()
}}
"#
    );
    let dir = Folder::new("wide", &[("wide.sg", &source)]);
    assert_eq!(
        dir.answer(&["direct", "wide.sg"]),
        (Some(0), "end\n".into())
    );
}

#[test]
fn scalar_json_decoding_needs_an_allocator_at_the_call() {
    let source = "import std::json\nfn read(s: String) -> Result<Int, json::Error> {\n    return json#decode(s)\n}\nfn main() {}\n";
    let dir = Folder::new("decode-alloc", &[("a.sg", source)]);
    let (status, message) = dir.answer(&["check", "--no-alloc", "a.sg"]);
    assert_eq!(status, Some(1));
    assert!(
        message
            .lines()
            .any(|line| line.starts_with("a.sg:3:12:") && line.contains("requires an allocator")),
        "{message}"
    );
}

#[test]
fn json_collections_hold_a_full_size_struct() {
    let fields: String = (0..512).map(|i| format!("f{i}: Float\n")).collect();
    let row = (0..512)
        .map(|i| format!(r#"\"f{i}\":{i}"#))
        .collect::<Vec<_>>()
        .join(",");
    let source = format!(
        r#"
import std::json
struct Row {{
    {fields}
}}
fn main() -> Result<Nothing, String> {{
    let empty: Array<Row> = try json#decode("[]") else e => Err(e.reason)
    let rows: Array<Row> = try json#decode("[{{{row}}}]") else e => Err(e.reason)
    let byName: Map<String, Row> = try json#decode("{{\"x\":{{{row}}}}}") else e => Err(e.reason)
    print(Array#len(&empty), rows[0].f511, byName["x"].f1)
    return Ok()
}}
"#
    );
    let dir = Folder::new("full", &[("full.sg", &source)]);
    assert_eq!(
        dir.answer(&["--interpret", "full.sg"]),
        (Some(0), "0 511.0 1.0\n".into())
    );
}

#[cfg(generator)]
#[test]
fn heavily_escaped_json_fits_the_default_heap() {
    let source = r#"
import std::json

fn repeat(part: String) -> String {
    let block: Array<String> = []
    for i in 0..1000 { Array#push(&mut block, part) }
    let thousand = String#join(&block, "")
    let all: Array<String> = []
    for i in 0..700 { Array#push(&mut all, thousand) }
    return String#join(&all, "")
}

// Many escapes, then one run that fits three times but not four.
fn tail() -> String {
    let run = repeat("01234567")
    return repeat("\t") + run + run + run
}

fn main() {
    print(json#quote(repeat("a\t")) == "\"" + repeat("a\\t") + "\"")
    match json#parse("\"" + repeat("\\u96ea") + "\"") {
        Ok(doc) => match doc.root {
            Text(s) => print(s == repeat("雪"))
            else => print("wrong kind")
        }
        Err(e) => print(e.reason)
    }
    print(String#len(json#quote(tail())))
}
"#;
    let dir = Folder::new("json", &[("large.sg", source)]);
    assert_eq!(
        dir.answer(&["direct", "large.sg"]),
        (Some(0), "true\ntrue\n18200002\n".into())
    );
}

const PROGRAM: &str = "import std::math as m\n\nfn main() {\n    print(m#clamp(300, low: 0, high: 255))\n    print(m#abs(-2147483648))\n}\n\ntest \"t\" {\n    expect(m#max(1, 2), 2)\n}\n";

#[test]
fn files_and_packages_import_it_in_every_way_of_running() {
    let dir = Folder::new("use", &[("a.sg", PROGRAM), ("pkg/main.sg", PROGRAM)]);
    for program in ["a.sg", "pkg"] {
        assert_eq!(dir.answer(&["check", program]), (Some(0), String::new()));
        // Its tests ran with the compiler's, so only the program's own run here.
        let tested = dir.answer(&["test", program]);
        assert_eq!(tested, (Some(0), "1 passed, 0 failed\n".into()));
        let faults = dir.answer(&["test", "--faults", program]);
        assert_eq!(
            faults,
            (Some(0), "0 faults planted, 0 not noticed\n".into())
        );

        let ran = dir.sugu(&["run", program]);
        assert_eq!(ran.status.code(), Some(101));
        assert_eq!(ran.stdout, b"255\n");
        let stderr = String::from_utf8_lossy(&ran.stderr);
        assert!(stderr.contains("at std::math:"), "{stderr}");
        // The second build takes everything from the cache.
        for _ in 0..2 {
            let built = dir.sugu(&["build", program, "-o", "program"]);
            assert!(built.status.success(), "{built:?}");
            let native = Command::new(dir.0.join("program")).output().unwrap();
            assert_eq!(
                (native.stdout, native.stderr),
                (ran.stdout.clone(), ran.stderr.clone())
            );
        }
    }
    let (_, own) = dir.answer(&["interface", "pkg"]);
    assert!(!own.contains("std::math"), "{own}");
}

#[test]
fn a_search_never_starts_before_the_text() {
    // No comparison takes place in these, so nothing else would notice.
    for call in [
        r#""ab", part: "", start: -1"#,
        r#""", part: "long", start: -1"#,
    ] {
        let source =
            format!("import std::text\nfn main() {{\ntext#findFrom({call})\nprint(1)\n}}\n");
        let dir = Folder::new("find-start", &[("a.sg", &source)]);
        let ran = dir.sugu(&["run", "a.sg"]);
        assert_eq!((ran.status.code(), ran.stdout), (Some(101), vec![]));
        let stderr = String::from_utf8_lossy(&ran.stderr);
        assert!(
            stderr.starts_with("panic: index out of range\n  at std::text:"),
            "{stderr}"
        );
    }
}

#[test]
fn a_program_contains_only_what_it_imports() {
    let dir = Folder::new(
        "size",
        &[("a.sg", "fn main() { print(1) }\n"), ("b.sg", PROGRAM)],
    );
    assert!(!dir.answer(&["emit", "c", "a.sg"]).1.contains("clamp"));
    assert!(dir.answer(&["emit", "c", "b.sg"]).1.contains("clamp"));
}

#[test]
fn nobody_else_can_provide_a_library_module() {
    let main = "import std::own\nfn main() {}\n";
    let dir = Folder::new("taken", &[("main.sg", main), ("std/own.sg", "fn x() {}\n")]);
    // Also with the name of a module that exists, where the other would run unnoticed.
    fs::write(
        dir.0.join("std/math.sg"),
        "export fn abs(n: Int) -> Int { return n }\n",
    )
    .unwrap();
    for main in [
        main,
        "import std::math\nfn main() { print(math#abs(-1)) }\n",
    ] {
        fs::write(dir.0.join("main.sg"), main).unwrap();
        for command in [
            &["run", "."][..],
            &["check", "."],
            &["build", ".", "-o", "program"],
        ] {
            let (status, text) = dir.answer(command);
            assert_eq!(status, Some(1), "{command:?}");
            assert!(text.contains("belongs to the standard library"), "{text}");
        }
    }
}

#[test]
fn an_embedded_script_uses_it_and_a_panic_names_its_module() {
    let mut runtime = sugu::Runtime::new();
    // A host function may have the name of one in the library.
    runtime
        .register("max", |a: i32| Ok::<_, String>(a * 100))
        .unwrap();
    let source = "import std::math\nfn f(n: Int) -> Int { return max(math#max(n, 2)) }\nfn g(n: Int) -> Int { return math#abs(n) }";
    let script = runtime.compile(source).unwrap_or_else(|e| panic!("{e}"));
    let two = runtime.call(&script, "f", &[sugu::Value::Int(1)]);
    assert!(matches!(two, Ok(Some(sugu::Value::Int(200)))), "{two:?}");
    let error = runtime
        .call(&script, "g", &[sugu::Value::Int(i32::MIN)])
        .unwrap_err();
    // The error must point past the tests omitted from the embedded source.
    let sugu::CallError::Panic {
        message,
        module,
        span,
    } = error
    else {
        panic!("{error}");
    };
    assert_eq!(message, "integer overflow");
    assert_eq!(module, "std::math");
    let line = include_str!("../std/math.sg")
        .lines()
        .nth(span.line as usize - 1)
        .unwrap();
    assert_eq!(&line[span.col as usize - 1..], "-n");
}

#[test]
fn a_package_that_is_only_tested_needs_no_entry() {
    let source = "import std::math\nfn size(n: Int) -> Int { return math#abs(n) * 3 }\ntest \"works\" { expect(size(-2), 6) }\n";
    let dir = Folder::new(
        "entry",
        &[("pkg/main.sg", source), ("other/lib.sg", source)],
    );
    for path in ["pkg", "pkg/main.sg", "other"] {
        let tested = dir.answer(&["test", path]);
        assert_eq!(tested, (Some(0), "1 passed, 0 failed\n".into()), "{path}");
        let (status, text) = dir.answer(&["test", "--faults", path]);
        assert!(
            status == Some(0) && text.ends_with(", 0 not noticed\n"),
            "{path}: {text}"
        );
    }
    let (status, text) = dir.answer(&["check", "pkg"]);
    assert_eq!(status, Some(1));
    assert!(text.contains("the program has no `fn main()`"), "{text}");
}

#[test]
fn a_map_of_files_has_the_folders_that_its_names_say() {
    let source = r#"import std::files

fn main() {}

// The names, with a `/` after each folder.
fn shown(folder: String) -> Result<String, files::ListError> {
    let all = ""
    let found = try files#list(folder)
    for entry in &found {
        all += entry.name
        if entry.kind == files::Kind#Folder {
            all += "/"
        }
        all += " "
    }
    return Ok(all)
}

test "a folder in a map is what its names say" {
    let given: Map<String, String> = Map()
    provide {FileRead = &given} {
        expect(shown("."), Ok(""))
        expect(shown("a"), Err(files::ListError#Missing))
    }
    let names = ["b/deep/c", "b/a.txt", "b.txt", "é", "Z", "both", "both/x", "not//shown"]
    for name in &names {
        given[name] = ""
    }
    provide {FileRead = &given} {
        expect(shown("."), Ok("Z b/ b.txt both é "))
        expect(shown("b"), Ok("a.txt deep/ "))
        expect(shown("both"), Err(files::ListError#NotAFolder))
        expect(shown("b/none"), Err(files::ListError#Missing))
        let wrong = ["", "/", "./b", "b/", "..", "b/.."]
        for name in &wrong {
            expect(shown(name), Err(files::ListError#Disallowed))
        }
    }
}
"#;
    let dir = Folder::new("folders", &[("a.sg", source)]);
    let (status, text) = dir.answer(&["test", "a.sg"]);
    assert_eq!((status, text.as_str()), (Some(0), "1 passed, 0 failed\n"));
}
