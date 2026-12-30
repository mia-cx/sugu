//! What a module publishes to its callers, and when that changes.

use sugu::interface::{Fingerprint, Interface};
use sugu::{CompileError, publish};

const PATTERN: &str = "\
import grid

/// The rank of a cell in the 8 by 8 pattern, from 0 to 63.
///
/// Coordinates wrap, so any cell works.
export fn rank(x: Int, y: Int) -> Int {
    return spread(x % 8, grid#row(y))
}

/// Mixes two coordinates.
fn spread(x: Int, y: Int) -> Int {
    /// Not documentation, because it is inside a body.
    return x * 8 + y
}

export fn show(name: String, loud: Bool) {
    print(name)
}
";

fn interface(source: &str) -> Interface {
    publish("dither::pattern", source).expect("the module publishes")
}

fn error(source: &str) -> String {
    match publish("m", source) {
        Err(CompileError::Source(errors)) => errors
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
        other => panic!("expected a source error, got {other:?}"),
    }
}

/// Replaces `from`, which must be there, and returns `rank`'s fingerprint.
fn edited(from: &str, to: &str) -> Fingerprint {
    assert!(PATTERN.contains(from), "nothing to edit: {from}");
    let interface = interface(&PATTERN.replace(from, to));
    interface.export("rank").unwrap().fingerprint
}

#[test]
fn an_interface_is_the_exported_declarations_and_their_documentation() {
    assert_eq!(
        interface(PATTERN).to_string(),
        "\
/// The rank of a cell in the 8 by 8 pattern, from 0 to 63.
///
/// Coordinates wrap, so any cell works.
fn rank(x: Int, y: Int) -> Int

fn show(name: String, loud: Bool)
"
    );
}

#[test]
fn reading_an_interface_back_gives_the_same_facts() {
    let published = interface(PATTERN);
    let mut read = Interface::parse("dither::pattern", &published.to_string()).unwrap();
    assert_eq!(read.to_string(), published.to_string());
    // Only the positions differ, because they describe the text that was read.
    for (read, published) in read.exports.iter_mut().zip(&published.exports) {
        read.span = published.span;
    }
    assert_eq!(read, published);

    let nothing = publish("empty", "fn private() {\n}\n").unwrap();
    assert_eq!(
        Interface::parse("empty", &nothing.to_string()).unwrap(),
        nothing
    );
}

#[test]
fn only_changes_a_caller_can_notice_change_a_fingerprint() {
    let before = interface(PATTERN).exports[0].fingerprint;
    let same = |from, to| assert_eq!(edited(from, to), before, "{from} -> {to}");
    let different = |from, to| assert_ne!(edited(from, to), before, "{from} -> {to}");

    same("x * 8 + y", "y * 8 + x");
    same(
        "fn spread(x: Int, y: Int)",
        "fn spread(x: Int, y: Int, z: Int)",
    );
    same("Coordinates wrap", "Both coordinates wrap");
    same(
        "/// The rank of",
        "export fn first() {\n}\n\n/// The rank of",
    );
    same("loud: Bool", "loud: Int");

    different("rank(x: Int, y: Int)", "rank(column: Int, y: Int)");
    different("rank(x: Int, y: Int)", "rank(y: Int, x: Int)");
    different("rank(x: Int, y: Int)", "rank(x: &Int, y: Int)");
    different("rank(x: Int, y: Int)", "rank(x: Int, y: Bool)");
    different("rank(x: Int, y: Int)", "rank(x: Int)");
    different(
        "rank(x: Int, y: Int) -> Int",
        "rank(x: Int, y: Int) -> Bool",
    );
    different("rank(x: Int, y: Int) -> Int", "rank(x: Int, y: Int)");

    let moved = publish("other::pattern", PATTERN).unwrap();
    assert_ne!(moved.exports[0].fingerprint, before);
}

#[test]
fn published_structs_preserve_layout_and_keep_private_types_private() {
    let source = "\
/// A point.
export struct Point {
    x: Int
    y: Int
}
struct Private { x: Int }
export fn mirror(p: Point) -> Point { return p }
";
    let published = interface(source);
    let text = published.to_string();
    assert_eq!(
        text,
        "/// A point.\nstruct Point {\n    x: Int\n    y: Int\n}\n\nfn mirror(p: Point) -> Point\n"
    );
    let read = Interface::parse(&published.path, &text).unwrap();
    assert_eq!(read.types, published.types);
    assert_eq!(read.exports[0].signature, published.exports[0].signature);
    let fingerprint = |s: &str| interface(s).types[0].fingerprint;
    assert_eq!(
        fingerprint(source),
        fingerprint(&source.replace("A point", "Coordinates"))
    );
    assert_ne!(
        fingerprint(source),
        fingerprint(&source.replace("y: Int", "y: Bool"))
    );
    assert_ne!(
        fingerprint(source),
        fingerprint(&source.replace("x: Int\n    y: Int", "y: Int\n    x: Int"))
    );
    assert!(error(&source.replace("p: Point", "p: Private")).contains("Private"));
}

#[test]
fn published_enums_preserve_case_names_order_and_payloads() {
    let source = "export move enum Event {\n    End\n    Bytes(Array<Int>)\n}\nexport fn last() -> Event { return Event#End }";
    let published = interface(source);
    let text = published.to_string();
    assert_eq!(
        text,
        "move enum Event {\n    End\n    Bytes(Array<Int>)\n}\n\nfn last() -> Event\n"
    );
    let read = Interface::parse(&published.path, &text).unwrap();
    assert_eq!(read.exports[0].signature, published.exports[0].signature);
    for changed in [
        source.replace("End", "Done"),
        source.replace("Array<Int>", "Array<Bool>"),
        source.replace("End\n    Bytes(Array<Int>)", "Bytes(Array<Int>)\n    End"),
    ] {
        assert_ne!(
            interface(&changed).exports[0].fingerprint,
            published.exports[0].fingerprint
        );
    }
}

#[test]
fn field_and_case_docs_survive_formatting_but_do_not_change_a_callers_types() {
    let source = "\
export struct Token {
  /// Byte offset.
  ///
  /// From the start of the file.
  start:Int /// trailing comment
  size:Int
}
export enum Event {
  /// No bytes remain.
  End
  //// decoration
  Next(Token)
}
export fn next() -> Event { return Event#End }
";
    let formatted = sugu::fmt::format(source).unwrap();
    let published = interface(&formatted);
    let text = "\
struct Token {
    /// Byte offset.
    ///
    /// From the start of the file.
    start: Int
    size: Int
}

enum Event {
    /// No bytes remain.
    End
    Next(Token)
}

fn next() -> Event
";
    assert_eq!(published.to_string(), text);
    assert_eq!(
        Interface::parse(&published.path, text).unwrap().to_string(),
        text
    );
    let plain = format!("{published:#}");
    assert!(!plain.contains("///"));
    let stripped = Interface::parse(&published.path, &plain).unwrap();
    assert_eq!(
        stripped.exports[0].fingerprint,
        published.exports[0].fingerprint
    );
}

