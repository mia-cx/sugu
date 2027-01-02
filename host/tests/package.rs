//! Package loading, cross-module diagnostics and execution through the CLI.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn sugu(command: &str, path: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sugu"))
        .arg(command)
        .arg(path)
        .output()
        .unwrap()
}

struct Package(PathBuf);

impl Package {
    fn new(name: &str) -> Self {
        let path =
            Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn write(&self, name: &str, source: &str) {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, source).unwrap();
    }
}

impl Drop for Package {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn an_app_import_explains_why_the_cli_cannot_check_a_plugin() {
    let dir = Package::new("plugin");
    let file = dir.0.join("main.sg");
    for module in ["std::jobs", "host::image"] {
        dir.write(
            "main.sg",
            &format!(
                "import {module} as tasks\nimport host::other\nfn preview() needs {{Jobs}} {{}}"
            ),
        );
        for path in [&file, &dir.0] {
            let result = sugu("check", path);
            assert_eq!(result.status.code(), Some(1));
            assert_eq!(
                String::from_utf8(result.stderr).unwrap(),
                format!(
                    "{}:1:8: error: only an app offers `{module}`, so this command can't check a plugin that uses it\n",
                    file.display()
                )
            );
        }
    }

    dir.write("other.sg", "import missing\nfn helper() {}");
    let result = Command::new(env!("CARGO_BIN_EXE_sugu"))
        .args(["check", "--json"])
        .arg(&dir.0)
        .output()
        .unwrap();
    let errors = String::from_utf8(result.stdout).unwrap();
    assert_eq!(
        errors.matches("\"code\":\"unknown-module\"").count(),
        2,
        "{errors}"
    );
    assert!(errors.contains("no module named `missing`"), "{errors}");
    assert!(
        errors.contains("only an app offers `host::image`"),
        "{errors}"
    );
}

#[test]
fn main_with_local_imports_stands_for_its_folder() {
    let dir = Package::new("entry");
    dir.write(
        "main.sg",
        "import lib\nfn main() { print(lib#name()) }\ntest \"main\" { expect(lib#name(), \"lib\") }",
    );
    dir.write(
        "lib.sg",
        "export fn name() -> String { return \"lib\" }\ntest \"lib\" { expect(name(), \"lib\") }",
    );
    let main = dir.0.join("main.sg");
    assert!(sugu("check", &main).status.success());
    assert_eq!(sugu("run", &main).stdout, b"lib\n");
    assert_eq!(sugu("test", &main).stdout, b"2 passed, 0 failed\n");
    // Next to the file, its name has no folder.
    let result = Command::new(env!("CARGO_BIN_EXE_sugu"))
        .arg("main.sg")
        .current_dir(&dir.0)
        .output()
        .unwrap();
    assert_eq!(result.stdout, b"lib\n");

    dir.write("broken.sg", "fn broken() -> Int { return true }");
    let result = sugu("check", &main);
    assert_eq!(result.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&result.stderr).contains("broken.sg"));
    assert!(sugu("run", &main).status.success());
}

#[test]
fn a_folder_with_its_own_main_is_another_program() {
    let dir = Package::new("nested");
    dir.write("main.sg", "import lib\nfn main() { print(lib#name()) }\n");
    dir.write("lib.sg", "export fn name() -> String { return \"new\" }\n");
    // A copy from before `lib` got its name. Its own import means its own file.
    dir.write(
        "old/main.sg",
        "import lib\nfn main() { print(lib#title()) }\n",
    );
    dir.write(
        "old/lib.sg",
        "export fn title() -> String { return \"old\" }\n",
    );
    dir.write("old/part/unfinished.sg", "fn broken( {");
    dir.write("part/unused.sg", "fn unused() -> Int { return 1 }\n");
    for command in ["check", "test"] {
        let result = sugu(command, &dir.0);
        assert!(result.status.success(), "{command}: {result:?}");
    }
    assert_eq!(sugu("run", &dir.0).stdout, b"new\n");
    let listed = sugu("interface", &dir.0).stdout;
    assert!(!String::from_utf8(listed).unwrap().contains("title"));
    // Modules below the program itself still count, imported or not.
    dir.write("part/unused.sg", "fn unused() -> Int { return true }\n");
    assert!(!sugu("check", &dir.0).status.success());
    dir.write("part/unused.sg", "fn unused() -> Int { return 1 }\n");

    // The inner one is a program like any other.
    let old = dir.0.join("old");
    assert!(!sugu("check", &old).status.success());
    fs::remove_dir_all(old.join("part")).unwrap();
    assert!(sugu("check", &old).status.success());
    assert_eq!(sugu("run", &old).stdout, b"old\n");
}

