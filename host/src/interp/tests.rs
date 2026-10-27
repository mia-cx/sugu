use super::*;
use crate::{lexer, lower, parser, validate};

fn compile(source: &str) -> Program {
    let decls = parser::parse(lexer::lex(source)).unwrap();
    let program = lower::lower(&decls).unwrap();
    validate::validate(&program).unwrap();
    program
}

fn run_on_stack(program: &Program, stack_bytes: usize) -> (Result<(), Trap>, Vec<u8>) {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(stack_bytes)
            .spawn_scoped(scope, || {
                let mut output = Vec::new();
                let result = run(program, &mut output);
                (result, output)
            })
            .unwrap()
            .join()
            .unwrap()
    })
}

#[test]
fn deep_calls_with_many_locals_and_nested_control_obey_the_exact_limit_on_a_small_stack() {
    // Proves 10000 active calls succeed and the next call traps at its source
    // location, even when large frames and branches rule out host recursion.
    let mut function = String::from("fn dive(n: Int) -> Int {\nlet saved = n\n");
    for index in 0..128 {
        function.push_str(&format!("let local{index} = {index}\n"));
    }
    function.push_str("if n == 0 { return saved }\n");
    function.push_str(&"if true {\n".repeat(64));
    let call_span = Span {
        line: function.lines().count() as u32 + 1,
        col: 8,
    };
    function.push_str("return dive(n - 1) + saved\n");
    function.push_str(&"}\n".repeat(64));
    function.push_str("return -1\n}\n");

    for (argument, expected) in [(9998, Some("49985001\n3\n")), (9999, None)] {
        let source = format!("{function}fn main() {{\nprint(dive({argument}))\nprint(dive(2))\n}}");
        // Compilation, validation, and IR destruction are outside the small
        // thread: this experiment removes recursion only from execution.
        let program = compile(&source);
        let (result, output) = run_on_stack(&program, 64 * 1024);
        if let Some(expected) = expected {
            assert!(result.is_ok(), "10000 active calls must succeed");
            assert_eq!(output, expected.as_bytes());
        } else {
            assert!(output.is_empty());
            assert!(matches!(result,
                Err(Trap::Panic { message: PANIC_CALL_DEPTH, span }) if span == call_span
            ));
        }
    }
}

#[test]
fn nested_blocks_inside_calls_do_not_use_the_host_stack() {
    // Proves the 120-branch dive(16) reproduction fits an ordinary 2 MiB
    // host thread; eliminating function recursion alone would not suffice.
    let source = format!(
        "fn dive(n: Int) {{\nif n == 0 {{\nprint(42)\nreturn\n}}\n{}dive(n - 1)\n{}\n}}\nfn main() {{ dive(16) }}",
        "if true {\n".repeat(120),
        "}\n".repeat(120),
    );
    let program = compile(&source);
    let (result, output) = run_on_stack(&program, 2 * 1024 * 1024);
    assert!(result.is_ok());
    assert_eq!(output, b"42\n");
}

#[test]
fn nested_loops_and_returns_resume_the_correct_caller_and_block() {
    // Proves nested loop exits, early returns, discarded values, void returns
    // and fallthrough preserve the caller's control position and locals.
    let program = compile(
        "fn choose(n: Int) -> String {\n\
         let outer = 0\n\
         while outer < 3 {\n\
         outer = outer + 1\n\
         let inner = 0\n\
         while inner < 2 {\n\
         inner = inner + 1\n\
         if outer == n and inner == 2 { return \"found\" }\n\
         }\n\
         }\n\
         return \"missing\"\n\
         }\n\
         fn stop() {\n\
         while true {\n\
         if true { return }\n\
         }\n\
         print(99)\n\
         }\n\
         fn fallthrough() { print(true) }\n\
         fn main() {\n\
         print(choose(2))\n\
         choose(3)\n\
         stop()\n\
         fallthrough()\n\
         print(choose(5))\n\
         print(7)\n\
         }",
    );
    let mut output = Vec::new();
    assert!(run(&program, &mut output).is_ok());
    assert_eq!(output, b"found\ntrue\nmissing\n7\n");
}

#[test]
fn a_partial_output_failure_stops_execution_before_the_next_trap() {
    // Proves each print type propagates the writer's error and stops before
    // subsequent effects, preserving bytes already accepted by the writer.
    struct FailAfter {
        bytes: Vec<u8>,
        remaining: usize,
    }

    impl Write for FailAfter {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if self.remaining == 0 {
                return Err(io::Error::new(io::ErrorKind::BrokenPipe, "closed"));
            }
            let count = bytes.len().min(self.remaining);
            self.bytes.extend_from_slice(&bytes[..count]);
            self.remaining -= count;
            Ok(count)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    for (value, expected) in [("123", "12"), ("true", "tr"), ("\"abc\"", "ab")] {
        let program = compile(&format!("fn main() {{\nprint({value})\nprint(1 / 0)\n}}"));
        let mut output = FailAfter {
            bytes: Vec::new(),
            remaining: 2,
        };
        let Err(Trap::Output(error)) = run(&program, &mut output) else {
            panic!("the output error must precede division by zero");
        };
        assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
        assert_eq!(error.to_string(), "closed");
        assert_eq!(output.bytes, expected.as_bytes());
    }
}
