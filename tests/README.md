# Test programs

Each test is a Sugu program with its expected result beside it. Every program runs
in the interpreter and as a native build, and each run is compared with the
expected result, never only with the other run.

| Folder | Programs that |
| --- | --- |
| `run/` | finish normally |
| `panic/` | stop with a panic, status 101 |
| `error/` | don't compile, status 1 |

## Add a test

Write `NAME.sg` and `NAME.expected`. The suite finds them by itself.

```text
status 101
--- stdout
before
--- stderr
panic: division by zero
  at {program}:4:13
```

- The first line is the exit status. Each section holds exact text. Leave out a
  section that should be empty.
- `{program}` in stderr stands for the program's path.
- `...` in stderr stands for any text within one line. Use it for wording that
  [the language contract](../docs/alpha.md) doesn't settle.
- A package of several files is a folder `NAME/` with `NAME.expected` beside it.

Run them with `cargo test --test conformance`. To run programs another way, such as
through a new backend, add one entry to `LANES` in
[conformance.rs](../host/tests/conformance.rs).

## Write the expected result yourself

**Work it out from [the language contract](../docs/alpha.md), never by copying what
the compiler printed.** Otherwise the test only proves that the compiler does what
it does.

A changed expectation changes the language. Put it in its own pull request, apart
from compiler changes, so it gets its own review.

`run/bayer.expected` comes from Ditherette's frozen `bayer_value` function
(`crates/ditherette-wasm/src/spec/dither/ordered.rs` at `bccea972`), for y from 0
to 7 and x from 0 to 7.

## Proof that the tests notice mistakes

`the_suite_notices_a_broken_compiler` plants one mistake at a time in the C that
Sugu generates, such as addition that wraps, and requires a named program to fail.
When the generated C changes shape, the test asks you to update that mistake.
