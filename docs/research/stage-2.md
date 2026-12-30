# Results near the end of stage 2

Measured on 2026-12-30 on heph (Linux amd64, 24 threads) with
[bench.py](../../bench/README.md) at 75964fd, once lists, text, results, options and maps
worked. The program has 50,000 lines in 51 modules. Clang makes the release builds, and
Blood 0.0.26 ran on the same machine in the same run. Times are medians.

**Every limit that can be measured is met.** Two can't be measured yet, because Sugu has no
code generator of its own.

| | Limit | Stage 1 | Now | Blood |
| --- | ---: | ---: | ---: | ---: |
| Check everything | 150 ms | 71 ms | 79 ms | 328 ms |
| Check after a one-line edit | 10 ms | 5.8 ms | 6.0 ms | 31 ms |
| Development build of everything | 200 ms | none | none | 917 ms |
| Development build after a one-line edit | 25 ms | none | none | 399 ms |
| Release build of everything | 2.5 s | 1.2 s | 1.1 s | 2.7 s |
| Release build after a one-line edit | 360 ms | 350 ms | 333 ms | 393 ms |
| Compiler peak memory | 64 MB | 38 MB | 42 MB | 306 MB |
| Compiler size | 2 MB | 1.6 MB | 1.5 MB | 50.6 MB |
| Smallest release program | 32 KB | 12 KB | 12 KB | 103 KB |
| Its start time | 0.50 ms | 0.49 ms | 0.41 ms | 0.47 ms |
| Its private memory | 104 KB | 104 KB | 100 KB | 100 KB |
| Its resident memory | 1.7 MB | 1.4 MB | 1.4 MB | 1.6 MB |
| Speed: function calls | Blood | 8.1 ms | 8.1 ms | 8.1 ms |
| Speed: error diffusion | Blood | 7.8 ms | 7.8 ms | 8.1 ms |
| Speed: prime counting | Blood | 10.8 ms | 10.9 ms | 10.9 ms |
| 1,000 tests | Blood | 5.3 ms | 5.4 ms | 869 ms |
| 1,000 tests after a one-line edit | Blood | 5.2 ms | 5.4 ms | 304 ms |

The test program holds only numbers and calls, so these rows show that the new types cost
old programs almost nothing. They don't show how fast a large program with lists and maps
builds.

## The promised program

[examples/undo.sg](../../examples/undo.sg) changes one pixel of an image tile at a time and
keeps the last eight changes. Its memory stays flat however many edits it makes:

| Edits | Native | As a script |
| ---: | ---: | ---: |
| 2,000 | 16 ms, 10.9 MB | 0.8 s, 53 MB |
| 20,000 | 102 ms, 11.5 MB | 6.4 s, 53 MB |
| 200,000 | 975 ms, 11.5 MB | not run |

## What is still open

- **Development builds.** Sugu's own code generator was to run alongside and be judged now.
  It hasn't been started. Until then, `sugu run` interprets and `sugu build` goes through C.
- **Tokens.** The tasks and the harness are ready on the real compiler. The model runs cost
  about one to two dollars and wait for Mia.
- **Maps** count 8.6 times slower than Rust's hash table
  ([#149](https://github.com/mia-cx/sugu/issues/149)).
- **Apple silicon** isn't measured yet.
