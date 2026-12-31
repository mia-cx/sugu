# Does a shorter guide save agents money?

**No.** We cut the [guide for agents](../for-agents.md) from 2,307 to 1,691 tokens and gave both to
Haiku 5.5 for ten small jobs, December 31, 2026. All 100 answers ended correct and cost the same,
$1.18 for a thousand. The shorter guide was cheaper in five jobs and dearer in five. With it the
compiler refused three first answers, and none with the shipped one. So the shipped guide stays.

A guide goes along with every request, but from the prompt cache it costs a tenth of new text. Haiku
writes 2,000 tokens for one of these jobs, 85% of them thinking, and each costs 50 times as much as
a token of the guide.

## What happened

Five runs for each job and guide, mixed, with the same compiler. Prices are for 1,000 correct
answers, with the guide read from the cache and everything else as new. The first five jobs change
existing code, the others are new scripts.

| | Price, shipped | Price, shorter | Written, shipped | Written, shorter |
| --- | ---: | ---: | ---: | ---: |
| `rank-issues` | $0.28 | **$0.27** | 469 | 441 |
| `fix-undo` | **$0.54** | $0.57 | 720 | 789 |
| `report-errors` | $0.56 | **$0.54** | 989 | 964 |
| `test-times` | **$0.73** | $0.79 | 1,352 | 1,498 |
| `shift-markers` | $0.88 | **$0.82** | 1,621 | 1,519 |
| `collisions` | **$1.05** | $1.43 | 2,003 | 2,784 |
| `compact-log` | **$0.96** | $1.36 | 1,498 | 2,163 |
| `asset-size` | **$1.62** | $2.02 | 2,588 | 3,129 |
| `playlist` | $2.61 | **$2.24** | 4,440 | 3,771 |
| `translations` | $2.61 | **$1.72** | 4,675 | 3,017 |
| **All ten** | $1.18 | $1.18 | 2,036 | 2,007 |

- **An example helps where the job looks like it.** The shorter guide opens with a program that
  reads a file and splits each line at a separator. `translations` does the same, and took a
  third less.
- **A rule that is cut comes back as a mistake.** It no longer said to import each module you use.
  Two scripts then used `input#line()` without the import. The third refusal was a loop
  without `&`. Each was right after one correction.
- **The spread is wide.** Five runs of one job differ by up to 1.8 times. Drawing jobs and runs
  again 10,000 times, the shorter guide writes between 0.81 and 1.24 times as much.

## Where Sugu stands against Rust now

The same four changes as in the [measurement before](agent-tokens-2.md), five runs each, all 40 correct.

| Average of four changes | Sugu | Rust | Ratio |
| --- | ---: | ---: | ---: |
| Tokens, with the guide | 4,217 | 1,430 | 2.9 |
| Tokens, without the guide | 1,774 | 1,430 | 1.2 |
| Written by the model | 898 | 644 | 1.4 |
| Price of 1,000 changes | $0.56 | $0.40 | 1.4 |

`rank-issues` and `fix-undo` are level with Rust. The rest is `report-errors`, 957 tokens written against 662,
and `test-times`, 1,488 against 813. Summaries of the thinking show Haiku checking which form of
`try ... else` is valid, and how to choose between two words when `if` gives no value.

## How the test was kept fair

Claude Opus 5.6 wrote the shorter guide after reading the 40 runs above, so it knew four of the ten
jobs well. GPT-6.3 Astra reviewed it, and before that chose `shift-markers` with a hidden check. It
gave only a checksum until the guide was frozen. The rule was written down before the first
result: at least seven of ten jobs cheaper, cheaper overall, and no more answers refused or wrong.

One small model and small jobs. All 140 runs cost 14 cents. Twelve more, which showed the thinking,
are left out. The API adds 125 tokens to each request, which are subtracted. One script read its input with
`< log.txt`, which the test couldn't run at first. The test can now, and all scripts were judged again.
[One row for each run](guide-length/runs.csv).

```sh
python3 eval/pilot.py --arms sugu-guide,sugu-compact --tasks rank-issues,test-times,report-errors,fix-undo,shift-markers
python3 eval/scripts.py --version 4352d4b --guides sugu-guide=docs/for-agents.md,sugu-compact=eval/reference/compact.md
python3 eval/guides.py sugu-guide sugu-compact RESULTS...
```
