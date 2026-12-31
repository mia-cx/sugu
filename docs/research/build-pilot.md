# Can we measure whether agents build better software with Sugu?

**Method check for [#45](https://github.com/mia-cx/sugu/issues/45), December 31, 2026.** Yes, for what
a change costs and what it breaks. Not yet for how complete the result is: Haiku 5.5 solves nearly
everything we gave it. Two rounds in Sugu, Rust, TypeScript and Python cost $1.59.

- **[Round one](#round-one)** built small and large programs from nothing. The money ran out in the
  middle, unevenly, and 22 of the 25 finished builds were complete.
- **[Round two](#round-two)** ran one task in all four languages before the next. A large change and a
  large repair were solved in every language, and nothing that worked before was broken.
- **[The programs themselves](#speed-memory-and-compile-time)** were measured as well. After an edit,
  `sugu run` answers in 6 ms, and Rust needs 91 ms. Finished programs are about as fast as Rust's
  on small inputs, and slower on a large one.

**This is no evidence that agents build better software in one language.** The tasks are public, and
round two has one run for each task and language. It did give a
[lead for Sugu's library](#a-lead-for-sugus-library).

## Round one

An agent got a brief that names no language, an empty folder, a shell without network and the
same budget in every language. Hidden cases judged the result. Then a fresh agent made a later
change to it. The six tasks were drawn from the eight [practice tasks](../../eval/practice/README.md)
that start from nothing.

| | Builds | Later changes |
| --- | ---: | ---: |
| Finished | 25 | 25 |
| Every requirement met | 22 | 20 |
| Used up their tokens | 1 | 6 |
| Stopped when the dollar was spent | 23 | |

The three builds that fell short:

- **`007-bolt-credit` in Sugu scored 0, because its file had the wrong name.** Our guide said "Save as
  `app.sg`" and the task said `main.sg`. The agent followed the guide. Its program passes every
  case under the right name, and so does its change. The recorded score stays 0. The guide says
  `main.sg` now.
- **`008-print-room` in Sugu** used a method that is too slow for a long day, and was stopped in three
  cases. Another agent's Sugu program finishes the first of them in 1.0 second instead of 31.
- **`008-print-room` in Python** got one case wrong.

### What we changed after it

- **Change and repair existing code.** Small new programs are too easy to tell languages apart by
  what they complete. Later changes were a little harder: 20 of the 22 complete programs stayed
  complete, and none of the 3 others became so. One of those had made its whole change and still
  failed the three slow cases from before.
- **Finish one task in all languages before starting the next.** The runs were shuffled, so the
  money ran out unevenly.
- **One submission is enough.** Agents were told to read the brief again and submit a second time.
  In 24 pairs that changed no program, only test files, and cost 4.7 cents.
- **Give a change the whole budget.** It had half, and six of 25 used it up.
- **Count progress and damage separately.** Two changes never touched the program and still scored
  63%, because the old behaviour kept passing.
- **Don't price a full run from this.** A finished build cost 2.1 cents and a change 1.1 cents on
  average. Longer runs were cut off, so we don't know what the full set would cost.

## Round two

One new program from round one as a bridge, and a large change and a large repair, drawn with a
fixed seed. The starting code existed only in Python. A fresh Claude Opus 5.6 that hadn't worked on
Sugu wrote it in the other three languages, without seeing the cases. Every version failed exactly
the cases it should.

| First answer, then after the later change | Sugu | Rust | TypeScript | Python |
| --- | ---: | ---: | ---: | ---: |
| `017-foil-dies`, a change | 100%, 100% | 100%, 100% | 100%, 100% | 100%, 100% |
| `018-tag-field`, a repair | 100%, 100% | 100%, 71% | 100%, 100% | 100%, 100% |
| `008-print-room`, a new program | 81%, 86% | 100%, 100% | 100%, 100% | 81%, 76% |
| Cents for all of it | 17.6 | 17.1 | 13.6 | 11.8 |

- **Changes and repairs:** all 8 complete, with all 36 missing requirements met.
- **Later changes:** 17 of 20 new requirements met. Of 10 complete programs, 9 stayed complete.
- **Nothing broke.** All 620 checks of behaviour that worked before still passed. They are repeated
  checks on three tasks, not 620 independent observations.

What fell short:

- **`018` in Rust, later change.** The agent spent its tokens on a Cargo project in `/tmp`, which is empty
  again for each command, and never touched the program. The prompt now says what is kept, and how
  Rust gets its JSON library without Cargo. The score stays.
- **`008` in Python** keeps the planned end of a job after a jam. It did the same in round one.
- **`008` in Sugu** was stopped in the three large cases.

### A lead for Sugu's library

Six programs for `008`, over both rounds, keep the waiting jobs in a heap or an ordered set, and all
of them are fast enough. Rust and Python have one in their library. TypeScript has none, and both of
its agents wrote one. In Sugu, one of three agents wrote a heap and passed. The other two walk through
every waiting job for each free printer, and were stopped.

That doesn't isolate the cause, because TypeScript managed without library support. GPT-6.3 Astra then
tried a heap as an ordinary module in a real script, which spreads our test groups over four CI
runners. A plain search was as fast there and a third of the length. So the library gets no priority
queue until a real program picks from thousands of items again and again
([#307](https://github.com/mia-cx/sugu/issues/307)).

## Speed, memory and compile time

These programs are correct and exist already, so measuring them cost nothing. Four tasks have a
complete program in every language. All ran on one core of an AMD Ryzen 9 7950X, in the same
sandbox, with the same inputs, and every output was checked. Each number is a geometric mean over
the four tasks. Behind it is the median of seven runs, or five for building, after one to warm up.

| Running, with the start of the program | Smallest input | Largest input | Memory, largest |
| --- | ---: | ---: | ---: |
| `sugu run`, for development | 6 ms | 17 ms | 10 MiB |
| Sugu, native | 1 ms | 2 ms | 3 MiB |
| Rust, optimized | 1 ms | 2 ms | 5 MiB |
| TypeScript on Node | 61 ms | 81 ms | 87 MiB |
| Python | 15 ms | 27 ms | 16 MiB |

| From an edit to the answer on the smallest input | |
| --- | ---: |
| `sugu run` | 6 ms |
| `rustc`, not optimized but incremental, then running it | 91 ms |

| From a clean start | |
| --- | ---: |
| `sugu run`, with its first answer | 5 ms |
| `rustc`, not optimized, building only | 177 ms |
| `rustc -O`, building only | 838 ms |
| `sugu build`, building only | 1,590 ms |
| `tsc`, checking only | 885 ms |

- **After an edit, the answer is there about 16 times sooner than with Rust.** The edit adds a function to the
  main file, and both languages reuse what they can. Node and Python need no build at all, so there the
  first table has the time.
- **Native Sugu is about as fast as Rust on small inputs.** On the one large input among these tasks,
  2.4 MB of JSON in `015-tote-origin`, Sugu takes 67 ms and Rust 40 ms.
- **`sugu run` is slow on that input.** It takes 349 ms, and Python 107 ms. In the other three tasks it
  takes about 10 ms or less. Three changes made later that day
  ([#313](https://github.com/mia-cx/sugu/pull/313), [#314](https://github.com/mia-cx/sugu/pull/314),
  [#315](https://github.com/mia-cx/sugu/pull/315)) brought it to about 210 ms.
- **`sugu build` takes twice as long as `rustc -O`,** because it hands C to a C compiler. That only matters
  for a release.

`008-print-room` has a large input too, but no complete Python program.
`python3 eval/measure.py FILE...` repeats this. [Every median](build-pilot/speed.csv).

## What comes next

1. **Write down the assumptions for a full run:** the mix of tasks, how precise it must be, and what
   it may cost. Neither round measured how much tasks differ from one another, so there is no honest
   price yet.
2. **Compare what a complete result and a later change cost.** With this model, completeness won't
   separate the languages.

The blind set stays closed until then.

## How it was measured

**Round one** ran at commit [`36276f4`](https://github.com/mia-cx/sugu/blob/36276f4/eval/compare.py), Sugu `1d89ef4`,
medium effort, at most 40 replies, 60,000 tokens and 20 minutes for a build and half of that for a
change. It cost $0.99, of which $0.20 went to builds that were cut off. GPT-6.3 Astra reviewed the
harness before the first run and the raw results after it. [One row for each run](build-pilot/runs.csv).

**Round two** ran at commit [`ce013d6`](https://github.com/mia-cx/sugu/blob/ce013d6/eval/compare.py) with
Sugu `7fda342`. A session had 40 replies, 60,000 tokens and 20 minutes, also for the later change, and
handed in once. It cost $0.60. In both rounds a single reply could have at most 16,000 tokens, which cut off every
Sugu build of `008` twice. Now only the budget for the whole session counts.
[One row for each session](build-pilot/runs-2.csv).
