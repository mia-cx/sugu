# Can Sugu read its own module interfaces?

**Yes, for the declarations and name checks in [#116](https://github.com/mia-cx/sugu/issues/116).**
The [parser using `try`](interface-parser/parse.sg) and the [original
parser](interface-parser/before.sg) both agreed with the compiler on all 22
inputs, interpreted and native. The rewrite removed seven checks of a shared
error field and added six source tokens. On the three valid modules we timed,
the rewrite originally took about 24% longer natively. [Changing how native
functions return large results](#why-the-native-parser-slowed-down) reduced
the gap on the text module to 4% with GCC 14.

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

## Why the native parser slowed down

The cost was in returning large values. On Linux amd64 a token occupies 24
bytes and a `Result<Token, String>` occupies 32. GCC 14 stored a 16-byte
piece of the payload at offset 8 and immediately loaded 16 bytes at offsets
0 and 16 to return the whole result. Both loads straddled earlier stores.
Callgrind counted only 0.24% more instructions for the rewrite over 5,000
parses of the text module. Instruction count misses the wait for those loads.

Moving the tag to the end alone saved about 4 ms per batch. Having
`require` return a Boolean and read the token only on failure saved less
than 1 ms. The larger gain came from returning the tag in a register and
writing just the active field into the caller's space. Native functions now
do this for results and options larger than 16 bytes.

| 5,000 parses of the text module | Original parser | With `try`, old returns | With `try`, separate tag |
| --- | ---: | ---: | ---: |
| GCC 14.2 | 46.76 ms | 58.05 ms | 48.59 ms |
| Clang 19.1 | 35.78 ms | 41.59 ms | 39.38 ms |

These are medians of 11 batches after warm-up on the same machine and core
as above, alternating run order. With GCC's `-fstack-usage`, the frame of
`parseInterface` fell from 2,976 to 2,256 bytes and `members` from 1,056
to 704. The three [speed programs](../../bench/README.md) produced identical
Clang binaries. In the 50,000-line benchmark, 11 alternating one-line edits
and cached rebuilds with GCC took a median 660 ms before and 652 ms after.

### Three levels of `try`

Build [the small program](interface-parser/chain.sg) and [its plain
equivalent](interface-parser/plain.sg) with `sugu build`. Both print
`219999965` over 20 million inputs. Each wrapper adds one so it has work
to do on success. Before this change GCC took 451 ms for the chain. Its
estimate in Sugu was 152 bytes per wrapper, too large for inlining. Writing
the two return constructors straight into the caller's slot brings the
estimate to 96 bytes, exactly the existing cutoff.

With the wrappers inlined, GCC took 17.87 ms against 16.93 ms plain, and
Clang 13.81 ms against 13.77 ms. The gap on GCC varied around 5%. A
blanket 5% bound doesn't hold. Remove the three additions and both programs
print `159999965`. Clang still took about 10.5 ms each, but GCC took
18.59 ms against 10.57 ms. In `objdump -d` all three calls and the tag
checks are gone. The larger `main` still checks the stack in the loop, and
GCC uses signed remainder instructions where it proved the plain input
nonnegative. Removing the stack check in an isolated measurement still
took 15.96 ms. The compiler keeps the check.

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
