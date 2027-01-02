//! Error codes, fixes and the JSON that tools read.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use sugu::{Code, CompileError, Diagnostic};

/// Names and contents of the files in a package.
type Files<'a> = &'a [(&'a str, &'a [u8])];

fn errors(source: &str) -> Vec<Diagnostic> {
    match sugu::compile(source, &[], true) {
        Ok(_) => Vec::new(),
        Err(CompileError::Source(errors)) => errors,
        Err(CompileError::Internal(message)) => panic!("{message}"),
    }
}

/// Runs `check --json` on `files`, or on a path that doesn't exist. Returns the
/// output with the folder left out of paths.
fn check_json(name: &str, files: Files) -> (Option<i32>, String) {
    check_json_with(name, files, &[])
}

fn check_json_with(name: &str, files: Files, options: &[&str]) -> (Option<i32>, String) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("json-{name}-{}", std::process::id()));
    for (file, text) in files {
        let path = dir.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_sugu"))
        .args(["check", "--json"])
        .args(options)
        .arg(&dir)
        .output()
        .unwrap();
    if !files.is_empty() {
        fs::remove_dir_all(&dir).unwrap();
    }
    assert!(output.stderr.is_empty());
    let text = String::from_utf8(output.stdout).unwrap();
    let text = text.replace(&dir.display().to_string(), "DIR");
    (output.status.code(), text)
}

#[test]
fn enum_cases_require_the_declared_payload_and_complete_coverage() {
    use Code::*;
    let tokens = "enum Token {\n    End\n    Word(String)\n}";
    for (body, code) in [
        ("let x = Token#Word", MissingArgument),
        ("let x = Token#Word(3)", TypeMismatch),
        ("let x = Token#End(3)", TooManyArguments),
        ("let x = Token#Gone", TypeMismatch),
        ("let x = Token#End == Token#End", TypeMismatch),
        ("match t { End => {}\nEnd => {} }", UnexpectedToken),
        ("match t { Word => {}\nEnd => {} }", UnexpectedToken),
        ("match t { else => {} }", UnexpectedToken),
        (
            "match t { End => {}\nelse => {}\nWord(s) => {} }",
            UnexpectedToken,
        ),
        (
            "match t { End => {}\nWord(s) => {}\nelse => {} }",
            UnexpectedToken,
        ),
        (
            "let x: Option<Int> = None\nmatch &x { Some(n) => {}\nelse => {} }",
            UnexpectedToken,
        ),
        (
            "let x: Result<Int, Int> = Ok(1)\nmatch x { Ok(n) => {}\nelse => {} }",
            UnexpectedToken,
        ),
    ] {
        let source = format!("{tokens}\nfn main() {{ let t = Token#End\n{body} }}");
        assert_eq!(
            errors(&source).first().map(|d| d.code),
            Some(code),
            "{body}"
        );
    }
    let cycle = errors("move enum Node { Children(Array<Node>) }\nfn main() {}");
    assert_eq!(cycle[0].code, RecursiveStruct);
    assert!(cycle[0].message.contains("index"));
    let owner = errors("enum Item { Numbers(Array<Int>) }\nfn main() {}");
    assert_eq!(owner[0].code, MoveRequired);
    assert!(owner[0].message.contains("move enum Item"));
}

#[test]
fn ignoring_a_payload_keeps_the_rules_for_the_value_around_it() {
    use Code::*;
    for (body, code) in [
        ("match b { Items(_) => {}\nDone => {} }", MoveRequired),
        (
            "match &b { Items(_) => b = Batch#Done\nDone => {} }",
            BorrowConflict,
        ),
        (
            "match move b { Items(_) => {}\nDone => {} }\nmatch &b { Items(_) => {}\nDone => {} }",
            MovedValue,
        ),
        ("match &b { Items(_) => {} }", MissingCase),
        (
            "match &b { Items(_) => {}\nItems(_) => {} }",
            UnexpectedToken,
        ),
        (
            "match &b { Items(_) => {}\nDone(_) => {} }",
            UnexpectedToken,
        ),
        ("match &b { Items(_) => {}\n_ => {} }", TypeMismatch),
        (
            "match &b { Items(_) => print(Array#len(&_))\nDone => {} }",
            UnknownVariable,
        ),
    ] {
        let source = format!(
            "move enum Batch {{\n    Items(Array<Int>)\n    Done\n}}\nfn main() {{ let b = Batch#Items([1])\n{body} }}"
        );
        assert_eq!(
            errors(&source).first().map(|d| d.code),
            Some(code),
            "{body}"
        );
    }
}