#[test]
fn no_import_leads_into_another_program() {
    let dir = Package::new("crossing");
    dir.write(
        "main.sg",
        "import old::lib\nfn main() { print(lib#name()) }\n",
    );
    dir.write(
        "old/lib.sg",
        "export fn name() -> String { return \"lib\" }\n",
    );
    // While it's only a folder, it's part of the program. The cache has seen it that way.
    for command in ["check", "run"] {
        assert!(sugu(command, &dir.0).status.success());
    }
    dir.write("old/main.sg", "fn main() {}\n");
    dir.write(
        "other.sg",
        "import old::lib\nexport fn name() -> String { return lib#name() }\n",
    );
    let old = dir.0.join("old");
    let expected = format!(
        "main.sg:1:8: error: no module named `old::lib` here, because `{0}` has a `main.sg` and is a program of its own. Check that one with `sugu check {0}`\n",
        old.display()
    );
    for command in ["check", "run", "test"] {
        let result = sugu(command, &dir.0);
        let message = String::from_utf8(result.stderr).unwrap();
        assert_eq!(result.status.code(), Some(1), "{command}");
        assert!(message.contains(&expected), "{command}: {message}");
        // `run` doesn't reach the other file that imports it.
        let files = if command == "run" { 1 } else { 2 };
        assert_eq!(message.lines().count(), files, "{command}: {message}");
    }
    fs::remove_file(old.join("main.sg")).unwrap();
    assert!(sugu("run", &dir.0).status.success());
}

#[test]
fn interface_looks_only_at_what_public_declarations_import() {
    let dir = Package::new("nested-interface");
    dir.write("main.sg", "fn main() {}\n");
    dir.write("old/main.sg", "fn main() {}\n");
    dir.write("old/lib.sg", "export struct Card {\n    n: Int\n}\n");
    let body = "fn inner(card: &lib::Card) -> Int { return card.n }\n";
    dir.write(
        "private.sg",
        &format!("import old::lib\nexport fn f() -> Int {{ return 1 }}\n{body}"),
    );
    for path in [dir.0.join("private.sg"), dir.0.clone()] {
        let result = sugu("interface", &path);
        assert!(result.status.success(), "{result:?}");
        let text = String::from_utf8(result.stdout).unwrap();
        assert!(text.ends_with("fn f() -> Int\n"), "{text}");
    }
    assert!(!sugu("check", &dir.0).status.success());

    dir.write("private.sg", &format!("import old::lib\nexport {body}"));
    for path in [dir.0.join("private.sg"), dir.0.clone()] {
        let result = sugu("interface", &path);
        let message = String::from_utf8(result.stderr).unwrap();
        assert!(message.contains("is a program of its own"), "{message}");
        assert_eq!(message.lines().count(), 1, "{message}");
    }
}

#[test]
fn fmt_formats_a_folder_of_programs_but_not_a_program_in_another() {
    let dir = Package::new("fmt-nested");
    let (ugly, neat) = ("fn main(){}\n", "fn main() {}\n");
    dir.write("one/main.sg", ugly);
    dir.write("two/main.sg", ugly);
    assert!(sugu("fmt", &dir.0).status.success());
    for name in ["one/main.sg", "two/main.sg"] {
        assert_eq!(fs::read_to_string(dir.0.join(name)).unwrap(), neat);
    }
    dir.write("main.sg", ugly);
    dir.write("one/main.sg", ugly);
    assert!(sugu("fmt", &dir.0).status.success());
    assert_eq!(fs::read_to_string(dir.0.join("main.sg")).unwrap(), neat);
    assert_eq!(fs::read_to_string(dir.0.join("one/main.sg")).unwrap(), ugly);
}

#[test]
fn main_on_its_own_ignores_its_neighbours() {
    let dir = Package::new("alone");
    dir.write(
        "main.sg",
        "import std::math\nfn main() { print(math#abs(-1)) }",
    );
    dir.write("broken.sg", "fn broken() -> Int { return true }");
    let main = dir.0.join("main.sg");
    assert!(sugu("check", &main).status.success());
    assert_eq!(sugu("run", &main).stdout, b"1\n");
}

