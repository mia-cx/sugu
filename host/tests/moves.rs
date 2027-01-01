//! Ownership at evaluation, joins, and the next iteration.
use sugu::{Code, CompileError};

const TYPES: &str = "move struct T { x: Int }
move struct Box { t: T }
fn take(t: T) -> Bool { return true }
fn pair(a: &T, b: T) {}
fn borrow(t: &mut T) {}
";

fn check(body: &str) -> Vec<sugu::Diagnostic> {
    let source = format!("{TYPES}fn main() {{\nlet t = T(x: 1)\n{body}\n}}");
    match sugu::compile(&source, &[], true) {
        Ok(_) => vec![],
        Err(CompileError::Source(errors)) => errors,
        Err(CompileError::Internal(message)) => panic!("{message}"),
    }
}

#[test]
fn a_borrowed_match_protects_the_selected_owner_until_the_arm_ends() {
    use Code::*;
    for (body, code) in [
        ("let copy = move value", InvalidMove),
        ("Array#push(&mut value, 2)", ReadOnly),
        ("rows[0] = None", BorrowConflict),
        ("rows[1] = None", BorrowConflict),
        ("Array#remove(&mut rows, 0)", BorrowConflict),
        ("let moved = move rows", BorrowConflict),
    ] {
        let source = format!(
            "let rows: Array<Option<Array<Int>>> = [Some([1]), None]\nmatch &rows[0] {{\nSome(value) => {{ {body} }}\nNone => {{}}\n}}"
        );
        assert_eq!(check(&source).first().map(|d| d.code), Some(code), "{body}");
    }
    assert!(check("let slot: Option<T> = Some(move t)\nmatch &slot { Some(v) => print(v.x)\nNone => {} }\nslot = None").is_empty());
}

#[test]
fn print_does_not_suggest_a_move_that_it_still_cannot_print() {
    let errors = check("let xs = [1]\nprint(xs)");
    assert_eq!(errors[0].code, Code::UnsupportedFeature);
    assert_eq!(errors[0].fix, None);
}

#[test]
fn array_owners_cannot_be_copied_or_left_with_a_hole() {
    use Code::*;
    for (body, code) in [
        ("let copy = xs", MoveRequired),
        ("Array#copy(&xs)", InvalidMove),
        ("let empty: Array<T> = []\nArray#copy(&empty)", InvalidMove),
        ("let row = xs[0]", InvalidMove),
        ("let row = move xs[0]", InvalidMove),
        ("Array#push(&mut [1], 2)", InvalidBorrow),
        ("let row = [2]\nArray#insert(&mut xs, 0, row)", MoveRequired),
        (
            "replace(&mut xs[0], Array#remove(&mut xs, 0))",
            BorrowConflict,
        ),
        ("xs[false] = []", TypeMismatch),
        ("xs[0] = (move xs)[0]", InvalidMove),
        ("let empty = []", TypeMismatch),
        (
            "Array#push(&mut xs, Array#remove(&mut xs, 0))",
            BorrowConflict,
        ),
    ] {
        let errors = check(&format!("let xs = [[1]]\n{body}"));
        assert_eq!(
            errors.first().map(|e| e.code),
            Some(code),
            "{body}: {errors:?}"
        );
    }
}

#[test]
fn map_writes_need_exclusive_access_and_removal_transfers_ownership() {
    use Code::*;
    for (body, code) in [
        ("let bad: Map<Bool, Int> = Map()", TypeMismatch),
        ("let copy = m", MoveRequired),
        ("let row = m[0]", InvalidMove),
        ("Map#get(&m, 0)", InvalidMove),
        ("Map#getOr(&m, 0, [])", InvalidMove),
        ("m[\"wrong\"] = []", TypeMismatch),
        ("for k in &mut m {}", ReadOnly),
        ("for k in &m { k = 1 }", ReadOnly),
        ("for k in &m { m[k] = [] }", BorrowConflict),
        ("for k in &m { Map#remove(&mut m, k) }", BorrowConflict),
        ("for k, row in &m { Array#push(&mut row, k) }", ReadOnly),
        ("for k, row in &m { let x = move row }", InvalidMove),
        ("for k, row in &m { m[k] = [] }", BorrowConflict),
        ("for k, k in &m {}", DuplicateName),
        ("for k, row in &mut m {}", ReadOnly),
        ("for k, row in &[1] {}", TypeMismatch),
        ("for k, row in 0..1 {}", InvalidBorrow),
        ("replace(&mut m[0], replace(&mut m[1], []))", BorrowConflict),
    ] {
        let errors = check(&format!("let m: Map<Int, Array<Int>> = Map()\n{body}"));
        assert_eq!(
            errors.first().map(|e| e.code),
            Some(code),
            "{body}: {errors:?}"
        );
    }
}

