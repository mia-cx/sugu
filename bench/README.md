# Benchmark against Blood

```sh
python3 bench/bench.py
```

`--sugu` leaves out Blood, which takes most of the time. The rows that have Blood's
result as their limit are then unavailable.

Prints every limit in [DIRECTION.md](../DIRECTION.md#speed-and-memory-limits) with
Sugu's result, Blood's, and pass, miss or unavailable. It takes about a minute and
a half on Linux amd64, and needs Python, Cargo, GCC and curl.

- The first run downloads Blood 0.0.26 to `~/.cache/sugu-bench` and checks its
  hash. Without Clang on the machine, it also unpacks Debian's Clang there. Both
  take about 510 MB. Delete the folder to remove them.
- To compare with a newer Blood, change the version and hash in
  [tools.sh](tools.sh).
- Times are medians. Load from other programs moves them, start time most of all,
  so read a result close to its limit as undecided and run it again. The last lines
  give the load.
- The speed programs of Sugu and Blood run in turns, 40 times each. The result is a miss
  when Sugu is slower with 95% certainty, however little, and `even` when the difference
  comes and goes. The lines below the table give the range.
- Each speed program prints an answer that was worked out separately. A wrong
  answer stops the benchmark.
- Sugu checks and builds use a private cache. A full check or build starts
  with that cache empty. Before timing an edit, the benchmark also measures
  a check or build with no changes. Release builds use Clang when available.
- It doesn't run in CI, where timings vary too much.

## Direct development builds

On Linux amd64 or Apple silicon, run the two-module program from
[issue 161](https://github.com/mia-cx/sugu/issues/161).

```sh
cargo run --features direct -- direct host/tests/direct
cargo run --features direct -- direct tests/run/bayer.sg
cargo run --features direct -- direct tests/run/text-calls
cargo run --features direct -- direct tests/run/row.sg
cargo test --features direct --bin sugu --test direct
cargo test --features direct --test conformance direct_matches_every_run_and_panic
```

The first command prints `36 37` twice. The second prints all 64 ranks of
Ditherette's Bayer matrix. The third passes the same text twice, replaces
a label and prints the new and old values. The fourth dithers four pixels in place
and prints `black white black white`. The tests also try the first program with its
final argument set to `true`. That run prints one line, then panics at
`edit.sg:23:23`. The tests check both runs against written results and record
when each of the three text buffers loses its last owner.

The experimental command generates machine code in memory from checked Sugu.
`main` can take arguments and return an integer exit status.
Functions can pass and return `Int`, `Float`, `Bool`, `String`, structs, lists, maps,
enums, `Option` and `Result`. These can nest. Try
`cargo run --features direct -- direct tests/run/variant-lists.sg` to
borrow the contents of an enum with `match` and pass failures on with `try`.
Run
`cargo run --features direct -- direct tests/run/for-array-fields.sg` to
edit one field of a tile while reading another. Active calls share the
interpreter's limits of 10,000 calls and 64 MiB, including the paths of
borrowed fields and elements. Each procedure gets a stack frame sized
for its arguments, locals and temporaries. Once a statement finishes,
the next one can reuse space for temporary values with the same layout.
The generator refuses a program before it starts if any frame needs
more than 4,080 bytes. Generated code
is limited to 512 KiB per function and 128 MiB for the whole program.

Try a range or `while` loop with `break`, `continue`, `if`/`else` and early
`return`. The generator supports checked arithmetic, comparisons,
boolean logic and printing numbers, booleans and text, also with `printError`.
Run `cargo run --features direct -- direct tests/run/float.sg` to see decimal
arithmetic, rounding and parsing.
Programs read their input and use files as with `sugu run`. Try
`cargo run --features direct -- direct --write reports examples/keep.sg today.txt`
with the errors of a build as its input.
Strings support literals, `+`, `==`, `!=`, `String#fromInt`, `String#fromFloat`,
`String#fixed`, `String#len`, `String#byteAt`, `String#slice` and `String#join`.
Lists support indexing,
iteration, moves, element borrows, `replace`, `Array#len`, `Array#push`,
`Array#remove` and `Array#copy`. Maps support integer and text keys,
entry borrows, insertion, replacement, removal and lookup. Run
`cargo run --features direct -- direct tests/run/maps.sg` to count words
and visit them in insertion order. Lists, maps and computed strings share
the interpreter's 64 MiB heap limit. Each nonempty computed string counts once
until its last owner lets go. Literals are free.
Only functions reachable from `main` are generated. An unsupported operation
in any of them stops the build before execution. Use only trusted inputs.
Normal builds omit this command.

On Linux amd64, `sh bench/direct-size.sh` builds the same revision twice.
The enabled compiler must fit in 2 MiB and the difference in 128 KiB.