#[test]
fn checking_or_testing_a_module_covers_its_program() {
    let dir = Package::new("check-module");
    dir.write("main.sg", "import net::lib\nfn main() { lib#go(1) }\n");
    dir.write(
        "net/lib.sg",
        "export fn go(n: Int) -> Int { return n }\ntest \"go\" { expect(go(2), 2) }\n",
    );
    dir.write("script.sg", "fn main() { print(1) }\n");
    let lib = dir.0.join("net/lib.sg");
    assert!(sugu("check", &lib).status.success());
    assert_eq!(sugu("test", &lib).stdout, b"1 passed, 0 failed\n");

    // A mistake in the caller counts, and messages keep the spelling of the path.
    dir.write("main.sg", "import net::lib\nfn main() { lib#go(true) }\n");
    let inside = |folder: &str, file: &str| {
        let result = Command::new(env!("CARGO_BIN_EXE_sugu"))
            .args(["check", file])
            .current_dir(dir.0.join(folder))
            .output()
            .unwrap();
        String::from_utf8(result.stderr).unwrap()
    };
    let message = inside("", "net/lib.sg");
    assert!(message.starts_with("./main.sg:2:20: error:"), "{message}");
    // The program starts above this folder.
    let main = dir.0.canonicalize().unwrap().join("main.sg");
    let message = inside("net", "lib.sg");
    assert!(
        message.starts_with(&format!("{}:2:20: error:", main.display())),
        "{message}"
    );
    // Through a link, the folder above may not be that of the program.
    #[cfg(unix)]
    {
        std::fs::create_dir(dir.0.join("links")).unwrap();
        std::os::unix::fs::symlink(dir.0.join("net"), dir.0.join("links/net")).unwrap();
        let message = inside("", "links/net/lib.sg");
        assert!(
            message.starts_with(&format!("{}:2:20: error:", main.display())),
            "{message}"
        );
    }
    // A file that works alone stays alone.
    assert!(sugu("check", &dir.0.join("script.sg")).status.success());

    // In a folder with its own main.sg, that is the program.
    dir.write("net/main.sg", "import lib\nfn main() { lib#go(1) }\n");
    assert!(sugu("check", &lib).status.success());
}

#[test]
fn running_one_module_points_to_the_folder_to_run() {
    let dir = Package::new("run-module");
    dir.write("main.sg", "import lib\nfn main() { lib#go() }");
    dir.write("lib.sg", "export fn go() {}");
    let result = sugu("run", &dir.0.join("lib.sg"));
    let message = String::from_utf8(result.stderr).unwrap();
    assert_eq!(result.status.code(), Some(1));
    let folder = dir.0.canonicalize().unwrap();
    assert!(
        message.contains(&format!("folder `{}`", folder.display())),
        "{message}"
    );
}