#[test]
fn any_two_indices_of_one_array_overlap_but_distinct_array_fields_do_not() {
    let program = |args: &str| {
        format!(
            "move struct Pair {{ a: Array<Int>\nb: Array<Int> }}\n\
        fn swap(a: &mut Int, b: &mut Int) {{}}\nfn main() {{\n\
        let p = Pair(a: [1, 2], b: [3])\nswap({args})\n}}"
        )
    };
    assert!(sugu::compile(&program("&mut p.a[0], &mut p.b[0]"), &[], true).is_ok());
    let Err(CompileError::Source(errors)) =
        sugu::compile(&program("&mut p.a[0], &mut p.a[1]"), &[], true)
    else {
        panic!("accepted two writers to one array");
    };
    assert_eq!(errors[0].code, Code::BorrowConflict);
}

#[test]
fn transfers_take_effect_in_source_order_and_only_on_whole_owners() {
    use Code::*;
    for (body, code) in [
        ("pair(b: move t, a: &t)", MovedValue),
        ("let b = Box(t: move t)\nlet other = move b.t", InvalidMove),
        ("let b = Box(t: move t)\nlet other = b.t", InvalidMove),
        ("let b = Box(t: t)", MoveRequired),
        ("let u = move t\nborrow(&mut t)", MovedValue),
        ("let u = move t\nt.x = 2", MovedValue),
        (
            "let b = Box(t: move t)\nb.t = replace(&mut b.t, move b)",
            BorrowConflict,
        ),
        ("let u = move t\nt = move t", MovedValue),
        ("replace(&mut t, move t)", BorrowConflict),
        ("replace(&mut t, 3)", TypeMismatch),
        ("t.x = (move t).x", MovedValue),
    ] {
        let errors = check(body);
        assert_eq!(
            errors.first().map(|e| e.code),
            Some(code),
            "{body}: {errors:?}"
        );
    }
}

#[test]
fn an_earlier_borrow_rules_out_both_a_move_and_a_move_fix() {
    for body in ["pair(&t, t)", "pair(&t, move t)"] {
        let errors = check(body);
        assert_eq!(errors[0].code, Code::BorrowConflict, "{body}");
        assert_eq!(errors[0].fix, None, "{body}");
    }
}

#[test]
fn only_paths_that_continue_need_to_leave_the_owner_initialized() {
    for body in [
        "if true { take(move t) }\nprint(t.x)",
        "if false {} else { take(move t) }\nprint(t.x)",
        "let ok = false and take(move t)\nprint(t.x)",
        "let ok = true or take(move t)\nprint(t.x)",
        "while true { take(move t) }",
        "while take(move t) {}",
        "while take(move t) { t = T(x: 2) }\nprint(t.x)",
        "while true { if true { take(move t) } }",
    ] {
        let errors = check(body);
        assert_eq!(
            errors.first().map(|e| e.code),
            Some(Code::MovedValue),
            "{body}: {errors:?}"
        );
    }
    for body in [
        "if true { take(move t)\nreturn }\nprint(t.x)",
        "if false {} else { take(move t)\nreturn }\nprint(t.x)",
        "let u = move t\nif true { t = T(x: 2) } else { t = move u }\nprint(t.x)",
        "while true { let x = T(x: 1)\ntake(move x) }",
        "while true { if true { take(move t)\nreturn } }",
        "while true { take(move t)\nt = T(x: 2) }",
        "take(move t)\nlet i = 0\nwhile i < 2 { t = T(x: i)\ntake(move t)\ni = i + 1 }",
        "let u = move t\nwhile false {}\nt = move u\nprint(t.x)",
    ] {
        assert!(check(body).is_empty(), "{body}");
    }
}

#[test]
fn neither_kind_of_borrow_can_be_moved_out() {
    for mode in ["&", "&mut "] {
        let source = format!("{TYPES}fn give(t: {mode}T) -> T {{ return move t }}");
        let Err(CompileError::Source(errors)) = sugu::compile(&source, &[], false) else {
            panic!("moved out of {mode}T");
        };
        assert_eq!(errors[0].code, Code::InvalidMove);
    }
}
