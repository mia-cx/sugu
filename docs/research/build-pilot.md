# Can we measure whether agents build better software with Sugu?

**Method check for [#45](https://github.com/mia-cx/sugu/issues/45), December 31, 2026.** Yes, but not
with tasks like these. Haiku 5.5 built small and large programs in Sugu, Rust, TypeScript and
Python. The graders, the budget and the sandbox worked. The money ran out after 25 of 48
builds, and 22 of those met every requirement. That leaves too little room to rank languages.

**This is no evidence for or against a language.** The tasks are public, the builds that finished
are the short and cheap ones, and only one task was finished equally often in all four languages.

## What happened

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

## What to do differently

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

## How it was measured

At commit [`36276f4`](https://github.com/mia-cx/sugu/blob/36276f4/eval/compare.py), Sugu `1d89ef4`,
medium effort, at most 40 replies, 60,000 tokens and 20 minutes for a build and half of that for a
change. It cost $0.99, of which $0.20 went to builds that were cut off. GPT-6.3 Astra reviewed the
harness before the first run and the raw results after it. [One row for each run](build-pilot/runs.csv).
