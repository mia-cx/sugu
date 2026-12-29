# Results after stage 1

Measured on 2026-12-30 on heph (Linux amd64, 24 threads) with
[bench.py](../../bench/README.md): a program of 50,000 lines in 51 modules, Clang for
release builds, and Blood 0.0.26 on the same machine in the same run. Times are medians.

| | Limit | Sugu | Blood |
| --- | ---: | ---: | ---: |
| Check everything | 150 ms | 71 ms | 318 ms |
| Check after a one-line edit | 10 ms | 5.8 ms | 30 ms |
| Release build of everything | 2.5 s | 1.2 s | 2.4 s |
| Release build after a one-line edit | 360 ms | 350 ms | 329 ms |
| Compiler peak memory | 64 MB | 38 MB | 303 MB |
| Compiler size | 2 MB | 1.6 MB | 50.6 MB |
| Smallest release program | 32 KB | 12 KB | 103 KB |
| Its start time | 0.50 ms | 0.49 ms | 0.47 ms |
| Its private memory | 104 KB | 104 KB | 100 KB |
| Its resident memory | 1.7 MB | 1.4 MB | 1.6 MB |
| Speed: function calls | Blood | 8.1 ms | 8.1 ms |
| Speed: error diffusion | Blood | 7.8 ms | 8.2 ms |
| Speed: prime counting | Blood | 10.8 ms | 10.9 ms |
| 1,000 tests | Blood | 5.3 ms | 858 ms |
| 1,000 tests after a one-line edit | Blood | 5.2 ms | 317 ms |

- **Close calls.** The rebuild after an edit varied from 324 to 350 ms over the day, the
  start time from 0.43 to 0.49 ms, and private memory from 96 to 104 KB. Any of them can
  cross its limit on a busy machine.
- **Function calls** come from a later run, after functions got a fixed alignment. The run
  above still had 8.9 ms.
- **The compiler's memory** isn't compared like for like: Sugu's is for checking and
  emitting C, Blood's for a development build. Sugu's own largest C compiler process took
  104 MB.
- **Development builds** have no result, because Sugu's own code generator doesn't exist
  yet. Their limits stay open for stage 2.
- **Tests** run interpreted in Sugu and compiled in Blood, which explains most of the
  difference.
- **Apple silicon** isn't measured yet. The 64-byte alignment of functions, which costs up
  to 8% more code, has to prove itself there again.
