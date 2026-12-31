# Do the new library and a shorter guide save agents tokens?

**Answer for [#27](https://github.com/mia-cx/sugu/issues/27), December 31, 2026.** Yes, both do,
and Sugu still costs more than Rust. On four small changes to existing code, Haiku 5.5 used
**31% fewer tokens** than with the Sugu of a day before, not counting the guide. That is 1.3
times what the same changes took in Rust or TypeScript. All 195 runs ended correct.

The guide is now the largest part. It goes along with every request, and the one we shipped
was twice as long as it had to be. A [first draft](../../eval/reference/short.md) of a short one
had 2,176 tokens instead of 4,234, and the changes to existing code were measured with that. The
[guide we use now](../for-agents.md) is its second version, with 2,225 tokens. It was measured
with new scripts only. Each did better than the shipped guide.

## Changes to existing code

Five runs for each task and variant. The agent gets the file to change and the interfaces it
uses, replies with edits and sees compiler errors. A hidden check then runs once.

| Average of four tasks | Without the guide | With the guide | Written by the model | Price of 1,000 changes |
| --- | ---: | ---: | ---: | ---: |
| Sugu before, guide of 1,987 tokens | 2,525 | 4,783 | 1,547 | $0.89 |
| Sugu of December 30, guide of 2,302 tokens | 1,868 | 4,191 | 1,085 | $0.64 |
| Sugu of December 31, shipped guide | 2,061 | 6,532 | 1,158 | $0.71 |
| Sugu of December 31, first draft of the short guide | **1,737** | 3,934 | 954 | $0.58 |
| Rust | 1,379 | 1,379 | 594 | $0.38 |
| TypeScript | 1,349 | 1,349 | 594 | $0.37 |

The price counts the guide as read from the prompt cache and everything else as new.

| Without the guide | Sugu before | Sugu now, first draft | Rust | TypeScript |
| --- | ---: | ---: | ---: | ---: |
| `rank-issues`: sort rows by a field | 2,132 | 969 | 905 | 763 |
| `report-errors`: name the file in every error | 3,166 | 1,355 | 1,319 | 1,604 |
| `test-times`: add a sum and the smallest | 2,113 | 2,305 | 1,249 | 1,164 |
| `fix-undo`: a bug in a history | 2,689 | 2,320 | 2,045 | 1,865 |

- **Sorting by a field and `try ... else`** brought two tasks to about the level of Rust.
- **`test-times` didn't improve.** `Array#min` gives an option, and taking its value out took a
  `match` or an `if let`. With the shipped guide all five agents wrote a loop instead. The first
  draft shows `Array#min` in its example, and four of five used it, but that saved nothing. Both
  led to [`??` and `else return`](../alpha.md#another-value-for-none), which this test doesn't
  cover yet.
- Most of what the model writes is thinking, in every language.

## New scripts

GPT-6.3 Astra chose five jobs. It wrote the first three before the first draft: compare two
files, run a program, collapse a log. It added two after their results and before the second
version, so that the guide isn't tuned to what measures it: read JSON, look at paths. The agent writes a script and the command
that runs it, so permissions are part of the answer. It may ask for `sugu interface NAME`.

| Average of five tasks | Tokens per script | Requests | Lookups | Answers refused, in 25 runs |
| --- | ---: | ---: | ---: | ---: |
| Shipped guide | 14,765 | 2.1 | 2.3 | 2 |
| Short guide, first draft | 13,846 | 2.4 | 1.7 | 9 |
| Short guide, second version | **11,404** | 2.1 | 2.0 | 4 |

- **An example teaches more than a rule.** The first draft said how to loop over a list, but no
  example did. Agents then wrote `for line in lines` without the `&`. The second version has
  one such loop, and nobody made that mistake.
- **Agents look things up when they can.** They asked for about two interfaces per script, mostly
  `std::text`. A guide needn't list what the compiler can print.

## Limits

- **Three of the four changes were chosen because they need what is new.** So the 31% shows what
  the new library can save, not what it saves on average. `fix-undo` is the one that needs none.
- One small model, five runs each, and small tasks. Everything passed, so this says nothing about
  correctness on harder work.
- The scripts have no version in Python to compare with. The [seven real
  scripts](real-scripts.md) do, and take 2.0 times the tokens there.
- Two script runs are counted as correct although the test first refused them: one command stood in
  backticks, and one read its input with `<`, which the test can't run. Both scripts are right.
- Claude Opus 5.6 and GPT-6.3 Astra built the language, the guides and the tasks.

## How it was measured

195 runs at medium effort. Another 45 were lost, because two tests wrote to one file, and
were run again. All of them together cost about 35 cents. The API gateway adds 125 tokens to each
request, which are subtracted. [One row for each run](agent-tokens-2/runs.csv).

```sh
python3 eval/pilot.py --self-test      # changes to existing code
python3 eval/scripts.py --self-test    # new scripts
python3 eval/scripts.py --guides short=docs/for-agents.md
```
