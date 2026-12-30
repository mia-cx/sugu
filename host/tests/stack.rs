//! Deep calls end in a panic with a place, never in a crash, however large the
//! variables and however small the stack.
#![cfg(unix)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Program(PathBuf);

impl Program {
    /// A function that calls itself `depth` times. Each call keeps a copy of a
    /// struct with this many numbers, and needs it after the inner call.
    fn new(name: &str, numbers: usize, depth: usize) -> Self {
        let fields: String = (0..numbers).map(|n| format!("f{n}: Int\n")).collect();
        let values: Vec<_> = (0..numbers).map(|n| format!("f{n}: 1")).collect();
        let source = format!(
            "struct Big {{\n{fields}}}\nfn down(b: &Big, n: Int) -> Int {{\nif n == 0 {{ return 0 }}\nlet own = b\nown.f0 = n\nreturn down(&own, n - 1) + own.f0 - n + 1\n}}\nfn main() {{\nlet b = Big({})\nprint(down(&b, {depth}))\n}}\n",
            values.join(", ")
        );
        Self::from_source(name, &source)
    }

    fn from_source(name: &str, source: &str) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("stack-{name}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("a.sg"), source).unwrap();
        Program(dir)
    }

    fn sugu(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_sugu"))
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap()
    }

    /// Runs the native program with a stack of this many kilobytes.
    fn native(&self, stack: &str) -> Output {
        let built = self.sugu(&["build", "--no-cache", "a.sg", "-o", "program"]);
        assert!(built.status.success(), "{built:?}");
        Command::new("sh")
            .args(["-c", &format!("ulimit -s {stack} && exec ./program")])
            .current_dir(&self.0)
            .output()
            .unwrap()
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn prints(output: &Output, text: &str) {
    assert!(output.status.success(), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), text);
}

fn panics(output: &Output, message: &str) {
    assert_eq!(output.status.code(), Some(101), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let first = stderr.lines().next();
    assert_eq!(first, Some(format!("panic: {message}").as_str()));
    assert!(stderr.contains("  at a.sg:"), "{stderr}");
}

#[test]
fn ordinary_calls_reach_the_limit_for_calls() {
    let program = Program::new("ordinary", 16, 9_990);
    prints(&program.native("8192"), "9990\n");
    prints(&program.sugu(&["run", "a.sg"]), "9990\n");
}

#[test]
fn large_variables_end_in_a_panic_before_the_stack_does() {
    let program = Program::new("large", 1_000, 9_000);
    panics(&program.native("8192"), "out of stack space");
    // The interpreter needs far more memory for each number.
    panics(&program.sugu(&["run", "a.sg"]), "out of stack space");
}

#[test]
fn a_small_stack_allows_fewer_calls() {
    let small = Program::new("small", 1, 9_000);
    prints(&small.native("8192"), "9000\n");
    panics(&small.native("1024"), "call depth limit exceeded");
    // A few large calls still fit.
    prints(&Program::new("small-few", 100, 3).native("256"), "3\n");
    let large = Program::new("small-large", 200, 9_000);
    panics(&large.native("256"), "out of stack space");
}

#[test]
fn a_struct_and_a_function_have_a_largest_size() {
    let largest = Program::new("limits", 1_024, 1);
    prints(&largest.sugu(&["run", "a.sg"]), "1\n");
    let source = fs::read_to_string(largest.0.join("a.sg")).unwrap();
    // One number more than a struct may hold.
    let wider = source.replace("f0: Int\n", "f0: Int\nmore: Int\n");
    fs::write(largest.0.join("a.sg"), wider).unwrap();
    let refused = largest.sugu(&["check", "--json", "a.sg"]);
    let text = String::from_utf8(refused.stdout).unwrap();
    assert!(text.contains(r#""code":"too-large""#), "{text}");
    assert!(text.contains("takes 4100 bytes"), "{text}");

    let copies: String = (0..16).map(|n| format!("let c{n} = b\n")).collect();
    let longer = source.replace("let own = b\n", &format!("let own = b\n{copies}"));
    fs::write(largest.0.join("a.sg"), longer).unwrap();
    let refused = largest.sugu(&["check", "--json", "a.sg"]);
    let text = String::from_utf8(refused.stdout).unwrap();
    assert!(
        text.contains(r#""code":"too-large","file":"a.sg","line":1027,"#),
        "{text}"
    );
}

#[test]
fn matching_a_copyable_place_only_reserves_the_payload() {
    // Nine 4,088-byte bindings fit. Saving each whole option as well exceeds 64 KiB.
    let fields: String = (0..1022).map(|i| format!("f{i}: Int\n")).collect();
    let matches = "match item { Some(p) => {}\nNone => {} }\n".repeat(9);
    let source = format!(
        "struct Payload {{\n{fields}}}\nfn read(item: &Option<Payload>) {{\n{matches}}}\nfn main() {{}}\n"
    );
    let program = Program::from_source("match-copy", &source);
    let result = program.sugu(&["check", "a.sg"]);
    assert!(result.status.success(), "{result:?}");
}

#[test]
fn a_borrowed_struct_costs_no_more_than_a_reference() {
    let program = Program::new("borrowed", 1_000, 1);
    let source = fs::read_to_string(program.0.join("a.sg")).unwrap();
    let start = source.find("let own = b").unwrap();
    let end = source.find("fn main()").unwrap();
    let source = source.replace(&source[start..end], "return down(&b, n - 1) + 1\n}\n");
    let source = source.replace("down(&b, 1)", "down(&b, 9000)");
    fs::write(program.0.join("a.sg"), source).unwrap();
    prints(&program.native("8192"), "9000\n");
    prints(&program.sugu(&["run", "a.sg"]), "9000\n");
}

#[test]
fn borrowed_text_copies_do_not_put_a_whole_struct_on_the_stack() {
    let fields: String = (0..128).map(|n| format!("f{n}: String\n")).collect();
    let values: Vec<_> = (0..128).map(|n| format!("f{n}: \"x\"")).collect();
    let source = format!(
        r#"
struct Big {{
{fields}}}
fn down(to: &mut Big, from: &Big, n: Int) -> Int {{
    if n == 0 {{ return 0 }}
    to = from
    let left = down(&mut to, &from, n - 1)
    to = from
    return left + 1
}}
fn main() {{
    let a = Big({})
    let b = a
    b.f0 = String#fromInt(7)
    print(down(&mut a, &b, 9000), a.f0)
}}
"#,
        values.join(", ")
    );
    let program = Program::from_source("borrowed-text", &source);
    prints(&program.native("8192"), "9000 7\n");
}

#[test]
fn pushing_a_borrowed_value_checks_the_stack_for_the_copy() {
    let fields: String = (0..1000).map(|n| format!("f{n}: Int\n")).collect();
    let values: Vec<_> = (0..1000).map(|n| format!("f{n}: 1")).collect();
    let source = format!(
        r#"
struct Big {{
{fields}}}
fn down(to: &mut Array<Big>, from: &Big, n: Int) -> Int {{
    if n == 0 {{ return 0 }}
    let left = down(&mut to, &from, n - 1)
    if n > 8998 {{ Array#push(&mut to, from) }}
    return left + 1
}}
fn main() {{
    let b = Big({})
    let xs: Array<Big> = []
    print(down(&mut xs, &b, 9000), Array#len(&xs))
}}
"#,
        values.join(", ")
    );
    let program = Program::from_source("push-borrow", &source);
    // A compiler may also elide the whole temporary.
    let result = program.native("8192");
    if result.status.success() {
        prints(&result, "9000 2\n");
    } else {
        panics(&result, "out of stack space");
    }
}

#[test]
fn ignored_results_share_their_space() {
    let program = Program::new("ignored", 1_000, 1);
    let source = fs::read_to_string(program.0.join("a.sg")).unwrap();
    let main = source.find("fn main()").unwrap();
    let calls = "same(&b)\n".repeat(40);
    let source = source.replace("print(down(&b, 1))", &format!("{calls}print(b.f0)"));
    let same = "fn same(b: &Big) -> Big { return b }\n";
    let source = format!("{}{same}{}", &source[..main], &source[main..]);
    fs::write(program.0.join("a.sg"), &source).unwrap();
    prints(&program.native("8192"), "1\n");

    let source = source
        .replace("struct Big {", "struct Big {\ntext: String")
        .replace("Big(f0: 1", "Big(text: \"\", f0: 1")
        .replace(
            "return b }",
            "let copy = b\ncopy.text = String#fromInt(1)\nreturn copy }",
        );
    let program = Program::from_source("ignored-text", &source);
    prints(&program.native("8192"), "1\n");
    // Only one computed digit fits. Drop it before the next call begins.
    let mut runtime = sugu::Runtime::new();
    runtime.set_heap_limit(97);
    let script = runtime.compile(&source).unwrap();
    runtime.call(&script, "main", &[]).unwrap();
    assert_eq!(runtime.take_output(), "1\n");
}