#[test]
fn results_require_a_known_type_and_exhaustive_handling() {
    use Code::*;
    for (body, code) in [
        ("let r = Ok(1)", TypeMismatch),
        ("let r: Result<Int, Bool> = Err(1)", TypeMismatch),
        ("let r: Result<Int, Bool> = Ok(value: 2)", NamedArgument),
        ("try read()", TypeMismatch),
        ("match read() { Ok(n) => print(n) }", UnexpectedToken),
        (
            "match read() { Err(e) => print(e)\nErr(f) => print(f) }",
            UnexpectedToken,
        ),
        (
            "match read() { Ok(_) => print(_)\nErr(e) => {} }",
            UnknownVariable,
        ),
        ("match read() { Ok(_) => {}\n_ => {} }", TypeMismatch),
        ("match 1 { Ok(n) => {}\nErr(e) => {} }", TypeMismatch),
        (
            "let r: Result<Int, Array<Int>> = Ok(1)\nmatch r { Ok(n) => {}\nErr(e) => {} }",
            MoveRequired,
        ),
        (
            "let r = read()\nmatch r { Ok(n) => {}\nErr(e) => {} }\nprint(n)",
            UnknownVariable,
        ),
        (
            "let rs = [read()]\nArray#remove(&mut rs, 0)",
            UnhandledResult,
        ),
    ] {
        let source =
            format!("fn read() -> Result<Int, Bool> {{ return Ok(1) }}\nfn main() {{ {body} }}");
        assert_eq!(
            errors(&source).first().map(|d| d.code),
            Some(code),
            "{body}"
        );
    }
    let source = "fn read() -> Result<Int, Bool> { return Ok(1) }\nfn run() -> Result<Int, String> { return Ok(try read()) }\nfn main() {}";
    assert!(errors(source)[0].message.contains("error of type Bool"));
}

#[test]
fn option_patterns_and_constructors_must_match_their_context() {
    use Code::*;
    for (body, code) in [
        ("let x = None", TypeMismatch),
        ("let x = Some(3)", TypeMismatch),
        ("let x: Option<Int> = Some(true)", TypeMismatch),
        ("let x: Option<Int> = Ok(3)", TypeMismatch),
        ("let None = 1", UnexpectedToken),
        ("let x: Option<Int> = None()", UnexpectedToken),
        ("match item { Some(x) => {} }", UnexpectedToken),
        ("match item { None => {}\nNone => {} }", UnexpectedToken),
        (
            "match item { None(x) => {}\nSome(v) => {} }",
            UnexpectedToken,
        ),
        ("match item { Ok(x) => {}\nNone => {} }", UnexpectedToken),
        ("match item { Ok(x) => {}\nErr(e) => {} }", TypeMismatch),
        (
            "let xs: Option<Array<Int>> = None\nmatch xs { None => {}\nSome(x) => {} }",
            MoveRequired,
        ),
    ] {
        let source = format!("fn main() {{ let item: Option<Int> = None\n{body} }}");
        assert_eq!(
            errors(&source).first().map(|d| d.code),
            Some(code),
            "{body}"
        );
    }
}

#[test]
fn try_explains_how_to_convert_between_an_option_and_a_result() {
    for (input, output, instead) in [
        (
            "Option<Int>",
            "Result<Int, String>",
            "try f() else Err(...)",
        ),
        ("Result<Int, String>", "Option<Int>", "try f() else None"),
    ] {
        let source =
            format!("fn read(x: {input}) -> {output} {{ try x\nreturn read(x) }}\nfn main() {{}}");
        let found = errors(&source);
        assert!(found[0].message.contains(instead), "{}", found[0].message);
    }
}

#[test]
fn a_failed_try_obeys_the_same_rules_as_a_loop_jump() {
    use Code::*;
    for (body, code, hint) in [
        ("try x else break", UnexpectedToken, "inside a loop"),
        (
            "while true { while (try x else continue) > 0 {} }",
            MisplacedElse,
            "loop body",
        ),
        (
            "while true { try x else e => break }",
            MisplacedElse,
            "without an error name",
        ),
        (
            "while true { use(move xs, try x else continue)\nxs = [] }",
            MovedValue,
            "before the next iteration",
        ),
        (
            "while true { use(move xs, try x else break)\nxs = [] }\nprint(Array#len(&xs))",
            MovedValue,
            "may have been moved",
        ),
    ] {
        let source = format!(
            "fn use(xs: Array<Int>, n: Int) {{}}\nfn main() {{\n\
             let x: Result<Int, String> = Err(\"bad\")\nlet xs = [1]\n{body}\n}}"
        );
        let found = errors(&source);
        assert_eq!(found.first().map(|d| d.code), Some(code), "{body}");
        assert!(found[0].message.contains(hint), "{}", found[0].message);
    }
}

