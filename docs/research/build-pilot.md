# Can we measure whether agents build better software with Sugu?

**Method check for [#45](https://github.com/mia-cx/sugu/issues/45), December 31, 2026.** Yes, for what
a change costs and what it breaks. Not yet for how complete the result is: Haiku 5.5 solves nearly
everything we gave it. Two rounds in Sugu, Rust, TypeScript and Python cost $1.59.

- **[Round one](#round-one)** built small and large programs from nothing. The money ran out in the
  middle, unevenly, and 22 of the 25 finished builds were complete.
- **[Round two](#round-two)** ran one task in all four languages before the next. A large change and a
  large repair were solved in every language, and nothing that worked before was broken.

**This is no evidence for or against a language.** The tasks are public, and round two has one run for
each task and language. It did give one lead: Sugu may need a
[priority queue](#a-lead-for-sugus-library).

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

That doesn't isolate the cause, because TypeScript managed without library support. The next step is
a priority queue as an ordinary module in a real script, before anyone designs an interface for it.

## What comes next

1. **Measure speed, memory and compile time** on the programs we already have, without paying again.
2. **Write down the assumptions for a full run:** the mix of tasks, how precise it must be, and what
   it may cost. Neither round measured how much tasks differ from one another, so there is no honest
   price yet.
3. **Compare what a complete result and a later change cost.** With this model, completeness won't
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