#[test]
fn an_import_can_call_back_into_the_entry_module() {
    let dir = Package::new("cycle");
    dir.write(
        "main.sg",
        r#"import nested::other as peer
export fn show() -> String { return "main" }
fn main() { print(peer#show(), show()) }
"#,
    );
    dir.write(
        "nested/other.sg",
        r#"import main as entry
export fn show() -> String {
    print(entry#show())
    return "other"
}
"#,
    );
    let check = sugu("check", &dir.0);
    let run = sugu("run", &dir.0);
    for result in [&check, &run] {
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    assert!(check.stdout.is_empty());
    assert_eq!(run.stdout, b"main\nother main\n");
}

#[test]
fn exported_signatures_keep_the_defining_module_through_a_cycle() {
    let dir = Package::new("signatures");
    dir.write(
        "main.sg",
        "import plugin\nfn main() { let p = plugin#make()\nplugin#edit(&mut p)\nprint(p.r) }",
    );
    dir.write("plugin.sg", "import image::color as c\nimport main\nexport struct Settings { n: Int }\n/// A starting pixel.\nexport fn make() -> c::Pixel { return c::Pixel(r: 7) }\nexport fn edit(p: &mut c::Pixel) { p.r = p.r + 1 }");
    dir.write("image/color.sg", "import plugin\nexport struct Pixel { r: Int }\nexport fn settings() -> plugin::Settings { return plugin::Settings(n: 1) }");
    let run = sugu("run", &dir.0);
    assert!(run.status.success(), "{run:?}");
    assert_eq!(run.stdout, b"8\n");
    let published = sugu::package::interfaces(&dir.0).unwrap();
    let plugin = &published
        .iter()
        .find(|(_, i)| i.path == "plugin")
        .unwrap()
        .1;
    let text = plugin.to_string();
    let color = &published
        .iter()
        .find(|(_, i)| i.path == "image::color")
        .unwrap()
        .1;
    for rendered in [text.clone(), format!("{plugin:#}")] {
        let read = sugu::interface::Interface::parse_with("plugin", &rendered, &[color]).unwrap();
        assert_eq!(read.to_string(), rendered);
        for (f, original) in read.exports.iter().zip(&plugin.exports) {
            assert_eq!(f.signature, original.signature);
            assert_eq!(f.fingerprint, original.fingerprint);
        }
    }
    assert_eq!(
        text,
        "import image::color as c\n\nstruct Settings {\n    n: Int\n}\n\n/// A starting pixel.\nfn make() -> c::Pixel\n\nfn edit(p: &mut c::Pixel)\n"
    );
    let import = text.lines().next().unwrap();
    dir.write(
        "client.sg",
        &format!("{import}\nimport plugin\nfn use(p: c::Pixel) {{ plugin#edit(&mut p) }}"),
    );
    assert!(sugu("check", &dir.0).status.success());
}

#[test]
fn modules_can_contain_each_others_types_until_a_field_would_contain_itself() {
    let dir = Package::new("nested-cycle");
    dir.write(
        "main.sg",
        "import shape\nfn main() { print(shape#make().line.to.x) }",
    );
    let shape = "import geom::point as p\nexport struct Drawing { line: Line }\nexport struct Line { to: p::Point }\nexport fn make() -> Drawing { return Drawing(line: Line(to: p::Point(x: 7))) }";
    dir.write("shape.sg", shape);
    dir.write(
        "geom/point.sg",
        "import shape\nexport struct Point { x: Int }\nexport struct Other { d: shape::Drawing }",
    );
    let run = sugu("run", &dir.0);
    assert_eq!(run.stdout, b"7\n", "{run:?}");
    let modules = sugu::package::interfaces(&dir.0).unwrap();
    let get = |path| &modules.iter().find(|(_, i)| i.path == path).unwrap().1;
    let drawing = get("shape");
    let text = drawing.to_string();
    assert!(
        text.contains("line: Line") && text.contains("to: p::Point"),
        "{text}"
    );
    let read =
        sugu::interface::Interface::parse_with("shape", &text, &[get("geom::point")]).unwrap();
    assert_eq!(read.types, drawing.types);

    dir.write(
        "geom/point.sg",
        "import shape\nexport struct Point { x: shape::Drawing }",
    );
    let failed = sugu("check", &dir.0);
    let error = String::from_utf8(failed.stderr).unwrap();
    assert!(error.contains("contain itself"), "{error}");

    dir.write("geom/point.sg", "export struct Point { x: Int }");
    dir.write(
        "shape.sg",
        &shape.replace("export struct Line", "struct Line"),
    );
    let failed = sugu("interface", &dir.0);
    let error = String::from_utf8(failed.stderr).unwrap();
    assert!(error.contains("export the struct `Line`"), "{error}");
}

#[test]
fn a_missing_module_in_a_public_signature_is_reported_once() {
    let dir = Package::new("missing-public");
    dir.write(
        "main.sg",
        "import missing\nexport fn f(x: missing::T) {}\nfn main() {}",
    );
    for action in ["check", "interface"] {
        let result = sugu(action, &dir.0);
        assert_eq!(result.status.code(), Some(1));
        let error = String::from_utf8(result.stderr).unwrap();
        assert_eq!(error.lines().count(), 1);
        assert!(error.contains("no module named `missing`"), "{error}");
    }
}

#[test]
fn inverting_a_pixel_changes_only_the_copys_rgb_channels() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/pixel");
    let scratch = Package::new("pixel");
    let exe = scratch.0.join("invert");
    let build = Command::new(env!("CARGO_BIN_EXE_sugu"))
        .arg("build")
        .arg(&path)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    for result in [sugu("run", &path), Command::new(exe).output().unwrap()] {
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(result.stdout, b"12 34 56 128\n243 221 199 128\n");
    }
}

#[test]
fn types_from_different_modules_are_distinct_even_with_the_same_fields() {
    let dir = Package::new("identity");
    dir.write(
        "first.sg",
        "export struct Pixel { r: Int }\nexport fn read(p: Pixel) -> Int { return p.r }",
    );
    dir.write("second.sg", "export struct Pixel { r: Int }");
    dir.write(
        "main.sg",
        "import first\nimport second as other\nfn main() { print(first#read(other::Pixel(r: 1))) }",
    );
    let result = sugu("check", &dir.0);
    assert_eq!(result.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&result.stderr)
            .contains("expects first::Pixel, found second::Pixel")
    );
}

#[test]
fn the_bayer_example_prints_ditherettes_eight_rows() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/bayer");
    let run = sugu("run", &path);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    // Ditherette's bayer_value(x, y, 8), frozen at bccea972.
    assert_eq!(
        run.stdout,
        b"\
0 32 8 40 2 34 10 42
48 16 56 24 50 18 58 26
12 44 4 36 14 46 6 38
60 28 52 20 62 30 54 22
3 35 11 43 1 33 9 41
51 19 59 27 49 17 57 25
15 47 7 39 13 45 5 37
63 31 55 23 61 29 53 21
"
    );
}

#[test]
fn import_errors_name_the_caller_and_the_missing_or_mistyped_item() {
    let dir = Package::new("errors");
    dir.write("main.sg", "import lib\nfn main() { lib#go() }");
    dir.write("lib.sg", "import missing\nexport fn go() {}");
    let absent = sugu("check", &dir.0);
    assert_eq!(absent.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(absent.stderr).unwrap(),
        format!(
            "{}:1:8: error: no module named `missing`\n",
            dir.0.join("lib.sg").display()
        )
    );
    dir.write("lib.sg", "fn private() {}\nexport fn go(n: Int) {}");
    dir.write("main.sg", "import lib\nfn a() { lib#private() }\nfn b() { lib#missing() }\nfn main() { lib#go(n: true) }");
    let path = dir.0.join("main.sg");
    let path = path.display();
    for command in ["check", "run"] {
        let result = sugu(command, &dir.0);
        assert_eq!(result.status.code(), Some(1));
        assert_eq!(
            String::from_utf8(result.stderr).unwrap(),
            format!(
                "\
{path}:2:14: error: module `lib` does not export `private`
{path}:3:14: error: module `lib` does not export `missing`
{path}:4:23: error: argument `n` of `go` expects Int, found Bool
"
            )
        );
    }
}

#[test]
fn check_reports_every_broken_file_and_nothing_that_only_follows_from_one() {
    let dir = Package::new("broken");
    // Calls into `syntax` can't be checked until it parses. The rest can.
    dir.write("main.sg", "import user\nfn main() { user#go(missing) }");
    dir.write(
        "user.sg",
        "import syntax\nexport fn go() { syntax#go() }\nfn b() { print(missing) }\nfn red(p: syntax::Pixel) -> Int { return p.r }\nfn other() { red(1) }",
    );
    dir.write("syntax.sg", "export fn go( {}");
    dir.write("types.sg", "export fn go(x: Foo) {}");
    fs::write(dir.0.join("utf8.sg"), b"fn a() {}\n\xff").unwrap();
    // Editors and tools leave files like these next to the sources.
    dir.write(".cache/old.sg", "fn (");
    dir.write(".#main.sg", "fn (");
    let check = sugu("check", &dir.0);
    assert_eq!(check.status.code(), Some(1));
    let stderr = String::from_utf8(check.stderr).unwrap();
    let prefix = format!("{}/", dir.0.display());
    let places: Vec<_> = stderr
        .lines()
        .map(|line| line.strip_prefix(&prefix).unwrap())
        .map(|line| line.split_once(": error").unwrap().0)
        .collect();
    assert_eq!(
        places,
        [
            "main.sg:2:21",
            "syntax.sg:1:15",
            "types.sg:1:17",
            "user.sg:3:16",
            "utf8.sg:2:1"
        ]
    );
}

#[test]
fn interface_prints_the_exports_of_a_file_or_of_every_module() {
    let dir = Package::new("interface");
    dir.write("main.sg", "import lib\nfn main() { print(lib#half(4)) }");
    dir.write(
        "lib.sg",
        "/// Rounds down.\nexport fn half(n: Int) -> Int { return whole(n) / 2 }\nfn whole(n: Int) -> Int { return n }",
    );
    dir.write("deep/other.sg", "/// Red.\nexport struct Pixel { r: Int }");
    let lib = dir.0.join("lib.sg");
    let other = dir.0.join("deep/other.sg");
    let package = sugu("interface", &dir.0);
    assert_eq!(package.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(package.stdout).unwrap(),
        format!(
            "// {}\n/// Red.\nstruct Pixel {{\n    r: Int\n}}\n\n// {}\n/// Rounds down.\nfn half(n: Int) -> Int\n",
            other.display(),
            lib.display()
        )
    );
    for (path, expected) in [
        (other, "struct Pixel {\n    r: Int\n}"),
        (lib, "fn half(n: Int) -> Int"),
    ] {
        let file = Command::new(env!("CARGO_BIN_EXE_sugu"))
            .args(["interface", "--no-docs"])
            .arg(&path)
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8(file.stdout).unwrap(),
            format!("// {}\n{expected}\n", path.display())
        );
    }
}

