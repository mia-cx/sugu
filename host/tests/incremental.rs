//! A cached check must give exactly the same answer as a fresh process with
//! no cache, even when the previous check failed.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const COMPILER: &str = env!("CARGO_BIN_EXE_sugu");
const MAIN: &str = "import lib as l\nimport unused\nfn main() { print(l#make(value: 2).r + 1) }";
const LIB: &str = "import main\nexport struct Pixel { r: Int }\nexport fn make(value: Int) -> Pixel { return Pixel(r: value) }";

struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Self {
        let project = Self(
            Path::new(env!("CARGO_TARGET_TMPDIR"))
                .join(format!("incremental-{name}-{}", std::process::id())),
        );
        fs::create_dir_all(project.0.join("src")).unwrap();
        project.write("main.sg", MAIN);
        project.write("lib.sg", LIB);
        project.write("unused.sg", "");
        project
    }

    fn write(&self, file: &str, text: &str) {
        fs::write(self.0.join("src").join(file), text).unwrap();
    }

    fn check(&self, compiler: impl AsRef<Path>, cached: bool) -> Output {
        let mut command = Command::new(compiler.as_ref());
        command
            .arg("check")
            .env("XDG_CACHE_HOME", self.0.join("cache"));
        if !cached {
            command.arg("--no-cache");
        }
        command
            .arg(self.0.join("src"))
            .arg("--json")
            .output()
            .unwrap()
    }

    fn entries(&self) -> Vec<PathBuf> {
        let Ok(entries) = fs::read_dir(self.0.join("cache/sugu/check-2")) else {
            return vec![];
        };
        entries.map(|e| e.unwrap().path()).collect()
    }

    fn compare(&self, edit: &str) {
        let fresh = self.check(COMPILER, false);
        let cached = self.check(COMPILER, true);
        assert!(matches!(fresh.status.code(), Some(0 | 1)), "{fresh:?}");
        assert_eq!(cached, fresh, "{edit}");
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn both_result_payloads_reach_callers_through_the_cached_interface() {
    let project = Project::new("results");
    project.write("main.sg", "import lib\nfn main() { match lib#read() { Ok(rows) => match rows[0] { Some(p) => print(p.x + 1)\nNone => {} }\nErr(e) => print(e.code + 1) } }");
    project.write("point.sg", "export struct P { x: Int }");
    project.write("failure.sg", "export struct E { code: Int }");
    let library = "import point as p\nimport failure as f\nexport fn read() -> Result<Array<Option<p::P>>, f::E> { return Ok([]) }";
    project.write("lib.sg", library);
    project.compare("original");
    assert!(project.check(COMPILER, true).status.success());
    for (file, field) in [
        ("point.sg", "export struct P { x: Bool }"),
        ("failure.sg", "export struct E { code: Bool }"),
    ] {
        project.write(file, field);
        project.compare("the exported payload changed");
        assert_eq!(project.check(COMPILER, true).status.code(), Some(1));
        project.write(file, &field.replace("Bool", "Int"));
        project.compare("original again");
    }
}

#[test]
fn a_cached_map_signature_tracks_the_module_that_defines_its_values() {
    let project = Project::new("map-values");
    project.write(
        "main.sg",
        "import lib\nfn main() { print(lib#make()[\"key\"][0].x + 1) }",
    );
    project.write(
        "lib.sg",
        "import point as p\nexport fn make() -> Map<String, Array<p::P>> { return Map() }",
    );
    project.write("point.sg", "export struct P { x: Int }");
    project.compare("original");
    assert!(project.check(COMPILER, true).status.success());
    project.write("point.sg", "export struct P { x: Bool }");
    project.compare("the field selected through the map changed");
    assert_eq!(project.check(COMPILER, true).status.code(), Some(1));
}

#[test]
fn adding_a_public_case_invalidates_a_cached_match() {
    let project = Project::new("enum");
    let source = "export enum Token {\n    End\n    Word(String)\n}";
    project.write("lib.sg", source);
    project.write("main.sg", "import lib as scan\nfn main() { match scan::Token#Word(\"red\") {\n    End => {}\n    Word(text) => print(text)\n} }");
    assert!(project.check(COMPILER, true).status.success());
    project.write(
        "lib.sg",
        &source.replace("End", "End\n    Space\n    Number(Int)"),
    );
    project.compare("new cases make the caller incomplete");
    let result = project.check(COMPILER, true);
    assert_eq!(result.status.code(), Some(1));
    let message = String::from_utf8_lossy(&result.stdout);
    assert!(
        message.contains("\"missing-case\"") && message.contains("Space => …, Number(value) => …"),
        "{message}"
    );
}

#[test]
fn a_caller_rechecks_array_elements_from_an_imported_factory() {
    let project = Project::new("array-elements");
    project.write(
        "main.sg",
        "import lib\nfn main() { print(lib#make()[0].x + 1) }",
    );
    project.write(
        "lib.sg",
        "import point as p\nexport fn make() -> Array<p::P> { return [p::P(x: 2)] }",
    );
    project.write("point.sg", "export struct P { x: Int }");
    let build = || {
        Command::new(COMPILER)
            .env("XDG_CACHE_HOME", project.0.join("cache"))
            .arg("build")
            .arg(project.0.join("src"))
            .arg("-o")
            .arg(project.0.join("app"))
            .output()
            .unwrap()
    };
    for _ in 0..2 {
        let built = build();
        assert!(built.status.success(), "{built:?}");
        let app = Command::new(project.0.join("app")).output().unwrap();
        assert_eq!(app.stdout, b"3\n");
    }
    project.write("point.sg", "export struct P { x: Bool }");
    project.write(
        "lib.sg",
        "import point as p\nexport fn make() -> Array<p::P> { return [p::P(x: true)] }",
    );
    project.compare("the factory signature stayed the same but its element changed");
    let rejected = build();
    assert_eq!(rejected.status.code(), Some(1), "{rejected:?}");
    assert!(
        String::from_utf8_lossy(&rejected.stderr).contains("main.sg:2:"),
        "{rejected:?}"
    );
}

#[test]
fn overwriting_a_borrowed_array_releases_the_old_contents_in_the_imported_module() {
    let project = Project::new("borrowed-store");
    project.write("main.sg", "import lib\nfn main() { let rows = [[7]]\nlet dst = [3]\nlib#take(&mut dst, &mut rows)\nprint(dst[0]) }");
    project.write("lib.sg", "export fn take(dst: &mut Array<Int>, rows: &mut Array<Array<Int>>) {\n    dst = Array#remove(&mut rows, 0)\n}");
    let root = project.0.join("src");
    let executable = project.0.join("out");
    let build = Command::new(COMPILER)
        .arg("build")
        .arg(&root)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(build.status.success(), "{build:?}");
    let output = Command::new(executable).output().unwrap();
    assert_eq!(output.stdout, b"7\n");
    project.write("main.sg", "import lib\nfn main() {}");
    let check = Command::new(COMPILER)
        .args(["check", "--no-alloc"])
        .arg(root)
        .output()
        .unwrap();
    let message = String::from_utf8_lossy(&check.stderr);
    assert!(message.contains("lib.sg:2:11: error:"), "{check:?}");
}

#[test]
fn no_alloc_sees_private_cleanup_in_a_cached_module_and_accepts_borrowed_reads() {
    let project = Project::new("allocator");
    project.write("main.sg", "import lib\nfn main() {}");
    project.write("lib.sg", "fn discard(xs: Array<Int>) {}");
    let run = |args: &[&str]| {
        let mut cmd = Command::new(COMPILER);
        cmd.env("XDG_CACHE_HOME", project.0.join("cache"))
            .args(args)
            .arg(project.0.join("src"));
        if args[0] == "build" {
            cmd.arg("-o").arg(project.0.join("out"));
        }
        cmd.output().unwrap()
    };
    for mode in ["check", "build"] {
        let warm = run(&[mode]);
        assert!(warm.status.success(), "{warm:?}");
        let reject = run(&[mode, "--no-alloc"]);
        assert_eq!(reject.status.code(), Some(1), "{reject:?}");
        let message = String::from_utf8(reject.stderr).unwrap();
        assert!(message.contains("lib.sg:1:4: error:"), "{message}");
    }
    project.write(
        "lib.sg",
        "fn snapshot(xs: &Array<Int>) {\n    Array#copy(&xs)\n}",
    );
    let reject = run(&["check", "--no-alloc"]);
    assert_eq!(reject.status.code(), Some(1));
    let message = String::from_utf8(reject.stderr).unwrap();
    assert!(message.contains("lib.sg:2:5: error:"), "{message}");
    for call in ["Array#append(&mut xs, &ys)", "Array#insert(&mut xs, 0, 1)"] {
        let add = format!("fn add(xs: &mut Array<Int>, ys: &Array<Int>) {{\n    {call}\n}}");
        project.write("lib.sg", &add);
        let reject = run(&["check", "--no-alloc"]);
        assert_eq!(reject.status.code(), Some(1));
        let message = String::from_utf8(reject.stderr).unwrap();
        assert!(message.contains("lib.sg:2:5: error:"), "{message}");
    }
    // The list that sorts a map belongs to a function that the compiler adds.
    for by in ["key", "value"] {
        let sort =
            format!("fn sort(m: &mut Map<Int, Int>) {{\n    Map#sortBy(&mut m, by: .{by})\n}}");
        project.write("lib.sg", &sort);
        for mode in ["check", "build"] {
            let reject = run(&[mode, "--no-alloc"]);
            assert_eq!(reject.status.code(), Some(1), "{reject:?}");
            let message = String::from_utf8(reject.stderr).unwrap();
            assert!(message.contains("lib.sg:2:5: error:"), "{message}");
        }
    }
    project.write(
        "lib.sg",
        "struct Row {\n    n: Int\n}\nfn sort(rows: &mut Array<Row>) {\n    Array#sortBy(&mut rows, by: .n)\n}",
    );
    let accept = run(&["check", "--no-alloc"]);
    assert!(accept.status.success(), "{accept:?}");
    for expr in [
        "\"\" + \"\"",
        "String#slice(\"\", 0, 0)",
        "String#fromInt(0)",
        "String#fromCodePoint(65)",
        "String#join(&parts, \"\")",
    ] {
        project.write(
            "lib.sg",
            &format!("fn f(parts: &Array<String>) {{\n    {expr}\n}}"),
        );
        let reject = run(&["check", "--no-alloc"]);
        assert_eq!(reject.status.code(), Some(1), "{expr}: {reject:?}");
        assert!(
            String::from_utf8_lossy(&reject.stderr).contains("lib.sg:2:"),
            "{expr}: {reject:?}"
        );
    }
    project.write("main.sg", "import lib\nfn main() { let s = lib#echo(\"é\")\nprint(String#len(s), String#byteAt(s, 1), s == \"é\") }");
    project.write(
        "lib.sg",
        "export fn echo(s: String) -> String { return s }\nfn first(xs: &Array<Int>) -> Int { return xs[0] + Array#len(&xs) }\nfn order(xs: &mut Array<Int>) { Array#sort(&mut xs) }\ntest \"works\" { let xs = [1]\nexpect(first(&xs), 2)\nlet m: Map<Int, Int> = Map()\nlet keys = Map#keys(&m)\nexpect(Array#len(&keys), 0) }",
    );
    for mode in ["check", "build"] {
        let result = run(&[mode, "--no-alloc"]);
        assert!(result.status.success(), "{result:?}");
    }
}

#[test]
fn a_public_parameter_can_have_the_name_of_an_import() {
    let project = Project::new("import-names");
    project.write(
        "main.sg",
        "import lib\nimport size\nfn main() { let size = size::Size(w: 2)\nprint(lib#area(size: size)) }",
    );
    project.write(
        "lib.sg",
        "import size\nexport fn area(size: size::Size) -> Int { return size.w * size#scale() }",
    );
    project.write(
        "size.sg",
        "export struct Size { w: Int }\nexport fn scale() -> Int { return 3 }",
    );
    project.compare("new");
    // Now the caller's check reads the published interface of the unchanged module.
    project.write(
        "main.sg",
        "import lib\nimport size\nfn main() { let size = size::Size(w: 5)\nprint(lib#area(size: size)) }",
    );
    project.compare("only the caller changed");
    assert_eq!(project.check(COMPILER, true).status.code(), Some(0));
}

#[test]
fn a_new_ownership_rule_rechecks_a_caller_that_only_knows_the_factory() {
    let project = Project::new("move");
    project.write(
        "main.sg",
        "import lib\nfn main() { let t = lib#make()\nlet u = t\nprint(u.n) }",
    );
    project.write(
        "lib.sg",
        "import tile\nexport fn make() -> tile::T { return tile::T(n: 1) }",
    );
    project.write("tile.sg", "export struct T { n: Int }");
    assert!(project.check(COMPILER, true).status.success());
    project.write("tile.sg", "export move struct T { n: Int }");
    project.compare("the same layout now has one owner");
    let errors = String::from_utf8(project.check(COMPILER, true).stdout).unwrap();
    assert!(errors.contains("move-required"), "{errors}");
    project.write(
        "main.sg",
        "import lib\nfn main() { let t = lib#make()\nlet u = move t\nprint(u.n) }",
    );
    assert!(project.check(COMPILER, true).status.success());
    project.compare("move-only declaration reread from its interface");
}

#[test]
fn field_types_invalidate_callers_and_unused_declarations() {
    let project = Project::new("nested");
    project.write(
        "main.sg",
        "import lib\nfn main() { print(lib#make().start.p.x + 1) }",
    );
    project.write("lib.sg", "import point\nexport struct Line { start: point::End }\nexport fn make() -> Line { return Line(start: point#end()) }");
    project.write("point.sg", "import coords as c\nexport struct End { p: c::Point }\nexport fn end() -> End { return End(p: c#origin()) }");
    project.write(
        "unused.sg",
        "import coords\nstruct Unused { p: coords::Extra }",
    );
    let coords =
        "export struct Point { x: Int }\nexport fn origin() -> Point { return Point(x: 3) }";
    project.write(
        "coords.sg",
        &format!("{coords}\nexport struct Extra {{ b: Bool }}"),
    );
    assert!(project.check(COMPILER, true).status.success());
    project.write(
        "coords.sg",
        &coords
            .replace("x: Int", "x: Bool")
            .replace("x: 3", "x: true"),
    );
    project.compare("changed a field three modules away and removed a private field's type");
    let errors = String::from_utf8(project.check(COMPILER, true).stdout).unwrap();
    assert!(
        errors.contains("main.sg") && errors.contains("unused.sg"),
        "{errors}"
    );
}

#[test]
fn cached_and_fresh_checks_agree_through_a_seeded_sequence_of_edits() {
    let project = Project::new("edits");
    assert!(project.check(COMPILER, true).status.success());
    // Include a cycle, an unnamed result type, a directly named struct and
    // an unused import. Shuffle the edits so each one meets different history.
    let mut edits = [
        ("lib.sg", LIB.replace("r: value", "r: value + 1")),
        ("lib.sg", LIB.replace("value", "n")),
        ("lib.sg", LIB.replace("r:", "b:")),
        ("lib.sg", LIB.replace("import main\n", "")),
        ("lib.sg", LIB.replace("r: value", "r: true")),
        ("lib.sg", "export fn make(".into()),
        ("lib.sg", LIB.into()),
        ("main.sg", MAIN.replace("import lib as l\n", "")),
        (
            "main.sg",
            MAIN.replace("l#make(value: 2)", "l::Pixel(r: 2)"),
        ),
        ("main.sg", MAIN.into()),
    ];
    let mut seed = 471_u32;
    for _ in 0..3 {
        for i in (0..edits.len()).rev() {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            edits.swap(i, seed as usize % (i + 1));
            let (name, text) = &edits[i];
            project.write(name, text);
            project.compare(text);
        }
    }
    project.write("lib.sg", LIB);
    project.write("main.sg", MAIN);
    project.compare("restored");
    for name in ["unused.sg", "lib.sg", "main.sg"] {
        fs::remove_file(project.0.join("src").join(name)).unwrap();
        project.compare(name);
    }
}

#[test]
fn damaged_entries_are_repaired_and_another_compiler_uses_its_own_entries() {
    let project = Project::new("damage");
    assert!(project.check(COMPILER, false).status.success());
    assert!(project.entries().is_empty());
    assert!(project.check(COMPILER, true).status.success());
    let entries = project.entries();
    assert_eq!(entries.len(), 3);
    for path in &entries {
        fs::write(path, b"damaged").unwrap();
    }
    assert!(project.check(COMPILER, false).status.success());
    assert!(entries.iter().all(|p| fs::read(p).unwrap() == b"damaged"));
    project.compare("damaged");
    assert!(entries.iter().all(|p| fs::read(p).unwrap() != b"damaged"));
    let other = project.0.join("another-sugu");
    // Copied by another process. A process started by a test beside this one
    // would briefly inherit our open file, and Linux refuses to run a file that
    // is open for writing.
    let copied = Command::new("cp").arg(COMPILER).arg(&other).status();
    assert!(copied.unwrap().success());
    assert!(project.check(&other, true).status.success());
    assert_eq!(project.entries().len(), 6);
}

#[test]
fn a_list_function_that_allocates_is_reported_once_at_its_call() {
    let project = Project::new("allocator-lists");
    project.write(
        "main.sg",
        "fn f(m: &Map<Int, Int>) {\n    Map#keys(&m)\n}\nfn g(xs: &mut Array<Int>) { Array#sort(&mut xs) }\nfn main() {}",
    );
    let check = Command::new(COMPILER)
        .args(["check", "--no-alloc"])
        .arg(project.0.join("src"))
        .output()
        .unwrap();
    let message = String::from_utf8(check.stderr).unwrap();
    assert_eq!(message.lines().count(), 1, "{message}");
    assert!(message.contains("main.sg:2:5: error:"), "{message}");
}
