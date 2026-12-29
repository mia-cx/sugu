# Raw results

2026-12-29, AMD Ryzen 9 7950X shared with other work, Rust 1.97.0, release build. The load is the machine's 1, 5 and 15 minute average.

## `module-interface verify`

51 programs, 18 accepted, 33 rejected: files, whole program and expectations agree

| Fact removed | Wrongly accepted | Wrongly rejected | Other error |
| --- | ---: | ---: | ---: |
| parameter names | 0 | 3 | 0 |
| parameter order | 1 | 5 | 3 |
| `&` and `&mut` | 1 | 5 | 5 |
| parameter types | 5 | 0 | 0 |
| which parameters have defaults | 0 | 2 | 0 |
| result type | 2 | 1 | 0 |
| `needs` on functions | 2 | 0 | 0 |
| `needs` on callback types | 0 | 1 | 0 |
| `move` on types | 4 | 0 | 0 |
| `opaque` on types | 1 | 0 | 2 |
| public fields | 0 | 4 | 0 |
1000 random edits {"changed parameter type": 138, "comment": 116, "default value": 104, "doc comment": 98, "new exported function": 106, "new parameter with a default": 94, "new permission": 94, "new private function": 110, "private body": 138}: 321 left errors, 0 disagreed with a full check

Control: with dependency tracking switched off, 84 of 1000 random edits disagreed with a full check (an earlier run, before the import graph was made less regular).

## `python3 bench.py 9`

load before: 2.9 4.4 5.2, 24 threads, 9 runs, median (range)

| Full check | ms | peak MB |
| --- | ---: | ---: |
| 1 thread(s) | 94.0 (86.9–104.2) | 29 |
| 8 thread(s) | 40.0 (36.5–45.2) | 30 |
| nothing changed | 10.5 (10.0–12.0) | 6 |

Edits to m003, imported by 99 modules

| Edit | rechecked by item | ms | errors | rechecked by module | ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| private body | 1 | 13.0 (11.1–13.9) | 0 | 1 | 11.9 (10.1–13.2) |
| comment | 0 | 12.1 (10.7–14.0) | 0 | 0 | 11.7 (9.8–14.4) |
| new private function | 1 | 13.0 (11.6–13.7) | 0 | 1 | 12.8 (11.8–13.7) |
| doc comment | 1 | 12.3 (10.9–13.9) | 0 | 1 | 12.1 (10.0–15.7) |
| new exported function | 1 | 11.7 (10.5–14.4) | 0 | 100 | 24.0 (21.9–25.6) |
| default value | 1 | 14.3 (13.2–16.4) | 0 | 1 | 12.4 (10.0–14.5) |
| new parameter with a default | 26 | 14.4 (12.8–15.4) | 0 | 100 | 22.4 (21.9–24.6) |
| changed parameter type | 26 | 14.3 (13.6–15.6) | 26 | 100 | 22.0 (20.8–23.2) |
| new permission | 26 | 17.5 (13.7–20.5) | 25 | 100 | 23.0 (21.4–26.2) |

Edits to m250, imported by 3 modules

| Edit | rechecked by item | ms | errors | rechecked by module | ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| private body | 1 | 12.3 (11.9–13.1) | 0 | 1 | 12.1 (11.3–14.3) |
| comment | 0 | 11.7 (10.6–13.3) | 0 | 0 | 11.6 (10.9–12.1) |
| new private function | 1 | 11.5 (10.6–13.6) | 0 | 1 | 10.7 (9.2–12.6) |
| doc comment | 1 | 11.1 (10.1–14.4) | 0 | 1 | 11.1 (10.1–14.5) |
| new exported function | 1 | 12.1 (10.8–13.6) | 0 | 4 | 11.5 (10.2–12.8) |
| default value | 1 | 10.6 (10.1–11.1) | 0 | 1 | 10.1 (9.9–11.2) |
| new parameter with a default | 1 | 11.2 (11.0–11.8) | 0 | 4 | 11.7 (9.9–12.5) |
| changed parameter type | 1 | 10.9 (9.8–12.6) | 1 | 4 | 11.0 (10.4–11.7) |
| new permission | 1 | 10.7 (10.1–12.0) | 0 | 4 | 11.2 (9.5–12.9) |

