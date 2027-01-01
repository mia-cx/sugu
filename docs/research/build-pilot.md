# Can we measure whether agents build better software with Sugu?

**Method check for [#45](https://github.com/mia-cx/sugu/issues/45), January 1, 2027.** Yes, and in the
fourth round, with all 24 public tasks, a complete program cost Haiku 5.5 **1.6 times as much in Sugu as
in Rust**. With other tasks of the same kind it could be anything from 1.3 to 2.0 times. Four rounds in
Sugu, Rust, TypeScript and Python cost $11.38 at list price, plus an interrupted run.

- **[Round one](#round-one)** built small and large programs from nothing. The money ran out in the
  middle, unevenly, and 22 of the 25 finished builds were complete.
- **[Round two](#round-two)** ran one task in all four languages before the next. A large change and a
  large repair were solved in every language, and nothing that worked before was broken.
- **[Round three](#round-three)** ran nine tasks twice. Sugu's agents never handed in a wrong program.
  In six sessions they used up their tokens before they had written one.
- **[Round four](#round-four)** ran all 24 tasks twice. One of them was impossible with Sugu's
  line-only input. Most of the extra spending came before the first edit.
- **[Round five](round-five.md)** has its own page. On 33 tasks, Sugu cost 1.7 times as much as Rust.
- **[The programs themselves](#speed-memory-and-compile-time)** were measured as well. After an edit,
  `sugu run` answers in 6 ms, and Rust needs 91 ms. Finished programs are about as fast as Rust's
  on small inputs, and slower on a large one.

**This is no evidence that agents build better software in one language.** The tasks are public and
few. The rounds did show [what gets in the way of agents who don't know Sugu](#what-gets-in-the-way).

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

## Round three

Nine tasks, one for each kind and size, ran twice in each language, as
[planned](../eval-plan.md#what-to-spend-next). That makes 144 sessions, and all of them finished.

| | Sugu | Rust | TypeScript | Python |
| --- | ---: | ---: | ---: | ---: |
| First attempts that meet every requirement, of 18 | 14 | 16 | 15 | 15 |
| Still complete after the later change, too | 14 | 15 | 15 | 15 |
| Cents for each complete first attempt, failures included | 3.00 | 2.14 | 2.19 | 2.04 |
| Cents for a later change | 2.16 | 1.06 | 1.31 | 1.36 |

No case that worked before a change failed after it.

**What the rules decide: more public tasks first.** We wrote [the rules](../../eval/forecast.py) before
the run. A blind run of 72 tasks should tell the ratio of 1.40 to within a factor of 1.15, so between
1.22 and 1.61. In the simulation it lands between 1.21 and 1.64, which just misses that. Without task 008,
or without 017, it would pass. So the answer still hangs on single tasks.

### What fell short

20 of the 144 sessions ended with an incomplete program. 16 of them had used up their 60,000 tokens.

| Task | Language | What happened |
| --- | --- | --- |
| `008-print-room`, from nothing | Sugu four times, Python three times, TypeScript once | Out of tokens with no program, or an empty file |
| `017-foil-dies`, a change | Sugu twice | Out of tokens, the old program unchanged. The next agent then did both changes |
| `016-chord-wrap`, a change | Rust twice, TypeScript twice | Out of tokens, the old program unchanged |
| | TypeScript twice, Python twice | One or two spaces too few around a chord in a pause |
| `018-tag-field`, a repair | Rust twice | Accents and joined characters counted wrongly |

### Two long replies

In 11 of Sugu's 36 sessions, two or more replies had over 10,000 tokens each. In the 108 sessions of the
other languages that never happened: 44 had one such reply and 64 had none. All six incomplete Sugu
sessions had at least two.

We can see the commands between replies, but not how agents spent those tokens. So this is a pattern
without a known cause. Between the long replies, the agents mostly read the reference. They looked up JSON
with mixed types, arrays inside arrays, `replace`, and how to check a program of several files. Our guide
didn't say that last one. It does since [#340](https://github.com/mia-cx/sugu/pull/340).

Where Sugu and Rust were both complete, a first attempt cost 1.25 times as much in Sugu (12 pairs), and
a later change 2.12 times (14 pairs). A later change starts with a fresh agent that has to get to know
Sugu again.

### What we would change in the setup

- The later change says that the folder holds a program. After five of the runs of `008` it held none.
- In TypeScript, 9 commands started `npx`, which waits for a network until its 60 seconds are over. That
  costs an agent time, but no tokens. Another 3 were long checks.
- **Memory.** A first try broke off after six of the 18 blocks, because an agent's own Python script used up
  the machine's memory. Now a command gets 2 GB. GPT-6.3 Astra decided to start all blocks again without
  having seen a score. The [six blocks and one language of the seventh](build-pilot/runs-3-interrupted.csv)
  aren't part of any number here. They cost $0.81. Our request counter shows another 64 requests, tests of
  the setup included, that we have no price for.

## Round four

All 24 public tasks ran twice in each language, as [planned](../eval-plan.md#round-four). That makes 384
sessions, and 15 more for an experiment. All of them finished without an interruption.

| | Sugu | Rust | TypeScript | Python |
| --- | ---: | ---: | ---: | ---: |
| First attempts that meet every requirement, of 48 | 40 | 45 | 46 | 46 |
| Complete after the later change, of 48 | 40 | 44 | 47 | 45 |
| Cents for each complete first attempt, failures included | 3.00 | 1.90 | 1.76 | 1.61 |
| Cents for a later change | 2.28 | 1.47 | 1.52 | 1.56 |

One case that worked before a change failed after it, in Sugu, out of 1,018. In Rust, TypeScript and
Python it was none of 1,186, 1,170 and 1,186.

**What the rules decide: more public tasks first,** by a hair. Two forecasts must agree before we open the
blind set.

| | Sugu's cost divided by Rust's | Range for other public tasks | Range for 72 tasks | Needed |
| --- | ---: | ---: | ---: | ---: |
| Every kind and size counts the same | 1.586 | 1.35 to 1.90 | 1.400 to 1.801 | 1.379 to 1.823 |
| All tasks in one pool | 1.580 | 1.30 to 1.98 | 1.382 to 1.8173 | 1.374 to 1.8166 |

The first says run, whichever task is left out. The second misses by 0.0006, and passes without any one of
five tasks. Such a small miss isn't a solid finding either way. We keep the rule as it was written.

**Telling agents to look things up first didn't help here.** On 15 tasks a second Sugu agent was told "Check unfamiliar
syntax and library calls before planning your solution." Both groups completed 12, and a complete program cost
15% more with the sentence.

### Which programs fell short

| Task | Language | What happened |
| --- | --- | --- |
| `002-seed-tags`, from nothing | Sugu twice | [Impossible in Sugu](#what-gets-in-the-way) |
| `008-print-room`, from nothing | Sugu twice, TypeScript once | Out of tokens with no program |
| `020-scarf-window`, from nothing | Sugu once, Python once | Out of tokens. Sugu's program was right, but in the wrong folder |
| `014-night-market`, from nothing | Rust once | Handed in with a mistake |
| `016-chord-wrap`, a change | Rust twice, TypeScript once, Python once | Out of tokens, the old program unchanged |
| `022-seating-merge`, a change | Sugu twice | Out of tokens, the old program unchanged |
| `018-tag-field`, a repair | Sugu once | Out of tokens, the old program unchanged |

An incomplete program mostly stayed incomplete after the later change. `018` also lost two later changes
in Rust and one in Python.

### What gets in the way

GPT-6.3 Astra and Claude Opus 5.6 each made a list of causes before reading the other's. The first three
stood on both.

1. **The time before the first edit.** A first attempt in Sugu writes 33,500 tokens, in Rust 26,600. The
   commands, code included, are only about 550 of those 6,950. Up to and including the reply that first
   changes a source file, it's 27,800 against 22,200. The round doesn't record what they thought about. In 11 of Sugu's 16 incomplete sessions, no source file was
   ever changed.
2. **Input couldn't be read exactly.** `input#line()` was the only way, and it drops `\r` before `\n`. `002`
   needs that `\r`. [#343](https://github.com/mia-cx/sugu/pull/343) adds `input#all()`. With only the input
   loop replaced, all three saved first attempts pass every case. The scores above stay as they were.
3. **`sugu check main.sg` was refused** when the program had several files. 32 of 96 sessions ran into that.
   Since [#343](https://github.com/mia-cx/sugu/pull/343) it works.
4. **A borrowed value needed its `&` again** each time it was passed on. Of 47 first drafts that we could check on
   their own, 20 didn't compile, and in 14 a mark for ownership was missing. In 37 errors about a missing `&`
   or `&mut` whose source we could restore, 34 were about a parameter that was borrowed already. Rust takes it as it is.
5. **Rows of mixed types in JSON** have to be taken apart by position, in `015` and `024`.

### What the thinking is about

The rounds don't show what agents think. So afterwards we ran eight expensive tasks once more in Sugu
and in Rust, with the summaries of the model's thinking turned on. This was to find causes. It is no comparison
of languages, and its programs weren't graded. Together with one try-out it cost $0.48.

| Task | Tokens written, Sugu | Rust | Paragraphs about writing code, Sugu | Rust | About the language, Sugu | Rust |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `002-seed-tags` | 36,040 | 24,163 | 35 | 25 | 23 | 4 |
| `005-listening-booth` | 54,961 | 27,014 | 94 | 24 | 10 | 3 |
| `008-print-room` | 60,000, all | 60,000, all | 90 | 42 | 18 | 9 |
| `014-night-market` | 44,274 | 23,603 | 70 | 30 | 22 | 4 |
| `015-tote-origin` | 28,804 | 18,942 | 32 | 11 | 11 | 2 |
| `016-chord-wrap` | 55,713 | 60,000, all | 23 | 19 | 17 | 6 |
| `022-seating-merge` | 60,000, all | 60,000, all | 87 | 50 | 22 | 6 |
| `023-wash-bays` | 44,174 | 17,976 | 66 | 0 | 22 | 5 |

The paragraphs were sorted by search words, so the counts are rough.

- **Agents write the program in their heads first,** in both languages, and go over it again before anything is in a
  file. In Sugu they do more of that.
- **They stop more often to ask how Sugu works.** They wonder whether a `&` has to be repeated, whether an array inside
  an array can be changed in place, and how to read and write JSON of mixed types.
- **In `008` the Sugu agent also** worked around 32-bit whole numbers and planned its own priority queue.
- `008` and `022` used up all tokens in Rust as well this time. In the round itself, Rust completed both of
  them twice. So one session says little.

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

1. **Pass a borrowed parameter on without repeating `&`.** [#346](https://github.com/mia-cx/sugu/pull/346) does that
   for reading. Anything that can change a value keeps its `&mut`.
   On nine new tasks, [that and two other changes](version-run.md) left the price about the same.
2. **Look for what else makes agents think longer in Sugu.** A fix counts once it helps in programs outside
   these 24 tasks, because we have studied these.
3. **More public tasks,** written before anyone runs them.

The blind set and larger models wait until then.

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

**Round three** ran at commit [`9664ee4`](https://github.com/mia-cx/sugu/blob/9664ee4/eval/compare.py) with
Sugu `0c0b929`. A session had 40 replies, 60,000 tokens and 20 minutes, with no separate limit for a
single reply. It cost $2.46. The setup probe used 125 more input tokens than the counter predicted. Claude Opus 5.6 built the harness. GPT-6.3 Astra reviewed it before
the run. Afterwards it graded all 144 programs again and got the same result for each of 4,496 cases,
and it matched every request with the journal of costs.
[One row for each session](build-pilot/runs-3.csv).

**Round four** ran at commit [`75b1eac`](https://github.com/mia-cx/sugu/blob/75b1eac/eval/compare.py) with
Sugu `560dec1`, and the same limits as round three. It cost $7.33 with the experiment and the setup probe.
Mia asked for the scores during the run, so Claude Opus 5.6 read them from a copy from the 15th of 48 blocks on.
Nothing about the tasks, the rules or the run changed after that. Astra didn't see them until the end. Astra
then graded all 399 programs again and got the same result for each of 12,380 cases, matched every request with
the journal of costs, and wrote the two forecasts a second time with the same outcome.
[One row for each session](build-pilot/runs-4.csv), and
[one for each session with visible thinking](build-pilot/thinking-4.csv).