#[test]
fn a_function_depends_on_its_parameter_and_result_layouts() {
    let source = "\
export struct P { r: Int }
export struct Other { x: Int }
export fn make() -> P { return P(r: 1) }
export fn show(p: P) { print(p.r) }";
    let before = interface(source);
    let changed = interface(&source.replace("r: Int", "r: Bool"));
    let unrelated = interface(&source.replace("x: Int", "x: Bool"));
    let read = Interface::parse(&before.path, &before.to_string()).unwrap();
    for name in ["make", "show"] {
        let fingerprint = |m: &Interface| m.export(name).unwrap().fingerprint;
        assert_ne!(fingerprint(&before), fingerprint(&changed), "{name}");
        assert_eq!(fingerprint(&before), fingerprint(&unrelated), "{name}");
        assert_eq!(fingerprint(&before), fingerprint(&read), "{name}");
    }
}

#[test]
fn mistakes_in_exported_declarations_and_documentation_are_reported() {
    assert_eq!(
        error("export fn f(a: Real) {\n}\nexport fn g(a: Int, a: Int) {\n}\n"),
        "1:16: error: unknown type `Real`\n\
         3:21: error: parameter `a` is declared twice"
    );
    for (source, at) in [
        ("/// About the file.\nimport a\n", "1:1"),
        ("enum Event {\n    End\n    /// Nothing below.\n}", "3:5"),
    ] {
        assert_eq!(
            error(source),
            format!(
                "{at}: error: `///` documents the declaration below it, and there is none; use `//` for other comments"
            )
        );
    }
    assert_eq!(
        error("fn f() {\n} /// after\n"),
        "2:3: error: expected a newline after the function, found a `///` comment"
    );
    let unreadable = Interface::parse("a::b", "fn f() {\n}\n").unwrap_err();
    assert_eq!(
        unreadable[0].to_string(),
        "1:8: error: expected a newline after the function, found `{`"
    );
}