#[test]
fn one_file_resolves_only_its_public_imports_from_the_nearest_package() {
    let dir = Package::new("one-interface");
    dir.write("main.sg", "fn main() {}");
    dir.write("pkg/main.sg", "unfinished");
    dir.write("pkg/private.sg", "unfinished");
    dir.write("pkg/channel.sg", "export struct Channel { value: Int }");
    dir.write(
        "pkg/color.sg",
        "import channel\nexport struct Pixel { r: channel::Channel }",
    );
    dir.write(
        "pkg/net/plugin.sg",
        "import color as c\nimport private\nexport fn paint(p: c::Pixel) { private#missing() }",
    );
    let file = Command::new(env!("CARGO_BIN_EXE_sugu"))
        .current_dir(dir.0.join("pkg/net"))
        .args(["interface", "./plugin.sg"])
        .output()
        .unwrap();
    assert!(file.status.success(), "{file:?}");
    assert_eq!(
        file.stdout,
        b"// ./plugin.sg\nimport color as c\n\nfn paint(p: c::Pixel)\n"
    );
}

#[test]
fn a_missing_public_dependency_names_its_importer_and_the_inferred_package() {
    let dir = Package::new("missing-dependency");
    dir.write("main.sg", "fn main() {}");
    dir.write(
        "plugin.sg",
        "import image::color\nexport fn paint(p: color::Pixel) {}",
    );
    dir.write(
        "image/color.sg",
        "import channel\nexport struct Pixel { r: channel::Channel }",
    );
    let file = sugu("interface", &dir.0.join("plugin.sg"));
    let root = dir.0.canonicalize().unwrap();
    assert_eq!(file.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(file.stderr).unwrap(),
        format!(
            "{}:1:8: error: no module named `channel` in package `{}`\n",
            root.join("image/color.sg").display(),
            root.display()
        )
    );
}