#[test]
fn a_decimal_number_says_how_to_write_it() {
    let shape = "is too small to differ from zero";
    for (literal, wanted) in [
        ("1E5", "invalid decimal number `1E5`. Write it like"),
        ("1e+5", "invalid decimal number `1e+5`"),
        ("1e05", "invalid decimal number `1e05`"),
        ("01.5", "invalid decimal number `01.5`"),
        ("1.5f", "invalid decimal number `1.5f`"),
        ("1e", "invalid decimal number `1e`"),
        ("1_0.5", "invalid integer literal `1_0.5`"),
        ("1e309", "`1e309` is out of range for Float"),
        ("1e-400", shape),
        ("0x1p3", "invalid integer literal `0x1p3`"),
    ] {
        let found = errors(&format!("fn main() {{ print({literal}) }}"));
        assert!(found[0].message.contains(wanted), "{literal}: {found:?}");
    }
    for literal in [
        "1.7976931348623158e308",
        "5e-324",
        "0e5",
        "0.0e-400",
        "1e0",
        "-1.5e-7",
    ] {
        let source = format!("fn main() {{\nlet x = {literal}\nprint(x) }}");
        assert_eq!(errors(&source), [], "{literal}");
    }
    for (body, wanted) in [
        ("print(x * 2)", "`*` never mixes Int and Float. Write `2.0`"),
        (
            "print(-3 < x)",
            "`<` never mixes Int and Float. Write `-3.0`",
        ),
        (
            "print(n == x)",
            "`==` never mixes Int and Float. Turn the Int into a Float with `Float#fromInt`",
        ),
        (
            "print(\"a\" + x)",
            "use `String#fromFloat` to turn the Float into a String",
        ),
        (
            "x = 2",
            "cannot assign Int to `x`, which is Float. Write `2.0`",
        ),
        (
            "let y: Float = n",
            "is declared as Float, but its value is Int. Turn the Int",
        ),
        (
            "take(7)",
            "argument `a` of `take` expects Float, found Int. Write `7.0`",
        ),
        (
            "let xs = [1.5, 2]",
            "array element expects Float, found Int. Write `2.0`",
        ),
        (
            "let m: Map<Float, Int> = Map()",
            "a map key must be Int or String, found Float",
        ),
        ("print(Float#abs(x))", "no float function named `abs`"),
        ("print(-true)", "unary `-` expects Int or Float, found Bool"),
        ("for i in 0.0..3.0 { }", "a range expects Int, found Float"),
        (
            "print(Floats#read(\"1\"))",
            "no import names a module `Floats`",
        ),
    ] {
        let source =
            format!("fn take(a: Float) {{}}\nfn main() {{\nlet x = 1.5\nlet n = 1\n{body}\n}}");
        let found = errors(&source);
        assert!(
            found.iter().any(|e| e.message.contains(wanted)),
            "{body}: {found:?}"
        );
    }
}

#[test]
fn a_result_without_a_value_says_what_to_write() {
    let nothing = "`Nothing` stands only for the success of a Result";
    for (body, message) in [
        ("fn main() { save() }", "can fail. Use `try`"),
        (
            "fn f() -> Result<Int, Int> { return Ok(try save()) }",
            "this `try` gives no value",
        ),
        (
            "fn f() -> Result<Nothing, Int> { return try save() }",
            "Write it as a statement",
        ),
        (
            "fn f() -> Result<Nothing, Int> { return Ok(1) }",
            "write `Ok()`",
        ),
        (
            "fn f() -> Result<Nothing, Int> { try save() }",
            "Write `return Ok()`",
        ),
        (
            "fn f() -> Result<Int, Int> { return Ok() }",
            "`Ok` takes one value",
        ),
        (
            "fn f() { match save() {\nOk(x) => {}\nErr(e) => {}\n} }",
            "Write `Ok => …`",
        ),
        ("fn f() { match save() { Err(e) => {} } }", "missing cases"),
        ("fn f(n: Nothing) {}", nothing),
        ("fn f() -> Nothing {}", nothing),
        ("fn f() -> Option<Nothing> { return None }", nothing),
        ("fn f() -> Result<Int, Nothing> { return Ok(1) }", nothing),
        ("fn f() -> Array<Nothing> { return [] }", nothing),
        ("struct S { n: Nothing }", nothing),
        ("struct Nothing { n: Int }", "already taken"),
    ] {
        let source = format!("fn save() -> Result<Nothing, Int> {{ return Ok() }}\n{body}\n");
        let Err(sugu::CompileError::Source(found)) = sugu::compile(&source, &[], false) else {
            panic!("accepted: {body}")
        };
        assert!(
            found[0].message.contains(message),
            "{body}\n{}",
            found[0].message
        );
    }
}

#[test]
fn assignment_starts_with_a_bare_variable_even_for_nested_fields() {
    let program = |target: &str| {
        format!(
            "struct Point {{ x: Int }}\nstruct Line {{ to: Point }}\nfn main() {{\nlet x = 1\nlet line = Line(to: Point(x: x))\n{target} = (line.to).x\n}}"
        )
    };
    assert!(errors(&program("line.to.x")).is_empty());
    for target in ["(x)", "(line.to).x", "(line.to.x)"] {
        let found = errors(&program(target));
        assert_eq!(
            found.first().map(|e| e.code),
            Some(Code::UnexpectedToken),
            "{target}"
        );
        assert_eq!(found[0].span, sugu::Span { line: 6, col: 1 });
    }
}

#[test]
fn repeating_a_nested_field_counts_both_copies_and_their_padding() {
    // Each leaf takes eight bytes, including three after the boolean.
    let mut source = String::from("fn main() {}\nstruct S0 { n: Int\n flag: Bool }\n");
    for i in 1..=9 {
        let child = i - 1;
        source.push_str(&format!(
            "struct S{i} {{ left: S{child}\n right: S{child} }}\n"
        ));
    }
    assert!(errors(&source).is_empty());
    source.push_str("struct Whole { left: S9\n right: S9 }");
    let found = errors(&source);
    assert_eq!(found[0].code, Code::TooLarge);
    assert!(found[0].message.contains("8192 bytes"));
}

