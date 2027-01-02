# Stage 2 on brontes

**Sugu met every fixed limit with all 16 CPUs available. The compiler has
19,904 bytes left under 2 MiB.** The undo example kept eight changes in memory
and used about the same space after 200,000 edits as after 2,000. With four
CPUs, a full release build missed the 2.5 s limit on both compiler versions.

These are the [original Linux limits](../../DIRECTION.md#speed-and-memory-limits).
The [earlier measurements](stage-2-direct.md) were on heph with 24 threads.
The move changed the machine and toolchain. We kept the limits and repeated
the earlier compiler here to separate those changes from changes in Sugu.

The [agent cost comparison](round-five.md) gave the other stage 2 result.
A complete program cost Haiku 5.5 about 1.7 times as much in Sugu as in Rust.
The [build plan](../build-plan.md#does-sugu-save-tokens) calls for the deciding
comparison before stage 4.

## All 16 CPUs

On January 2, 2027, GPT-6.3 Astra ran the [benchmark](../../bench/README.md)
with Sugu at `2a2df24e` and Blood 0.0.26. Claude Opus 5.6 proposed the repeat
with the earlier compiler. Brontes was an Ubuntu 26.04 x86-64 guest on KVM
with a Ryzen 9 7950X, 16 virtual CPUs and 7.7 GiB of RAM. We used Rust 1.97.0
and Clang 21.1.8. The one-minute load average went from 2.5 to 2.3 during this
comparison. About 5 GiB was available at both ends.

| Measure | Limit | Sugu | Blood |
| --- | ---: | ---: | ---: |
| Check everything | 150 ms | 83.1 ms | 998 ms |
| Check after a one-line edit | 10 ms | 6.82 ms | 28.6 ms |
| Development build | 200 ms | 119 ms | 2,967 ms |
| Development build after an edit | 25 ms | 21.6 ms | 823 ms |
| Release build | 2,500 ms | 1,337 ms | 7,101 ms |
| Release build after an edit | 360 ms | 348 ms | 505 ms |
| Compiler peak memory | 64 MiB | 44.4 MiB | 272.1 MiB |
| Compiler size | 2 MiB | 2,077,248 bytes | 50.6 MiB |
| Smallest release program | 32 KiB | 12 KiB | 170 KiB |
| Start time | 0.50 ms | 0.45 ms | 0.50 ms |
| Private dirty memory | 104 KiB | 100 KiB | 256 KiB |
| Resident memory | 1.7 MiB | 1.6 MiB | 1.9 MiB |
| Function calls | Blood | 8.09 ms | 8.05 ms |
| Error diffusion | Blood | 7.90 ms | 8.19 ms |
| Prime counting | Blood | 10.9 ms | 10.9 ms |
| 1,000 tests | Blood | 5.91 ms | 1,801 ms |
| Tests after an edit | Blood | 5.83 ms | 446 ms |

The 50,000-line program uses integer arithmetic. Each direct build also ran
the program and matched the release executable. Both languages agreed before
and after the edit. Blood's development time ends at the build. Sugu's peak
covers checking, emitting C and direct builds. Blood's covers a development
build. The separate C toolchain peaked at 96.6 MiB.

Each speed program gave its expected answer. Over 40 alternating pairs,
the 95% ranges for Sugu's time as a share of Blood's were 99.7–101.2% for
calls, 96.1–97.0% for diffusion and 98.6–99.7% for primes. Calls were a tie.
The small difference for primes disappears when rounded to tenths of a millisecond.

## What changes with four CPUs

Both compiler versions ran the same benchmark with separate Cargo targets.
The rows below are in run order. The first run of the current compiler at
each CPU count included Blood. The other runs used `--sugu`. Times are medians
in milliseconds. Load is the one-minute average before and after each run.

| CPUs | Sugu | Development after edit | Release from scratch | Release after edit | Load |
| ---: | --- | ---: | ---: | ---: | ---: |
| 4 | `2a2df24e` | 23.2 | 3,699 | 351 | 0.6 → 1.3 |
| 4 | `cefc01b` | 21.8 | 3,816 | 368 | 1.3 → 1.6 |
| 16 | `cefc01b` | 21.5 | 1,356 | 352 | 1.4 → 2.5 |
| 16 | `2a2df24e` | 21.6 | 1,337 | 348 | 2.5 → 2.3 |
| 4 | `2a2df24e` | 23.6 | 3,838 | 359 | 2.3 → 2.5 |
| 16 | `2a2df24e` | 21.4 | 1,338 | 357 | 2.5 → 4.3 |

On four CPUs Blood took 7,027 ms from scratch and 560 ms after an edit.
Sugu's full release build runs Clang on independent modules in parallel.
Both versions missed by much the same amount when restricted. The older
compiler also missed the edited release limit by 8 ms once. Today's compiler
came within 1 ms of it. The [earlier breakdown](stage-2-direct.md#where-an-edited-release-build-spends-its-time)
showed that Clang recompiles all 50 functions of the changed module.

For the four-CPU miss, the next native build experiment is to time Clang
per module and try grouping modules for cold builds. Measure at both CPU
counts and check the cost of the next edit too. If edited
builds go over 360 ms again, repeat the timed breakdown before changing the
cache. Keep measuring the whole compiler file as the library grows.

To repeat from the repository root, use a fresh target for each compiler.
For `cefc01b`, use this revision's `bench/bench.py` so it measures direct builds.

```sh
export CARGO_TARGET_DIR="$HOME/.cache/sugu-target/$(git rev-parse --short HEAD)"
export CARGO_BUILD_JOBS=4
umask 077
nice python3 bench/bench.py
nice taskset -c 4-7 python3 bench/bench.py
```

Cargo's job count controls building Sugu itself. CPU affinity also limits
the programs under test, including Sugu's parallel C builds.

## Eight undos

Run the [example](../../examples/undo.sg) with `sugu run examples/undo.sg`.
It edits 16 tiles of 65,536 pixels and undoes the last eight changes. For
the other runs only the edit count on the last call changed. Every run
printed the expected two progress lines and eight reversals. We checked
each tile, pixel and red value independently. Pixel positions repeat every
65,536 edits, so the 200,000-edit case also checks pixels changed before.

| Edits | Native peak RSS | Direct peak RSS | Interpreter peak RSS |
| ---: | ---: | ---: | ---: |
| 2,000 | 8,284 KiB | 16,932 KiB | 55,136 KiB |
| 20,000 | 8,284 KiB | 16,840 KiB | 55,148 KiB |
| 200,000 | 8,284 KiB | 16,980 KiB | 55,120 KiB |

GNU `time -f %M` measured peak resident memory on four CPUs. We took the
largest of three runs of the executable built with `CC=clang sugu build`
and of `sugu direct`, and one run of `sugu --interpret` at each size.
The direct and interpreted figures include the compiler. This tests one
bounded history, with no claim about every program.

## Apple silicon

The [Mac tests](../../.github/workflows/mac.yml) check results. We still need
a native arm64 benchmark run on a quiet Mac, a Blood build for that target,
and a replacement for the Linux startup and memory probe. Record the machine,
toolchain and memory definitions, repeat the undo test there and set Mac
limits from those measurements. The Linux numbers alone cannot set them.