#[test]
fn an_exported_struct_cannot_share_a_name_with_a_private_one() {
    let dir = Package::new("duplicate-struct");
    let public = "export struct Pixel { b: Bool }";
    let private = "struct Pixel { r: Int }";
    for source in [
        format!("{public}\n{private}"),
        format!("{private}\n{public}"),
    ] {
        dir.write("color.sg", &source);
        let result = sugu("interface", &dir.0);
        assert_eq!(result.status.code(), Some(1));
        assert!(
            String::from_utf8(result.stderr)
                .unwrap()
                .contains("the name `Pixel` is already taken")
        );
    }
}

#[test]
#[cfg(unix)]
fn a_folder_that_cannot_be_listed_is_the_only_error_about_its_modules() {
    use std::os::unix::fs::PermissionsExt;

    let dir = Package::new("closed");
    dir.write(
        "main.sg",
        "import closed::lib\nfn main() { lib#go() }\nfn a() { print(missing) }",
    );
    dir.write("closed/lib.sg", "export fn go() { }");
    let closed = dir.0.join("closed");
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
    // Root can list it anyway, as in some containers.
    let listed = fs::read_dir(&closed).is_ok();
    let check = sugu("check", &dir.0);
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o700)).unwrap();
    if listed {
        return;
    }
    let stderr = String::from_utf8(check.stderr).unwrap();
    let lines: Vec<_> = stderr.lines().collect();
    assert_eq!(lines.len(), 2, "{stderr}");
    assert!(lines[0].contains("cannot read"), "{stderr}");
    assert!(lines[1].contains("main.sg:3:16: error"), "{stderr}");
}