#[test]
fn every_code_names_the_mistake_it_describes() {
    let deep = format!(
        "fn main() {{ print({}1{}) }}",
        "(".repeat(201),
        ")".repeat(201)
    );
    let fields: String = (0..257).map(|n| format!("f{n}: String\n")).collect();
    let wide = format!("struct Wide {{\n{fields}}}\nfn main() {{}}");
    let mut nested = String::from("fn main() {}\nstruct S0 { n: Int }\n");
    for i in 1..32 {
        nested.push_str(&format!("struct S{i} {{ n: S{} }}\n", i - 1));
    }
    assert!(errors(&nested).is_empty());
    nested.push_str("struct S32 { n: S31 }");
    let in_one_file: &[(Code, &str)] = &[
        (Code::StructDepth, &nested),
        (
            Code::RecursiveStruct,
            "struct Node { next: Node }\nfn main() {}",
        ),
        (Code::UnexpectedCharacter, "fn main() { print(1 @ 2) }"),
        (Code::UnexpectedToken, "fn main( { }"),
        (
            Code::MissingCase,
            "enum Token { End }\nfn main() { match Token#End {} }",
        ),
        (Code::UnsupportedFeature, "trait Pixel"),
        (Code::EmptyStruct, "struct Pixel {}\nfn main() {}"),
        (
            Code::MoveRequired,
            "move struct T { x: Int }\nfn main() { let t = T(x: 1)\nlet u = t }",
        ),
        (
            Code::InvalidMove,
            "fn main() { let n = 1\nlet copy = move n }",
        ),
        (
            Code::MovedValue,
            "move struct T { x: Int }\nfn main() { let t = T(x: 1)\nlet u = move t\nprint(t.x) }",
        ),
        (Code::TooLarge, &wide),
        (
            Code::UnknownField,
            "struct Pixel { r: Int }\nfn main() { Pixel(g: 1) }",
        ),
        (
            Code::MissingField,
            "struct Pixel { r: Int }\nfn main() { Pixel() }",
        ),
        (
            Code::DuplicateField,
            "struct Pixel { r: Int }\nfn main() { Pixel(r: 1, r: 2) }",
        ),
        (
            Code::UnnamedField,
            "struct Pixel { r: Int }\nfn main() { Pixel(1) }",
        ),
        (
            Code::TypeMismatch,
            "fn main() { let s = \"abc\"\nprint(s[0]) }",
        ),
        (Code::WordOperator, "fn main() { print(!true) }"),
        (Code::WordOperator, "fn main() { print(1 ? 2) }"),
        (Code::Semicolon, "fn main() { print(1); print(2) }"),
        (Code::MisplacedElse, "fn main() {\nif true { }\nelse { }\n}"),
        (Code::UnusedValue, "fn main() { 1 + 1 }"),
        (Code::ChainedComparison, "fn main() { print(1 < 2 < 3) }"),
        (Code::NestingTooDeep, &deep),
        (Code::StrayDocs, "/// Nothing below."),
        (Code::InvalidInteger, "fn main() { print(007) }"),
        (Code::IntegerRange, "fn main() { print(2147483648) }"),
        (Code::InvalidFloat, "fn main() { print(1E5) }"),
        (Code::FloatRange, "fn main() { print(1e309) }"),
        (Code::UnterminatedString, "fn main() { print(\"open) }"),
        (Code::InvalidString, "fn main() { print(\"\\q\") }"),
        (Code::LateImport, "fn main() { }\nimport lib"),
        (Code::UnimportedModule, "fn main() { lib#go() }"),
        (Code::NeedsPackage, "import lib\nfn main() { }"),
        (Code::MissingMain, "fn other() { }"),
        (Code::InvalidMain, "fn main(n: Int) { }"),
        (Code::InvalidMain, "fn main(args: &Array<String>) { }"),
        (Code::InvalidMain, "fn main() -> Bool { return true }"),
        (Code::UnknownService, "fn main() needs {Network} { }"),
        (Code::DuplicateName, "fn main() needs {Input, Input} { }"),
        (Code::UnusedNeeds, "fn main() needs {Input} { }"),
        (
            Code::ProvideOutsideTest,
            "fn main() { provide {Input = \"\"} { print(1) } }",
        ),
        (Code::DuplicateName, "fn main() { }\nfn print() { }"),
        (Code::DuplicateName, "fn main() {\nlet a = 1\nlet a = 2\n}"),
        (Code::UnknownVariable, "fn main() { print(a) }"),
        (Code::UnknownFunction, "fn main() { a() }"),
        (Code::UnknownType, "fn main() { let a: Text = 1 }"),
        (Code::TypeMismatch, "fn main() { let a: Bool = 1 }"),
        (Code::TypeMismatch, "fn main() { print(1 + true) }"),
        (Code::MisplacedExpect, "fn main() { expect(1 + 1, 2) }"),
        (
            Code::UnhandledResult,
            "fn read() -> Result<Int, String> { return Ok(1) }\nfn main() { read() }",
        ),
        (Code::NoValue, "fn main() { let a = print(1) }"),
        (Code::ReturnValue, "fn main() { return 1 }"),
        (Code::MissingReturn, "fn main() { }\nfn a() -> Int { }"),
        (Code::MissingArgument, "fn main() { a() }\nfn a(n: Int) { }"),
        (Code::TooManyArguments, "fn main() { a(1) }\nfn a() { }"),
        (
            Code::UnknownArgument,
            "fn main() { a(m: 1) }\nfn a(n: Int) { }",
        ),
        (Code::NamedArgument, "fn main() { print(1, value: 2) }"),
        (Code::ArgumentMode, "fn f(n: &Int) {}\nfn main() { f(1) }"),
        (
            Code::ArgumentMode,
            "fn f(xs: &mut Array<Int>) { Array#push(xs, 1) }\nfn main() {}",
        ),
        (
            Code::ArgumentMode,
            "fn f(xs: &Array<Array<Int>>) { print(Array#len(xs[0])) }\nfn main() {}",
        ),
        (
            Code::ArgumentMode,
            "fn main() { let rows = [[1]]\nfor row in &mut rows { Array#push(row, 2) } }",
        ),
        (
            Code::ArgumentMode,
            "fn read(n: &Int) {}\nfn main() { for i in 0..3 { read(i) } }",
        ),
        (
            Code::ArgumentMode,
            "fn read(n: &Int) {}\nfn main() { let m: Map<Int, Int> = Map()\nfor k in &m { read(k) } }",
        ),
        (
            Code::ArgumentMode,
            "fn read(n: &Int) {}\nfn f(v: &Option<Int>) { match v { Some(n) => read(n)\nNone => {} } }\nfn main() {}",
        ),
        (
            Code::ArgumentMode,
            "fn main() { let v: Option<Array<Int>> = Some([1])\nmatch move v { Some(xs) => print(Array#len(xs))\nNone => {} } }",
        ),
        (
            Code::BorrowConflict,
            "fn main() { let rows = [[1]]\nfor row in &mut rows { Array#append(&mut row, row) } }",
        ),
        (
            Code::ReadOnly,
            "fn f(xs: &mut Array<Int>) { for x in xs { x = 1 } }\nfn main() {}",
        ),
        (
            Code::BorrowConflict,
            "fn f(xs: &mut Array<Int>) { Array#append(&mut xs, xs) }\nfn main() {}",
        ),
        (
            Code::BorrowConflict,
            "struct P { x: Int\ny: Int }\nfn take(a: &Int, b: Int) {}\nfn bump(n: &mut Int) -> Int { n = n + 1\nreturn n }\nfn main() { let p = P(x: 1, y: 2)\ntake(&p.x, bump(&mut p.y)) }",
        ),
        (Code::ArgumentMode, "fn main() { let n = 1\nprint(&n) }"),
        (
            Code::ArgumentMode,
            "struct P { x: Int }\nfn main() { let n = 1\nlet p = P(x: &n) }",
        ),
        (
            Code::InvalidBorrow,
            "fn f(n: &mut Int) {}\nfn main() { f(&mut 1) }",
        ),
        (
            Code::InvalidBorrow,
            "fn f(n: &Int) -> &Int { return n }\nfn main() {}",
        ),
        (
            Code::ReadOnly,
            "fn write(n: &mut Int) {}\nfn f(n: &Int) { write(&mut n) }\nfn main() {}",
        ),
        (
            Code::ReadOnly,
            "struct P { x: Int }\nfn f(p: &P) { p.x = 2 }\nfn main() {}",
        ),
        (
            Code::BorrowConflict,
            "fn f(a: &mut Int, b: &mut Int) {}\nfn main() { let n = 1\nf(&mut n, &mut n) }",
        ),
        (
            Code::DuplicateArgument,
            "fn main() { a(1, n: 1) }\nfn a(n: Int) { }",
        ),
        (
            Code::PositionalAfterNamed,
            "fn main() { a(n: 1, 1) }\nfn a(n: Int) { }",
        ),
    ];
    for (code, source) in in_one_file {
        let found: Vec<_> = errors(source).iter().map(|error| error.code).collect();
        assert_eq!(found, [*code], "in:\n{source}");
    }

    let main: (&str, &[u8]) = ("main.sg", b"import lib\nfn main() { lib#go() }");
    let in_a_package: &[(Code, Files)] = &[
        (
            Code::NeedsAllocator,
            &[("main.sg", b"fn main() { let xs = [1] }")],
        ),
        (Code::UnreadableFile, &[]),
        (Code::MissingMainFile, &[("lib.sg", b"")]),
        (
            Code::ReservedModule,
            &[("main.sg", b"fn main() { }"), ("std/own.sg", b"fn x() { }")],
        ),
        (
            Code::InvalidModulePath,
            &[("main.sg", b"fn main() { }"), ("not-a-name.sg", b"")],
        ),
        (Code::InvalidUtf8, &[("main.sg", b"\xff")]),
        (
            Code::PrivateType,
            &[
                main,
                ("lib.sg", b"struct P { x: Int }\nexport fn go(p: P) {}"),
            ],
        ),
        (
            Code::NotExported,
            &[
                main,
                ("lib.sg", b"import color\nexport fn go(p: color::Pixel) {}"),
                ("color.sg", b"struct Pixel { r: Int }"),
            ],
        ),
        (
            Code::ComputedExpectation,
            &[(
                "main.sg",
                b"fn main() { }\nfn f() -> Int { return 1 }\ntest \"t\" { expect(f(), f()) }",
            )],
        ),
        (
            Code::UselessTest,
            &[("main.sg", b"fn main() { }\ntest \"t\" { expect(1, 1) }")],
        ),
        (
            Code::UselessTest,
            &[("main.sg", b"fn main() { }\ntest \"t\" { }")],
        ),
        (
            Code::MissingNeeds,
            &[
                ("main.sg", b"fn main() { }"),
                ("a.sg", b"import std::input\nexport fn f() { input#line() }"),
            ],
        ),
        (Code::UnknownModule, &[main]),
        (Code::NotExported, &[main, ("lib.sg", b"fn go() { }")]),
        (
            Code::WrongExportKind,
            &[main, ("lib.sg", b"export struct go { x: Int }")],
        ),
    ];
    for (code, files) in in_a_package {
        let (status, json) = check_json_with(code.as_str(), files, &["--no-alloc"]);
        if *code == Code::NeedsAllocator {
            assert!(json.contains(r#""line":1,"column":22"#), "{json}");
        }
        assert_eq!(status, Some(1));
        let expected = format!("[{{\"code\":\"{}\",", code.as_str());
        assert!(json.starts_with(&expected), "{json}");
        assert_eq!(json.lines().count(), 1, "{json}");
    }

    let covered = in_one_file.iter().map(|(code, _)| code);
    let covered: Vec<_> = covered
        .chain(in_a_package.iter().map(|(code, _)| code))
        .collect();
    for code in Code::ALL {
        assert!(
            covered.contains(&code),
            "no example causes `{}`",
            code.as_str()
        );
    }
}

#[test]
fn a_bad_struct_does_not_hide_a_missing_import() {
    for visibility in ["", "export "] {
        let source = format!("import missing\n{visibility}struct Pixel {{}}\nfn main() {{}}");
        let (_, json) = check_json("imports", &[("main.sg", source.as_bytes())]);
        assert!(json.contains("\"unknown-module\""), "{json}");
        assert!(json.contains("\"empty-struct\""), "{json}");
        assert_eq!(json.lines().count(), 2, "{json}");
    }
}

#[test]
fn confused_import_separators_show_the_correct_call_with_the_local_alias() {
    let (_, json) = check_json(
        "separators",
        &[
            (
                "main.sg",
                b"import color as c\nfn main() { c::invert() }\nfn other() { c#Pixel(r: 1) }\nfn shade() { c#Tone() }",
            ),
            (
                "color.sg",
                b"export struct Pixel { r: Int }\nexport fn invert() {}\nexport enum Tone { Gray(Int) }",
            ),
        ],
    );
    assert!(json.contains("`c#invert(...)`"), "{json}");
    assert!(json.contains("`c::Pixel(...)`"), "{json}");
    assert!(json.contains("`c::Tone#Gray(value)`"), "{json}");
}

#[test]
fn json_lists_every_error_with_its_place_and_fix() {
    assert_eq!(
        check_json("none", &[("main.sg", b"fn main() { }")]),
        (Some(0), "[]\n".into())
    );
    // The `é` is one column and two bytes.
    let main = "fn main() { print(\"é\", true&&false) }".as_bytes();
    let types = b"fn a() { print(b) }\nfn c() { print(\"\t\\\"\" + 1) }";
    let (status, json) = check_json("some", &[("main.sg", main), ("types.sg", types)]);
    assert_eq!(status, Some(1));
    assert_eq!(
        json,
        r#"[{"code":"word-operator","file":"DIR/main.sg","line":1,"column":28,"message":"use `and` instead of `&&`","fix":{"start":28,"end":30,"replacement":" and "}},
{"code":"unknown-variable","file":"DIR/types.sg","line":1,"column":16,"message":"unknown variable `b`","fix":null},
{"code":"type-mismatch","file":"DIR/types.sg","line":2,"column":22,"message":"use `String#fromInt` to turn the Int into a String before adding","fix":null}]
"#
    );
    assert_eq!(
        check_json("no-main", &[("lib.sg", b"")]).1,
        "[{\"code\":\"missing-main-file\",\"file\":\"DIR/main.sg\",\"line\":null,\"column\":null,\"message\":\"package `DIR` has no `main.sg`\",\"fix\":null}]\n"
    );
}

#[test]
fn a_move_fix_inserts_the_keyword_before_the_exact_owner_or_declaration() {
    let mut source = "// é\nmove struct T { x: Int }\nstruct Pair { t: T }\nfn main() { let t = T(x: 1)\nlet p = Pair(t: t) }".to_owned();
    for target in ["struct Pair", "t)"] {
        let diagnostic = errors(&source).remove(0);
        let fix = diagnostic.fix.unwrap();
        assert_eq!(fix.start, source.find(target).unwrap());
        source.replace_range(fix.start..fix.end, &fix.replacement);
    }
    assert!(errors(&source).is_empty());
}

#[test]
fn applying_fixes_leads_to_a_program_that_checks() {
    let mut source = String::from(
        "\
fn main() {
    let text = \"é\"; // kept
    print(text); /// kept
}
fn a(x: Bool, y: Bool) -> Bool {
    let z = x&&y || x &&y;\t
    return z;
}
",
    );
    let mut fixes = 0;
    while let Some(error) = errors(&source).into_iter().next() {
        let fix = error.fix.expect("each of these mistakes has a certain fix");
        source.replace_range(fix.start..fix.end, &fix.replacement);
        fixes += 1;
    }
    assert_eq!(fixes, 7);
    assert!(
        source.contains("let z = x and y or x and y\t\n    return z\n"),
        "{source}"
    );

    // Only the author knows what these were meant to be.
    for unclear in [
        "fn main() { print(1); print(2) }",
        "fn main() { print(1;\n2) }",
        "fn main() {\n    let a = 1 /;// note\n}",
        "fn main() { };/// Documents nothing.",
        "fn main() {\n    let a = true\n    && false\n}",
        "fn main() { print(&& true) }",
        "fn main() { print(true &&& true) }",
    ] {
        let error = &errors(unclear)[0];
        assert!(
            matches!(error.code, Code::Semicolon | Code::WordOperator),
            "in:\n{unclear}"
        );
        assert_eq!(error.fix, None, "in:\n{unclear}");
    }
}

