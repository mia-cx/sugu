# Does a shorter guide save agents money?

**Not on these jobs, with a cached prompt.** We cut the [guide for agents](../for-agents.md) from 2,307
to 1,691 tokens and gave both to Haiku 5.5 for ten small jobs, December 31, 2026. All 100 answers
ended correct and cost the same, $1.18 for a thousand. The shorter guide was cheaper in five jobs and
dearer in five. With it the compiler refused three first answers, and none with the shipped one. So
the shipped guide stays. Without a cache the shorter one would cost 5% less, $1.42 against $1.49.

A guide goes along with every request, but from the prompt cache it costs a tenth of new text. Haiku
writes 2,000 tokens for one of these jobs, 85% of them thinking, and each costs 50 times as much as
a cached token of the guide.

## What happened

Five runs for each job and guide, mixed, with the same compiler. Prices are estimates for 1,000
correct answers. They take the fixed part of the prompt as read from the cache: the instructions, the
guide and the interfaces that go along with it. Everything else counts as new. The first five jobs
change existing code, the others are new scripts.

| | Price, shipped | Price, shorter | Written, shipped | Written, shorter |
| --- | ---: | ---: | ---: | ---: |
| `rank-issues` | $0.29 | **$0.27** | 469 | 441 |
| `fix-undo` | **$0.54** | $0.57 | 720 | 789 |
| `report-errors` | $0.56 | **$0.54** | 989 | 964 |
| `test-times` | **$0.73** | $0.79 | 1,352 | 1,498 |
| `shift-markers` | $0.88 | **$0.82** | 1,621 | 1,519 |
| `collisions` | **$1.05** | $1.43 | 2,003 | 2,784 |
| `compact-log` | **$0.96** | $1.36 | 1,498 | 2,163 |
| `asset-size` | **$1.62** | $2.03 | 2,588 | 3,129 |
| `playlist` | $2.61 | **$2.24** | 4,440 | 3,771 |
| `translations` | $2.61 | **$1.72** | 4,675 | 3,017 |
| **All ten** | $1.18 | $1.18 | 2,036 | 2,007 |

The guides differ in their example and in several rules at once, so these are observations. They
don't show what caused what.

- **`translations` took a third less with the shorter guide.** Its example reads a file and splits
  each line at a separator, as this job does.
- **Two scripts used `input#line()` without the import.** The shorter guide no longer said to
  import each module you use. The third refusal was a loop without `&`. Each answer was right
  after one correction.
- **The spread is wide.** Within one job and guide, the longest of five runs is up to 1.8 times the
  shortest. We drew jobs and runs again 10,000 times. The middle 95% of the ratios, tokens written
  with the shorter guide to those with the shipped one, lie between 0.81 and 1.24.

## Where Sugu stands against Rust now

Another 40 runs, before the 100 above: the same four changes as in the [measurement
before](agent-tokens-2.md), five runs each, all correct.

| Average of four changes | Sugu | Rust | Ratio |
| --- | ---: | ---: | ---: |
| Tokens, with everything | 4,217 | 1,430 | 2.95 |
| Tokens, without the guide and the interfaces next to it | 1,774 | 1,430 | 1.24 |
| Written by the model | 898 | 644 | 1.39 |
| Price of 1,000 changes, fixed part cached | $0.55 | $0.38 | 1.43 |
| Price of 1,000 changes, no cache | $0.78 | $0.40 | 1.95 |

Haiku wrote similar amounts in both languages for `rank-issues` and `fix-undo`. The rest is
`report-errors`, 957 tokens against 663, and `test-times`, 1,488 against 814. In twelve further runs we
asked for summaries of the thinking. They show Haiku checking which form of `try ... else` is valid,
and how to choose between two words when `if` gives no value.

## Two more tests

Both rules were fixed before the runs too, and neither was met, so nothing changes. Each task counts
equally, however many runs it had. [One row for each of the 260 runs](guide-length/later-runs.csv),
for 25 cents.

**Low instead of medium effort.** The rule: cheaper over all tasks together in Sugu, with no more
answers refused or wrong. It is cheaper, but the compiler refused four scripts instead of two. At each
effort one more script of 25 failed at the end, because its command wasn't a plain `sugu` command. All
changes were right the first time. Rust gets cheaper by about as much, so Sugu stays at 1.4 times its price.

| Price per 1,000 correct answers, fixed part cached | Low | Medium |
| --- | ---: | ---: |
| Four changes in Sugu | $0.44 | $0.52 |
| The same in Rust | $0.32 | $0.37 |
| Five scripts in Sugu | $1.61 | $1.78 |

**One more example in the guide,** by GPT-6.3 Astra, of a `main` that turns a missing line and a
wrong number into its own errors. The rule: `report-errors`, which it was meant for, gets cheaper in
20 runs each, with the middle 95% of resampled ratios below 1, and all ten tasks together get no
dearer and have no more answers refused or wrong. The first half holds: 8% cheaper, with ratios from
0.85 to 0.98. The second doesn't: $1.20 instead of $1.18, and four answers refused instead of two.

## What the compiler refused

All 486 answers in Sugu that day, to changes and scripts with the compilers from `f0ff3c7` on, in 17
sets of runs. [One row for each refusal](guide-length/refusals.csv).

| Refused | Shipped guide, 276 answers | Drafts, 210 answers |
| --- | ---: | ---: |
| A loop over a call without `&`, as in `for line in text#lines(s)` | 1 | 9 |
| A module without its import | 1 | 4 |
| `match` as a value, as in `let text = match files#read(name) {` | 3 | 1 |
| A copy of an array | 0 | 4 |
| `_` as the name of a payload, as in `Err(_) =>` | 1 | 3 |
| Something else | 6 | 1 |

With the shipped guide the compiler refused 12 times, about once in 23 answers. The drafts were
refused 22 times, about once in ten. Most of those left out the rule or the example that the
answer then missed. So the shipped guide prevents most of these mistakes, and nothing stands out in
what is left except `match` as a value.

## How the test was kept fair

Claude Opus 5.6 wrote the shorter guide after reading the 40 runs above, so it knew four of the ten
jobs well. GPT-6.3 Astra reviewed it, and before that chose `shift-markers` with a hidden check. It
gave only a checksum until the guide was frozen. The rule was written down before the first
result: at least seven of ten jobs cheaper, cheaper overall, and no more answers refused or wrong.

One small model and small jobs. We paid 14 cents for the 140 runs, with the cache as it happened to
work. The twelve that showed the thinking are left out. The API adds 125 tokens to each request,
which are subtracted.

One script was right, but its command ended in `< log.txt`, although the job says that the input is
piped and no such file exists. We count it as correct. Taken literally, the shipped guide has 49 of
50 correct and the shorter one all 50, and the decision is the same.
[One row for each run](guide-length/runs.csv) has every count that the prices need, and what was
paid.

```sh
python3 eval/pilot.py --arms sugu-guide,sugu-compact --tasks rank-issues,test-times,report-errors,fix-undo,shift-markers
python3 eval/scripts.py --version 4352d4b --guides sugu-guide=docs/for-agents.md,sugu-compact=eval/reference/compact.md
python3 eval/guides.py sugu-guide sugu-compact RESULTS...
```
