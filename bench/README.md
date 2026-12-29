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
- Each speed program prints an answer that was worked out separately. A wrong
  answer stops the benchmark.
- Sugu checks and builds use a private cache. A full check or build starts
  with that cache empty. Before timing an edit, the benchmark also measures
  a check or build with no changes. Release builds use Clang when available.
- It doesn't run in CI, where timings vary too much.