/// Write the page again with `UPDATE_DOCS=1 cargo test`.
#[test]
fn the_documentation_lists_every_code() {
    let mut page = String::from(
        "# Error codes\n\n\
         Every error that `sugu check --json` prints has one of these codes. A code keeps its\n\
         meaning between versions; messages can change.\n\n\
         <!-- Written from the list in host/src/diag.rs by `UPDATE_DOCS=1 cargo test`. -->\n\n\
         | Code | What it means |\n| --- | --- |\n",
    );
    let mut names: Vec<_> = Code::ALL.iter().map(|code| code.as_str()).collect();
    for code in Code::ALL {
        page += &format!("| `{}` | {} |\n", code.as_str(), code.explanation());
    }
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), Code::ALL.len(), "two codes share a name");

    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/errors.md");
    if std::env::var_os("UPDATE_DOCS").is_some() {
        fs::write(&path, &page).unwrap();
    }
    assert_eq!(fs::read_to_string(&path).unwrap_or_default(), page);
}

#[test]
fn a_file_that_cannot_be_loaded_hides_no_other_error() {
    let (_, json) = check_json(
        "beside",
        &[
            ("bad.sg", b"fn ("),
            ("color-mix.sg", b""),
            ("lib.sg", b"fn a() { b() }"),
        ],
    );
    let found: Vec<_> = json
        .lines()
        .map(|line| {
            let fields: Vec<_> = line.split('"').collect();
            (fields[3], fields[7])
        })
        .collect();
    assert_eq!(
        found,
        [
            ("unexpected-token", "DIR/bad.sg"),
            ("invalid-module-path", "DIR/color-mix.sg"),
            ("unknown-function", "DIR/lib.sg"),
            ("missing-main-file", "DIR/main.sg"),
        ]
    );
}

