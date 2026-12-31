# Do the new library and a shorter guide save agents tokens?

> A [later test](guide-length.md) the same day measured today's compiler and guide, and found that
> an even shorter guide saves nothing with a cached prompt.

**Answer for [#27](https://github.com/mia-cx/sugu/issues/27), December 31, 2026.** Together, yes,
and Sugu still costs more than Rust. On four small changes to existing code, Haiku 5.5 used
**31% fewer tokens** with today's compiler and guide than with those of a day before. That leaves
out the tokens of the guide itself, but not what it taught. Sugu then takes 1.3 times as many as
Rust or TypeScript. All 220 runs ended correct.

The guide is now the largest part. It goes along with every request, and the one we shipped
was twice as long as it had to be. A [first draft](../../eval/reference/short.md) of a short one
had 2,176 tokens instead of 4,234, and the changes to existing code were measured with that. The
[guide we use now](../for-agents.md) is its third version, with 2,285 tokens. The second and
third were measured with new scripts only. Each did better than the shipped guide.

## Changes to existing code

Five runs for each task and variant. The agent gets the file to change and the interfaces it
uses, replies with edits and sees compiler errors. A hidden check then runs once.

| Average of four tasks | Without the guide | With the guide | Written by the model | Price of 1,000 changes |
| --- | ---: | ---: | ---: | ---: |
| Sugu before, guide of 1,987 tokens (a) | 2,525 | 4,783 | 1,547 | $0.89 |
| Sugu of December 30, guide of 2,302 tokens (b) | 1,868 | 4,191 | 1,085 | $0.64 |
| Sugu of December 31, shipped guide (c) | 2,061 | 6,532 | 1,158 | $0.71 |
| Sugu of December 31, first draft of the short guide (c) | **1,737** | 3,934 | 954 | $0.58 |
| Rust | 1,379 | 1,379 | 594 | $0.38 |
| TypeScript | 1,349 | 1,349 | 594 | $0.37 |

The compilers are (a) `c869368`, but `df771e9` with a guide of 2,158 tokens for `report-errors`,
(b) `344b0c7` and (c) `f0ff3c7`. The price counts the guide as read from the prompt cache and everything else as new.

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

| Average of five tasks, 25 runs each | Tokens per script | Requests | Lookups | Answers refused | Runs that forgot `&` in a loop |
| --- | ---: | ---: | ---: | ---: | ---: |
| Shipped guide | 14,765 | 2.1 | 2.3 | 2 | 0 |
| Short guide, first draft | 13,846 | 2.4 | 1.7 | 9 | 4 |
| Short guide, second version | 11,404 | 2.1 | 2.0 | 4 | 3 |
| Short guide, third version | **10,233** | 2.0 | 1.8 | 2 | 0 |

- **Agents need to see the exact case.** They wrote `for line in text#lines(text)` without the
  `&`. The first draft only stated the rule. The second showed a loop over a variable, which
  hardly helped. The shipped guide and the third version show a loop over the result of a call,
  and nobody made the mistake with those. The third was written after we saw this mistake, and
  measured with the same five tasks, so its lead may be smaller on others.
- **Agents look things up when they can.** They asked for about two interfaces per script, mostly
  `std::text`. A guide needn't list what the compiler can print.

## Limits

- **Three of the four changes were chosen because they need what is new.** So the 31% shows what
  can be saved, not what is saved on average. The guides differ as well as the compilers, so
  part of it may come from the guide. `fix-undo` is the one that needs none.
- One small model, five runs each, and small tasks. Everything passed, so this says nothing about
  correctness on harder work.
- The scripts have no version in Python to compare with. The [seven real
  scripts](real-scripts.md) do, and take 2.0 times the tokens there.
- Three script runs are counted as correct although the test first refused them: one command stood in
  backticks, and two read their input with `<`, which the test can't run. All three are right when
  the input is piped.
- Claude Opus 5.6 and GPT-6.3 Astra built the language, the guides and the tasks.

## How it was measured

220 runs at medium effort. Another 45 were lost, because two tests wrote to one file, and were
run again. The kept runs cost 27 cents, and the lost ones about 9 more. The [third
version](https://github.com/mia-cx/sugu/blob/f3eccba/docs/for-agents.md) ran with the compiler of
[#297](https://github.com/mia-cx/sugu/pull/297), `83efd1d`. No script used its `??`, but one used
`else return`, which `f0ff3c7` can't run. The API gateway adds 125 tokens to each request, which are subtracted. [One row
for each run](agent-tokens-2/runs.csv).

```sh
python3 eval/pilot.py --self-test      # changes to existing code
python3 eval/scripts.py --self-test    # new scripts
python3 eval/scripts.py --version 83efd1d --guides third=docs/for-agents.md
```
