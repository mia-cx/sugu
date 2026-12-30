# Can Sugu read its own module interfaces?

**Yes, for the declarations and name checks in [#116](https://github.com/mia-cx/sugu/issues/116).**
The [parser using `try`](interface-parser/parse.sg) and the [original
parser](interface-parser/before.sg) both agreed with the compiler on all 22
inputs, interpreted and native. The rewrite removed seven checks of a shared
error field and added six source tokens. On the three valid modules we timed,
the rewrite took about 24% longer natively.

With `try`, a helper can return the first error immediately. In the original
parser, forgetting to check the error in a loop could leave it reading the
same token forever. The new parser has 17 uses of `try` and one `match` at
the boundary where the host requires a string.

## Run it

From the repository root with Rust and a C compiler installed, run

```sh
cargo build --release
cargo run --release --manifest-path docs/research/interface-parser/Cargo.toml -- --time --before
cargo run --release --manifest-path docs/research/interface-parser/Cargo.toml -- --time
uv run --no-project --with tiktoken python docs/research/interface-parser/tokens.py
```

`--before` selects the original parser. Omit `--time` to check agreement alone.
The last command counts source tokens.
If you configure a different Cargo target directory, export `CARGO_TARGET_DIR`
for all three Cargo commands so the runner uses the compiler you just built.

## What agreed

The [runner](interface-parser/src/main.rs) reads the saved output of
[`sugu interface std::math`](interface-parser/math.txt) and
[`sugu interface std::text`](interface-parser/text.txt) from
[bee0dd8](https://github.com/mia-cx/sugu/commit/bee0dd809171190b613dc32b856cff87176fc139).
This keeps the inputs fixed as the library grows. The experimental parsers
read named types and arrays. `Result` and `Option` in input signatures
fall outside this subset.

A third module has a documented menu, a forward reference to its item type, nested arrays
in a move-only struct, both kinds of borrow and a trailing parameter comma.
The fourth valid input is empty.

Each parser returns the declaration names' line and column followed by the
canonical interface. The runner compares that text with the compiler's
[`Interface::parse`](../../host/src/interface.rs) and its display output.
The compiler exposes function name positions. For the three struct names,
the runner supplies the positions by hand.

The other 18 inputs have written expectations for the first diagnostic's
code, line and column. They cover missing punctuation, truncated input,
a lone slash, declarations on the same line, an empty struct, duplicate
names, unknown types and documentation without a declaration. The lone
slash caught a bug in the first scanner. It skipped the rest of the line
after any slash. Now it requires `//`.

The experiment assumes one published module with structs before functions,
ASCII identifiers and UTF-8 documentation. It leaves out imports, bodies,
full lexical validation, recursive layout and ownership checks, nesting
limits and the ordering of multiple errors. The production compiler stays
unchanged.

## Source and retries

| Implementation | Code lines | Tokens |
| --- | ---: | ---: |
| Sugu with a shared error field | 214 | 1,813 |
| Sugu with `try` and the host adapter | 212 | 1,819 |
| [Rust, same subset](interface-parser/src/parse.rs) | 209 | 1,521 |
| Rust runner and cases, separate | 193 | 1,827 |

[Counting script](interface-parser/tokens.py) uses `o200k_base`. It removes
full-line comments, counts nonblank lines and keeps internal blank lines for
tokens. The runner count excludes the two saved inputs. All three parsers
scan into tokens, check names with linear searches and render the same string.
The production compiler shares code with the full language, so its source
size would measure a different task.

For the original parser I used the [alpha guide](../alpha.md) and `sugu interface std` as references.
I already knew Sugu and the host compiler. **One compiler diagnostic required
a retry** when I switched to the standard library for prefix checks.
Both `fmt --check` and `test` reported the same conflict at line 52, column 17
of that draft.

> `text` is an imported module; rename this, or the import with `as`

`import std::text as strings` fixed it. The slash correction came from a
comparison failure, separate from the compiler retry.

## Median microseconds per module

| Input | Bytes | Native before | Native with `try` | Interpreter before | Interpreter with `try` |
| --- | ---: | ---: | ---: | ---: | ---: |
| Math | 425 | 5.57 | 6.92 | 245.37 | 254.72 |
| Text | 980 | 9.03 | 11.18 | 538.47 | 549.77 |
| Menu | 237 | 4.91 | 6.11 | 239.07 | 250.74 |

In this run the rewrite took 23.8–24.4% longer natively and 2–5% longer in the
interpreter. Reversing the run order gave a 21–26% native increase. The
timings cover the whole parser, including the host adapter. They do not
isolate the cost of a single `try` or measure the error path.

| Input | Rust subset | Echo | Production Rust |
| --- | ---: | ---: | ---: |
| Math | 2.31 | 0.26 | 5.71 |
| Text | 4.01 | 0.28 | 11.98 |
| Menu | 2.77 | 0.24 | 7.90 |

These reference columns come from the run with `try`. The last column times
`Interface::parse` alone. It resolves layouts and computes fingerprints,
and returns a structured interface without rendering it. The [original
measurements](https://github.com/mia-cx/sugu/blob/bee0dd8/docs/research/interface-parser.md)
used an earlier compiler. Both versions above used the same compiler from
bee0dd8.

Measured on an AMD Ryzen 9 7950X under Linux, pinned to CPU 10 with
`taskset -c 10`, using rustc 1.97.0 in release mode and GCC 14.2 at `-O2`
through `sugu build`. Compilation and input generation precede timing.
Each column uses one warm-up batch and the median of nine further batches.

- Rust runs 5,000 subset parses or 1,000 production parses per batch.
- Native Sugu starts one process per 5,000 parses of a string literal and
  checks the summed output lengths. This includes amortized process startup.
- The interpreter runs 20 calls per batch through `Runtime::call`. Echo
  measures 1,000 calls returning the input string unchanged through the
  same API. It includes argument and result conversion. The interpreter
  column includes that overhead, which was below 0.3 µs in the echo test.

## Where the language got in the way

- **Errors.** The original helper `identifier` could report a failure and
  still return the token it rejected. With `let name = try identifier(&mut p)`,
  only a valid token reaches the next line. `require` returns the matched
  token on success because Sugu has no unit type to use in `Result`.
- **Scanning.** Byte comparisons spell newline, slash and arrow as 10, 47,
  45 and 62. ASCII letter and digit predicates and byte literals would make
  those tests readable. Each `String#slice` owns its bytes. Rust tokens borrow
  slices. A prefix test at a byte offset or a way to compare a source span
  with text would let the scanner avoid copying tokens just to inspect them.
  These timings do not isolate the cost of those copies.
- **Names.** An eight-line `contains` loop stands in for `Array#contains`.
  Linear search sufficed for these modules. Larger modules would be a
  better test of the need for maps.
- **Output.** The embedding API carries scalars and strings. To compare a
  whole interface in one call, the parsers collect fragments, join them
  and return text with the positions on the first line. A compiler using the
  result across that boundary would benefit from structured return values.
  Rust handles file access throughout.

GPT-6.3 Astra implemented the experiment in Codex. Claude Opus 5.6 and Astra
chose the scope and measurements together.