#[test]
fn an_unknown_import_or_a_missing_main_stops_nothing_else() {
    let (_, json) = check_json(
        "rest",
        &[(
            "main.sg",
            b"import nothing\nfn a() { nothing#go() }\nfn b() { print(missing) }",
        )],
    );
    let codes: Vec<_> = json
        .lines()
        .map(|line| line.split('"').nth(3).unwrap())
        .collect();
    assert_eq!(
        codes,
        ["unknown-module", "missing-main", "unknown-variable"]
    );
}

#[test]
fn another_value_only_replaces_a_missing_one() {
    for (body, code, hint) in [
        ("print(result() ?? 1)", "type-mismatch", "drop the error"),
        ("print(3 ?? 1)", "type-mismatch", "expects an Option"),
        (
            "print(option() ?? \"a\")",
            "type-mismatch",
            "expects Int, found String",
        ),
        (
            "print(try option() else 0)",
            "misplaced-else",
            "`option ?? value`",
        ),
        (
            "print(try option() else e => return)",
            "type-mismatch",
            "Leave the name out",
        ),
        (
            "print(try option() else return 0)",
            "return-value",
            "returns no value",
        ),
        (
            "let xs = [1]\nlet ys = none() ?? move xs\nprint(Array#len(&xs))",
            "moved-value",
            "may have been moved",
        ),
        (
            "let ys = none()\nlet zs = ys ?? []",
            "move-required",
            "`move ys`",
        ),
    ] {
        let source = format!(
            "fn result() -> Result<Int, String> {{ return Ok(1) }}\nfn option() -> Option<Int> {{ return None }}\nfn none() -> Option<Array<Int>> {{ return None }}\nfn main() {{\n{body}\n}}\n"
        );
        let (status, json) = check_json_with("fallback", &[("main.sg", source.as_bytes())], &[]);
        assert_eq!(status, Some(1), "{body}");
        assert!(json.contains(code) && json.contains(hint), "{body}: {json}");
    }
}

