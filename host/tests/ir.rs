//! Contracts that let backends reuse checked code after unrelated edits.

use sugu::{Span, compile, interp};

#[test]
fn moving_a_function_changes_reported_locations_but_preserves_its_body() {
    let source = "fn main() { fail(0) }\nfn fail(d: Int) { let x = -d\n  print(x / d)\n}";
    let before = compile(source, &[], true).unwrap();
    let after = compile(&source.replace("\nfn fail", "\n\n\n  fn fail"), &[], true).unwrap();
    assert_eq!(before.functions[1].body, after.functions[1].body);
    for (program, line) in [(&before, 3), (&after, 5)] {
        let Err(interp::Trap::Panic { message, span }) = interp::run(program, &mut Vec::new())
        else {
            panic!("expected division by zero");
        };
        assert_eq!(message, "division by zero");
        assert_eq!(span, Span { line, col: 11 });
    }
}
