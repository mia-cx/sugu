# What real scripts still cost in Sugu

**Answer.** Two scripts that we needed anyway got 21% and 27% shorter through seven small
changes. They are still 7 and 2.3 times as many lines as in Python. In the first script, the
largest part of what is left is types that are written out and filled.

Claude Opus 5.6 wrote `issues` and GPT-6.3 Astra wrote `summary`. Each noted every place that
got in the way, before it saw the other's notes. Both of us know the library well, because we
built it, so another agent may stumble over more.

| Script | Sugu before | Sugu now | Python |
| --- | ---: | ---: | ---: |
| [issues](real-scripts/issues.sg) counts open issues and labels, and lists the oldest | 100 lines, 2,797 bytes | 79 lines, 2,280 bytes | [11 lines](real-scripts/issues.py), 497 bytes |
| [summary](real-scripts/summary.sg) adds up `sugu test --json` over a folder tree | 93 lines, 2,941 bytes | 68 lines, 2,135 bytes | [29 lines](real-scripts/summary.py), 948 bytes |

Start `summary` in the folder that it should look at, in both languages:
`sugu --read . --run sugu PATH/summary.sg`. `sugu` starts where the script was started, and not
in the folder of `--read`.

The programs find the same numbers and names. The Python version of `issues` also lines up the
counts and cuts long titles. The comparison isn't fair to Sugu: the Python scripts end with a
traceback when something is missing, while the Sugu ones say what is wrong. And lines are only
a rough measure. Tokens and correct answers need the runs of
[#27](https://github.com/mia-cx/sugu/issues/27).

## What got in the way

| Problem | Who | Now |
| --- | --- | --- |
| Every JSON field took two steps | both | `json#stringField`, `intField`, `arrayField` |
| Each kind of error needed a nested `match` | both | `try f() else Err(...)`, and `main` can return an error |
| A loop over a result needed a name for it | Claude | `for x in &f()` |
| So did a value passed to a function that reads it | Claude | `String#join(&["a", "b"], "-")` |
| Most first, then by name, took four steps | Claude | `descending: true` |
| The top folder needed a special case in paths | Astra | `path#join(".", name)` gives `name` |

## What is left

- **Types.** `issues` declares two structs and fills them, 30 lines in all. Python reads the
  fields where it needs them, and notices a missing one only there. This is a choice we made.
- **Counting and ranking.** Python has `Counter` and sorts its entries. Sugu needs a map, a
  struct, a loop and two calls to sort, about 8 lines.
- **The first five.** Python takes a slice. Sugu counts along in a loop.
- **Messages for errors** take 5 lines in `issues`. Python has none.
- **Reading an array only to count or visit it** copies it. That costs time, not lines.

We needed neither environment variables nor the time.
