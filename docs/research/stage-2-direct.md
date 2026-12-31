# Stage 2 with the machine code generator

**A development build and run took 115–134 ms from scratch and 20.8–24.7 ms
after a one-line edit.** Both fit, with little room left after an edit.
The compiler has 108,080 bytes left under its 2 MiB limit.

These results replace the [earlier measurements](stage-2.md) for speed and
size. That report records `75964fd`, before Sugu generated machine code.

## What ran

On December 31, 2026 we ran [the benchmark](../../bench/README.md) four times
on heph (Linux amd64, Ryzen 9 7950X, 24 threads) with Sugu at `cefc01b`,
Rust 1.97.0 and Clang 19.1.7. The first two runs included Blood 0.0.26.
The table shows the second run.
Load average went from 5.2 to 6.6. Times are medians.

| | Limit | Sugu | Blood |
| --- | ---: | ---: | ---: |
| Check everything | 150 ms | 81.7 ms | 420 ms |
| Check after a one-line edit | 10 ms | 7.50 ms | 63.3 ms |
| Development build of everything | 200 ms | 122 ms | 1,144 ms |
| Development build after a one-line edit | 25 ms | 24.7 ms | 401 ms |
| Release build of everything | 2,500 ms | 1,261 ms | 2,962 ms |
| Release build after a one-line edit | 360 ms | 359 ms | 418 ms |
| Compiler peak memory | 64 MiB | 44.4 MiB | 289.6 MiB |
| Compiler size | 2 MiB | 1.9 MiB | 50.6 MiB |
| Smallest release program | 32 KiB | 12 KiB | 103 KiB |
| Its start time | 0.50 ms | 0.45 ms | 0.47 ms |
| Its private memory | 104 KiB | 104 KiB | 104 KiB |
| Its resident memory | 1.7 MiB | 1.4 MiB | 1.6 MiB |
| Function calls | Blood | 8.29 ms | 8.34 ms |
| Error diffusion | Blood | 7.93 ms | 8.15 ms |
| Prime counting | Blood | 10.8 ms | 10.8 ms |
| 1,000 tests | Blood | 6.26 ms | 1,089 ms |
| 1,000 tests after a one-line edit | Blood | 6.01 ms | 347 ms |

The [generated project](codegen/gen.py) has 50,000 lines of integer code
and a main module. `sugu direct .` checks, generates machine code and runs
it. Blood's development time ends at the build. Each of five cold runs
starts with an empty cache. Each of five edits changes one constant in
`m25.sg` and keeps the cache. Every run printed the same answer as the
release executable built from that source. The comparison is untimed.

Sugu's memory figure is the largest peak across checking, emitting C and
direct builds. Blood's is for a development build. The separate C compiler
peaked at 102.4 MiB. Across 40 pairs, Sugu was faster at error diffusion.
The ranges for calls and prime counting included a tie.

Apple silicon still needs its own measurements.

## Where an edited release build spends its time

**The comparison with Blood is mixed.** After a one-line edit, Sugu took
354 ms against Blood's 339 ms in the first run and 359 ms against 418 ms
in the second. With `--sugu` it took 362 and 350 ms. A fifth run took
363 ms. Two runs missed the 360 ms limit by 2 and 3 ms. With no change,
the first four runs took 89–100 ms. We keep the limit and will measure
both compilers together when judging it.

At `65fe2fd` we timed 36 more edits to `m25.sg` on heph. We built each edit
twice, once normally and once with a timer around each invocation of Clang.
The builds used separate warm caches and took turns going first. The answers
matched for every edit. The table gives medians in ms for
each set of 12 edits. Load is the one-minute average at the start and end.

| Load | Normal build | With timers | Before Clang | Toolchain queries | Rest of compilation | Link | Other |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 19.8 → 17.2 | 397 | 398 | 10 | 40 | 297 | 49 | 4 |
| 11.0 → 9.6 | 361 | 366 | 9 | 36 | 273 | 46 | 3 |
| 6.1 → 5.6 | 374 | 370 | 9 | 36 | 276 | 46 | 3 |

The normal builds missed by 1 and 14 ms in the two lighter sets and by
37 ms in the busiest. The last five columns split the build with timers.
Clang starts while Sugu checks which compiler and headers it has, so we
count that overlap once, under queries. Other time falls between compiling
and linking and after the link. Medians needn't add up to the total.

**Compiling one changed module takes most of the time.** Clang recompiles
all 50 functions in it. Compiling just that generated C with the same flags
produced a byte-for-byte match for the cached object. The median of nine
runs was 285 ms. We'll leave the build unchanged for now.

## What fits beside the generator

[`sh bench/direct-size.sh`](../../bench/direct-size.sh) built the compiler
with and without the generator. The file grew from 1,824,784 to 1,989,072
bytes, a difference of 164,288. Count the whole file again when adding
JavaScript output. The size of an emitter's own functions misses code
shared with other parts of the compiler, inlined code and data.

These six groups of named functions took the most space in a release build
with symbols.

| Part | Bytes |
| --- | ---: |
| Checking and lowering (`lower`) | 216,332 |
| Machine code generator (`direct`) | 122,332 |
| Interpreter (`interp`) | 99,878 |
| Packages (`package`) | 94,541 |
| C emitter (`emit_c`) | 66,859 |
| Parser (`parser`) | 53,296 |

To repeat the count, keep each function address once and group by the
first name after `sugu::`. These counts leave out functions with other
prefixes, including much of Rust's standard library.

```sh
cargo build --release --bin sugu --config 'profile.release.strip=false' --target-dir target/bench-symbols
nm -S -t d --demangle=rust target/bench-symbols/release/sugu |
  awk '$3 ~ /^[tT]$/ && !seen[$1]++ && $4 ~ /^<?sugu::/ {
    split($4, name, "::"); bytes[name[2]] += $2
  } END {for (part in bytes) print bytes[part], part}' | sort -nr | head -6
```