#[test]
fn append_copies_from_a_lent_array_that_is_another_one() {
    for (call, hint) in [
        ("Array#append(&mut xs, ys)", "pass `more` with `&`"),
        ("Array#append(&mut xs, move ys)", "pass `more` with `&`"),
        ("Array#append(&mut xs, &xs)", "overlapping borrows"),
        (
            "Array#append(&mut rows, &rows2)",
            "elements that can be copied",
        ),
        (
            "Array#append(&mut rows[0], &rows[1])",
            "overlapping borrows",
        ),
        ("Array#append(&mut xs, &[true])", "expects Int, found Bool"),
        ("print(Array#append(&mut xs, &ys))", "returns no value"),
    ] {
        let source = format!(
            "fn main() {{\nlet xs = [1]\nlet ys = [2]\nlet rows = [[1]]\nlet rows2 = [[2]]\n{call}\n}}\n"
        );
        let (status, json) = check_json_with("append", &[("main.sg", source.as_bytes())], &[]);
        assert_eq!(status, Some(1), "{call}");
        assert!(json.contains(hint), "{call}: {json}");
    }
}

#[test]
fn match_as_a_value_explains_where_to_put_the_assignment_or_return() {
    for (before, after) in [("let x = ", ""), ("return ", ""), ("print(", ")")] {
        let source =
            format!("fn main() {{\n{before}match v {{ Some(n) => n\nNone => 0 }}{after}\n}}");
        let diagnostics = errors(&source);
        let error = &diagnostics[0];
        assert_eq!(error.code, Code::UnexpectedToken);
        assert_eq!(error.span.line, 2);
        assert_eq!(error.span.col as usize, before.len() + 1);
        for hint in ["`match` is a statement", "`return`", "let x = 0", "assign"] {
            assert!(error.message.contains(hint), "{error}");
        }
    }
}