#[test]
#[cfg(unix)]
fn run_does_not_open_unrelated_directories() {
    use std::os::unix::fs::PermissionsExt;

    let dir = Package::new("unrelated");
    dir.write("main.sg", "import lib\nfn main() { lib#show() }");
    dir.write("lib.sg", "export fn show() { print(42) }");
    let private = dir.0.join("private");
    fs::create_dir(&private).unwrap();
    fs::set_permissions(&private, fs::Permissions::from_mode(0o000)).unwrap();
    let run = sugu("run", &dir.0);
    fs::set_permissions(&private, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(run.stdout, b"42\n");
}

#[test]
fn check_includes_unused_files_and_run_reports_the_active_source() {
    let dir = Package::new("unreached");
    dir.write(
        "main.sg",
        "import nested::lib\nfn main() { print(lib#fail()) }",
    );
    dir.write("nested/lib.sg", "export fn fail() -> Int { return 1 / 0 }");
    dir.write("unused.sg", "fn unfinished() { print(missing) }");
    let check = sugu("check", &dir.0);
    assert_eq!(check.status.code(), Some(1));
    assert!(
        String::from_utf8(check.stderr)
            .unwrap()
            .contains("unused.sg:1:25: error: unknown variable `missing`")
    );
    dir.write("not-a-name/lib.sg", "export fn hidden() {}");
    let invalid = sugu("check", &dir.0);
    assert_eq!(invalid.status.code(), Some(1));
    assert!(
        String::from_utf8(invalid.stderr)
            .unwrap()
            .contains("invalid module path")
    );
    let run = sugu("run", &dir.0);
    assert_eq!(run.status.code(), Some(101));
    assert_eq!(
        String::from_utf8(run.stderr).unwrap(),
        format!(
            "panic: division by zero\n  at {}:1:36\n",
            dir.0.join("nested/lib.sg").display()
        )
    );
}

#[test]
fn a_build_prints_the_same_and_never_replaces_source_files() {
    let dir = Package::new("build");
    dir.write(
        "main.sg",
        "import lib\nfn main() { print(lib#half(9), \"done\") }",
    );
    dir.write(
        "lib.sg",
        "export fn half(n: Int) -> Int { return n / two() }\nfn two() -> Int { return 2 }",
    );
    dir.write("draft.sg", "not imported yet");
    let build = |output: &str| {
        Command::new(env!("CARGO_BIN_EXE_sugu"))
            .args(["build", "--no-cache", "-o"])
            .arg(dir.0.join(output))
            .arg(&dir.0)
            .output()
            .unwrap()
    };

    let built = build("program");
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let native = Command::new(dir.0.join("program")).output().unwrap();
    assert_eq!(native.stdout, b"4 done\n");
    assert_eq!(sugu("run", &dir.0).stdout, native.stdout);

    for source in ["lib.sg", "draft.sg"] {
        let before = fs::read(dir.0.join(source)).unwrap();
        let refused = build(source);
        assert_eq!(refused.status.code(), Some(1));
        assert!(
            String::from_utf8(refused.stderr)
                .unwrap()
                .contains("refusing to overwrite the source file")
        );
        assert_eq!(fs::read(dir.0.join(source)).unwrap(), before);
    }

    #[cfg(unix)]
    for (link, target) in [
        ("linked.sg", "notes.txt"),
        ("dangling.sg", "nowhere"),
        ("innocent", "draft.sg"),
    ] {
        dir.write("notes.txt", "a source under another name");
        std::os::unix::fs::symlink(target, dir.0.join(link)).unwrap();
        let before = fs::read(dir.0.join(link)).ok();
        assert_eq!(build(link).status.code(), Some(1), "{link}");
        assert_eq!(fs::read_link(dir.0.join(link)).unwrap(), Path::new(target));
        assert_eq!(fs::read(dir.0.join(link)).ok(), before);
    }
}

#[test]
fn check_warns_about_a_whole_function_and_keeps_success_and_json() {
    let dir = Package::new("repeated-file");
    let file = dir.0.join("one.sg");
    // 20 tokens each, including fn and the closing brace. The last two have 19.
    dir.write(
        "one.sg",
        r#"fn z(a: Int) -> Int {
    let n = -a
    return n * 2
}
fn a(b: Int) -> Int {
    // layout and local names don't count
    let x= -b
    return x*2
}
fn short(n: Int) -> Int { return n + 1 + 2 + 3 }
fn small(x: Int) -> Int { return x + 1 + 2 + 3 }
fn main() { print(a(2)) }"#,
    );
    let output = sugu("check", &file);
    assert!(output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        format!(
            "{0}:5:4: warning: `a` does the same as `z` at {0}:1. Call that one instead.\n",
            file.display()
        )
    );
    for args in [
        &["check", "--json"][..],
        &["test"],
        &["run"],
        &["emit", "js"],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_sugu"))
            .args(args)
            .arg(&file)
            .output()
            .unwrap();
        assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
        if args[0] == "check" {
            assert_eq!(out.stdout, b"[]\n");
        }
    }
}

