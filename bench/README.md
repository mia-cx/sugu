# Benchmarks

## Against Blood

```sh
python3 bench/bench.py
```

`--sugu` leaves out Blood, which takes most of the time. The rows that have Blood's
result as their limit are then unavailable.

Prints every limit in [DIRECTION.md](../DIRECTION.md#speed-and-memory-limits) with
Sugu's result, Blood's, and pass, miss or unavailable. It takes about a minute and
a half on Linux amd64, and needs Python, Cargo, GCC and curl.

- The benchmark builds and runs the compiler in `CARGO_TARGET_DIR` when set,
  otherwise in the repository's `target` folder. Relative paths start where
  you launch the benchmark.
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
- Each full check or build starts with an empty private cache. For an edit,
  the benchmark changes one constant and keeps the previous build's cache.
  Release builds use Clang when available.
- Development times include running the program in Sugu. `sugu direct .`
  requires machine code, so falling back to the interpreter would fail the
  benchmark. Every result must match the release executable for the same
  source. Building and running that executable happens outside the timer.
  Blood's development times end when the build finishes.
- It doesn't run in CI, where timings vary too much.

See the [stage 2 measurements on brontes](../docs/research/stage-2-brontes.md)
and the [earlier breakdown of the compiler's size](../docs/research/stage-2-direct.md#what-fits-beside-the-generator).

## Maps

Run `python3 bench/maps.py` with Cargo, Python 3 and Clang or GCC. It checks each
answer, warms each program once, then reports median wall time over nine runs,
rotating which program goes first. Native executables are built before timing.
`sugu run` includes checking and generating machine code.

The [counter](programs/count.sg) makes a million updates, cycling through
120,000 distinct integers. It then visits each key once to check the counts.
The [Rust version](programs/count.rs) tries both a single search with `entry`
and the two searches that Sugu does to read a count and write it back.

| Counter | One search | Read then write |
| --- | ---: | ---: |
| Sugu native | | 162 ms |
| `sugu run` | | 223 ms |
| Rust `HashMap` | 16 ms | 18 ms |
| Rust `BTreeMap` | 75 ms | 135 ms |

The [log comparison script](../docs/research/real-scripts/compare.sg) reads the
same generated Go test log twice, builds two maps keyed by package and test
name, then checks each map against the other. All tests pass.

| Input per log | Sugu native | `sugu run` |
| --- | ---: | ---: |
| 30,000 tests in shuffled order, one result each | 70 ms | 240 ms |
| 10,000 tests in package order, each with a start, two lines of output and a result | 67 ms | 306 ms |

These are whole script times. In a separate run, storing the same names and
results in arrays and skipping both comparison loops cut native time from
68 to 35 ms on the first input and from 65 to 60 ms on the second. Even
skipping that work saved little when most records were for other events.

Measured at `f06f11f` on one core of an AMD Ryzen 9 7950X running Linux x86-64
with Clang 19.1.7 and `rustc 1.97.0 -O`. The separate run used `377c7cc`.

### Why the native map still uses a tree

The tree keeps a [limit on key comparisons](../docs/alpha.md#order-and-cost)
even for keys that all land in the same slot. A plain hash table can't promise
that. A [prototype](https://github.com/mia-cx/sugu/commit/19ea903c462e90f44b592fe04bbf4e467fce8ed8)
gave each slot one entry and put the rest in the tree. It added eight bytes
per entry of allocated capacity on these inputs.

| Native program | Tree | Slots and tree |
| --- | ---: | ---: |
| Counter | 163.8 ms | 13.2 ms |
| Report on shuffled results | 70.3 ms | 53.1 ms |
| Report with ordinary test output | 64.4 ms | 64.5 ms |

These are medians of 21 pairs on the same machine, alternating which ran
first. The counter favours this design. Once the table reaches its final
size, each integer key maps to a distinct slot. For the shuffled report,
the median time saved per pair was 24.7%, just short of the 25% we set
beforehand. On ordinary logs the times were indistinguishable.

Keep the smaller tree until a real script spends much of its time on maps.
Look first at scripts that repeatedly count the same keys.

## Direct development builds

On Linux amd64 and Apple silicon, `sugu run` generates machine code in memory. `sugu direct`
does the same, but reports what it refuses instead of using the interpreter, and
`--interpret` always uses the interpreter. The primes program of this folder takes 18 ms
instead of 878. Try the two-module program from
[issue 161](https://github.com/mia-cx/sugu/issues/161).

```sh
cargo run -- direct host/tests/direct
cargo run -- direct tests/run/bayer.sg
cargo run -- direct tests/run/text-calls
cargo run -- direct tests/run/row.sg
cargo test --bin sugu --test direct
cargo test --test conformance direct_matches_every_run_and_panic
```

The first command prints `36 37` twice. The second prints all 64 ranks of
Ditherette's Bayer matrix. The third passes the same text twice, replaces
a label and prints the new and old values. The fourth dithers four pixels in place
and prints `black white black white`. The tests also try the first program with its
final argument set to `true`. That run prints one line, then panics at
`edit.sg:23:23`. The tests check both runs against written results and record
when each of the three text buffers loses its last owner.

`main` can take arguments and return an integer exit status.
Functions can pass and return `Int`, `Float`, `Bool`, `String`, structs, lists, maps,
enums, `Option` and `Result`. These can nest. Try
`cargo run -- direct tests/run/variant-lists.sg` to
borrow the contents of an enum with `match` and pass failures on with `try`.
Run
`cargo run -- direct tests/run/for-array-fields.sg` to
edit one field of a tile while reading another. Active calls share the
interpreter's limits of 10,000 calls and 64 MiB, including the paths of
borrowed fields and elements. Each procedure gets a stack frame sized
for its arguments, locals and temporaries. Once a statement finishes,
the next one can reuse space for temporary values with the same layout.
The generator refuses a program before it starts if any frame needs
more than 32,752 bytes. Generated code
is limited to 512 KiB per function and 128 MiB for the whole program.

Try a range or `while` loop with `break`, `continue`, `if`/`else` and early
`return`. The generator supports checked arithmetic, comparisons,
boolean logic and printing numbers, booleans and text, also with `printError`.
Run `cargo run -- direct tests/run/float.sg` to see decimal
arithmetic, rounding and parsing.
Programs read their input and use files as with `sugu run`. Try
`cargo run -- direct --write reports examples/keep.sg today.txt`
with the errors of a build as its input.
Strings support literals, `+`, `==`, `!=`, `String#fromInt`, `String#fromFloat`,
`String#fixed`, `String#len`, `String#byteAt`, `String#slice` and `String#join`.
Lists support indexing,
iteration, moves, element borrows, `replace`, `Array#len`, `Array#push`,
`Array#remove` and `Array#copy`. Maps support integer and text keys,
entry borrows, insertion, replacement, removal and lookup. Run
`cargo run -- direct tests/run/maps.sg` to count words
and visit them in insertion order. Lists, maps and computed strings share
the interpreter's 64 MiB heap limit. Each nonempty computed string counts once
until its last owner lets go. Literals are free.
Only functions reachable from `main` are generated. An unsupported operation
in any of them stops the build before execution. Use only trusted inputs.
`--no-default-features` builds a compiler without it.

On Linux amd64, `sh bench/direct-size.sh` builds the same revision twice.
The compiler must fit in 2 MiB. The build without the generator proves that it still works,
and the difference shows what the generator adds.