#[test]
fn an_operator_at_the_start_of_a_line_says_where_it_belongs() {
    for operator in ["or", "and", "??", "+", "*", "==", "<"] {
        let source = format!("fn main() {{\nlet a = 1\n{operator} 2\n}}\n");
        let (_, json) = check_json_with("operator", &[("main.sg", source.as_bytes())], &[]);
        assert!(
            json.contains("at the end of the line before"),
            "{operator}: {json}"
        );
    }
    let (_, json) = check_json_with(
        "operator",
        &[("main.sg", b"fn main() { print(1 + * 2) }")],
        &[],
    );
    assert!(!json.contains("at the end of the line before"), "{json}");
}

#[test]
fn a_split_condition_points_to_the_operator_instead_of_asking_for_a_brace() {
    for (start, end) in [
        ("if true", "or false"),
        ("while true", "and false"),
        ("if 2", "- 1 > 0"),
    ] {
        let diagnostics = errors(&format!("fn main() {{ {start}\n    {end} {{}} }}"));
        let error = &diagnostics[0];
        assert_eq!((error.span.line, error.span.col), (2, 5));
        assert!(error.message.contains("end of the line before"), "{error}");
    }
    assert!(errors("fn main() { if (true\n or false) {} }").is_empty());
}

#[test]
fn only_a_call_or_try_stands_alone() {
    for (statement, continues) in [
        ("1", false),
        ("a", false),
        ("a + 1", false),
        ("(a)", false),
        ("xs[0]", false),
        ("move xs", false),
        ("option() ?? 1", false),
        ("\"\\(a)\"", false),
        ("Spot(x: 1)", false),
        ("Token#Word(one())", false),
        ("Token#End", false),
        ("Map()", false),
        ("- 1", true),
        ("-a + 2", true),
        ("- one()", true),
    ] {
        for body in [
            statement.to_string(),
            format!("match option() {{\nSome(n) => {statement}\nNone => {{}}\n}}"),
        ] {
            let source = format!(
                "struct Spot {{\nx: Int\n}}\nenum Token {{\nWord(Int)\nEnd\n}}\nfn one() -> Int {{ return 1 }}\nfn option() -> Option<Int> {{ return None }}\nfn main() {{\nlet a = 1\nlet xs = [1]\n{body}\n}}\n"
            );
            let (status, json) = check_json_with("alone", &[("main.sg", source.as_bytes())], &[]);
            assert_eq!(status, Some(1), "{body}");
            if statement != "Map()" {
                assert!(json.contains("unused-value"), "{body}: {json}");
            }
            assert_eq!(
                json.contains("end of the line before"),
                continues,
                "{body}: {json}"
            );
        }
    }
    let source = "fn one() -> Int { return 1 }\nfn option() -> Option<Int> { return None }\nfn main() {\none()\n(one())\noption()\nlet xs = [1]\nArray#remove(&mut xs, 0)\nfor i in 0..1 {\ntry option() else break\n}\n}\n";
    let (status, json) = check_json_with("alone", &[("main.sg", source.as_bytes())], &[]);
    assert_eq!(status, Some(0), "{json}");
}