#[test]
fn a_repeat_compares_values_types_callees_and_public_labels() {
    let dir = Package::new("repeated-types");
    dir.write(
        "main.sg",
        r#"fn main() {}
fn one(a: Int) -> Int { return a }
fn two(a: Int) -> Int { return a }
fn left(x: Int) -> Int { let n = one(x) + 1
    return n }
fn right(x: Int) -> Int { let n = two(x) + 1
    return n }
fn other(x: Int) -> Int { let n = one(x) + 2
    return n }
fn diff(x: Int) -> Int { let n = one(x) - 1
    return n }
export fn first(a: Int) -> Int { let v = a + 2
    return v + 3 }
export fn second(b: Int) -> Int { let v = b + 2
    return v + 3 }
fn show(a: String, b: String) { print(a, b) }
fn red(n: Int) { show(a: "red", b: "blue")
    print(n) }
fn blue(n: Int) { show(b: "red", a: "blue")
    print(n) }
fn same(n: Int) { show(b: "blue", a: "red")
    print(n) }
fn ints(n: Int) { print("a", n, "b", n, "c") }
fn bools(n: Bool) { print("a", n, "b", n, "c") }"#,
    );
    let out = sugu("check", &dir.0);
    assert!(out.status.success(), "{out:?}");
    let warning = String::from_utf8(out.stderr).unwrap();
    assert_eq!(warning.lines().count(), 1, "{warning}");
    assert!(
        warning.contains("`same` does the same as `red`"),
        "{warning}"
    );
}

#[test]
fn repeats_survive_cached_edits_and_never_suggest_a_cycle() {
    let dir = Package::new("repeated-modules");
    let check = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_sugu"))
            .env("XDG_CACHE_HOME", dir.0.join(".cache"))
            .arg("check")
            .args(args)
            .arg(&dir.0)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stderr).unwrap()
    };
    let body = "fn value(n: Int) -> Int { let x = n + 1\nreturn x * 2 }";
    dir.write("main.sg", "fn main() {}");
    dir.write("a.sg", body);
    dir.write("z.sg", body);
    let warning = check(&[]);
    assert_eq!(
        warning,
        format!(
            "{0}/z.sg:1:4: warning: `value` does the same as `value` at {0}/a.sg:1. Export that one and import it here.\n",
            dir.0.display()
        )
    );
    assert_eq!(check(&[]), warning);
    assert_eq!(check(&["--no-cache"]), warning);
    dir.write("main.sg", "fn main() { print(3) }");
    assert_eq!(check(&[]), warning);
    dir.write("z.sg", &body.replace(" * 2", " * 3"));
    assert!(check(&[]).is_empty());
    dir.write("z.sg", body);
    dir.write("a.sg", &format!("import middle\n{body}"));
    dir.write("middle.sg", "import z\nfn helper() {}");
    let cycle = check(&[]);
    assert!(cycle.ends_with("/a.sg:2.\n"), "{cycle}");
    assert_eq!(check(&[]), cycle);
    dir.write("middle.sg", "fn helper() {}");
    assert!(check(&[]).ends_with("Export that one and import it here.\n"));
    dir.write("a.sg", &format!("export {body}"));
    assert!(check(&[]).ends_with("Import that one here.\n"));
    dir.write("z.sg", &format!("import a as original\n{body}"));
    assert!(check(&[]).ends_with("Call that one instead.\n"));
}