load after: 2.9 4.3 5.2

Milliseconds inside the process, last run: read and hash, parse and publish, choose, check, save.

- phases of the last run: [7.4, 35.7, 0.6, 25.9, 10.8], 57108 lines
- phases of the last run: [4.5, 8.4, 0.6, 6.3, 9.9], 57108 lines
- private body last run by item: [7.3, 0.2, 1.2, 0.1, 1.8]
- comment last run by item: [7.8, 0.2, 1.4, 0.0, 1.9]
- new private function last run by item: [7.3, 0.3, 1.2, 0.1, 2.2]
- doc comment last run by item: [7.0, 0.2, 1.1, 0.1, 1.7]
- new exported function last run by item: [6.4, 0.2, 0.9, 0.1, 1.4]
- default value last run by item: [7.5, 0.3, 1.7, 0.2, 2.5]
- new parameter with a default last run by item: [6.9, 0.2, 1.0, 2.4, 1.4]
- changed parameter type last run by item: [7.3, 0.3, 1.2, 2.9, 1.6]
- new permission last run by item: [6.7, 0.2, 0.8, 2.7, 1.6]
- private body last run by item: [7.0, 0.2, 1.1, 0.2, 1.6]
- comment last run by item: [6.9, 0.2, 1.1, 0.0, 1.4]
- new private function last run by item: [6.4, 0.2, 1.1, 0.2, 1.6]
- doc comment last run by item: [6.6, 0.2, 0.9, 0.1, 1.5]
- new exported function last run by item: [6.8, 0.3, 1.2, 0.2, 1.9]
- default value last run by item: [6.3, 0.2, 0.9, 0.1, 1.5]
- new parameter with a default last run by item: [6.5, 0.3, 0.9, 0.2, 1.5]
- changed parameter type last run by item: [6.5, 0.2, 1.0, 0.2, 1.5]
- new permission last run by item: [6.3, 0.2, 0.7, 0.1, 1.4]

## `tokens.py`

### o200k_base

| Module | Source | Interface | Share | Without docs |
| --- | ---: | ---: | ---: | ---: |
| `pixels` | 1085 | 372 | 34% | 173 |
| `palette` | 824 | 188 | 23% | 106 |
| `dither` | 1123 | 224 | 20% | 92 |
| `history` | 788 | 277 | 35% | 131 |
| `palette_files` | 916 | 210 | 23% | 110 |
| **All five** | 4736 | 1271 | 27% | 612 |

Source without any comments: 4038. Interface without docs is 15% of it.

| Removed | Tokens saved | Share of interface |
| --- | ---: | ---: |
| doc comments | 659 | 52% |
| documented examples | 83 | 7% |
| `needs` clauses | 16 | 1% |
| default values, leaving `= _` | 17 | 1% |
| `import` lines | 28 | 2% |
| parameter names | 111 | 9% |

### Gemma 4

| Module | Source | Interface | Share | Without docs |
| --- | ---: | ---: | ---: | ---: |
| `pixels` | 1267 | 419 | 33% | 196 |
| `palette` | 940 | 199 | 21% | 112 |
| `dither` | 1249 | 243 | 19% | 98 |
| `history` | 903 | 309 | 34% | 144 |
| `palette_files` | 1045 | 228 | 22% | 122 |
| **All five** | 5404 | 1398 | 26% | 672 |

Source without any comments: 4615. Interface without docs is 15% of it.

| Removed | Tokens saved | Share of interface |
| --- | ---: | ---: |
| doc comments | 726 | 52% |
| documented examples | 103 | 7% |
| `needs` clauses | 20 | 1% |
| default values, leaving `= _` | 22 | 2% |
| `import` lines | 28 | 2% |
| parameter names | 126 | 9% |
