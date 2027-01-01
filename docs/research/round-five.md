# What does a complete program cost today?

**About 1.7 times as much in Sugu as in Rust,** for Haiku 5.5 on our 33 public tasks. Most of the
difference is spent before an agent first edits a file, or on attempts that never get that far.

On January 1, 2027, all [33 public tasks](../../eval/practice/README.md) ran twice in Sugu, Rust, TypeScript
and Python, as [planned](../eval-plan.md#round-five). Each program was built by a fresh agent and then changed
by another one. That makes 528 sessions. They cost $8.67 at list price.

| | Sugu | Rust | TypeScript | Python |
| --- | ---: | ---: | ---: | ---: |
| First attempts that meet every requirement, of 66 | 56 | 64 | 64 | 62 |
| Complete after the later change, of 66 | 55 | 64 | 64 | 63 |
| Cents for each complete first attempt, failures included | 2.75 | 1.64 | 1.65 | 1.52 |
| Cents for a later change | 2.16 | 1.40 | 1.33 | 1.29 |

| Sugu's cost divided by Rust's | | Range for other public tasks |
| --- | ---: | ---: |
| Every kind and size counts the same | 1.71 | 1.58 to 1.85 |
| All tasks in one pool | 1.68 | 1.50 to 1.89 |
| Only the first 24 tasks, in one pool | 1.63 | |
| Only the nine added since round four, in one pool | 1.88 | |

Both ranges stay above 1.15, whichever task is left out. So by the plan we looked at the part that costs
Sugu the most. [Round four](build-pilot.md#round-four) had 1.58 to 1.59 on the first 24 tasks. The compiler
changed in seven ways since then, but we can't tell from this whether they helped.

Changing a program later broke eight of 1,362 cases that had worked in Sugu, and none in the other languages.
All eight come from one attempt at `022` that ran out of tokens halfway.

## Where the money goes

Cents for each complete first attempt, with every kind and size counting the same:

| | Sugu | Rust | Difference |
| --- | ---: | ---: | ---: |
| Attempts that failed | 0.63 | 0.09 | +0.54 |
| Before the first edit | 0.87 | 0.34 | +0.53 |
| The reply with the first edit | 0.55 | 0.72 | −0.17 |
| After it | 0.69 | 0.46 | +0.24 |
| Together | 2.74 | 1.61 | +1.13 |

Which of the first two is larger isn't settled. Leaving out any one of eight tasks turns them around.

In a complete Sugu program, the median agent writes 8,600 tokens before its first edit. In Rust it's 1,300.
Most of that comes in a few long replies, in both languages. We don't record what agents think, so we only
know how much they write there.

## Which programs fell short in Sugu

| Task | Attempts | What happened |
| --- | ---: | --- |
| `008-print-room`, from nothing | 2 | Out of tokens, no program |
| `020-scarf-window`, from nothing | 1 | Out of tokens, no program |
| `016-chord-wrap`, a change | 2 | Out of tokens, the old program unchanged |
| `022-seating-merge`, a change | 2 | Out of tokens, the old program unchanged |
| `018-tag-field`, a repair | 1 | Out of tokens, the old program unchanged |
| `015-tote-origin`, from nothing | 1 | Handed in. A calculation went past 32 bits in one of 17 cases |
| `030-hall-floor`, a change | 1 | Out of tokens with a program that gets one case wrong |

**Eight of the ten never edited a source file.** They account for about 85% of what failures cost Sugu more
than Rust.
Other languages have this too. Rust lost one attempt that way, on `016`, and Python four, on `008`, `016`
and `020`. Rust completed eight of Sugu's ten in the same pass.

## What might cause it

GPT-6.3 Astra and Claude Opus 5.6 each made a list of causes before reading the other's. We can't yet
explain most of the gap.

- **`008` may need something Sugu doesn't have.** Both Rust programs used ordered sets, a heap and 128-bit
  integers. One Sugu attempt searched the reference for heaps and wider integers. Neither Sugu attempt
  produced a program, so we can't tell what stopped them.
- **Checking one file of a program was refused.** In 5 of the 132 Sugu sessions an agent tried that, and in 8 of 132
  in the [early draft experiment](early-draft.md). [#368](https://github.com/mia-cx/sugu/pull/368)
  makes it work.
- **Longer code alone doesn't explain the gap.** In 56 first attempts both Sugu and Rust passed. There
  the finished Sugu source is 1.36 times as long, or 1.20 times without the tests inside it. What agents
  added to the starting files, without tests, is 0.92 times as long. These are geometric means of the pairs.
  Counting all added tokens together gives 1.17. We counted with `o200k_base`, which isn't Haiku's own count.
  In eight tasks that start from nothing, both Sugu attempts were complete. In only two of those did the
  longer program also take more output to write. So we leave the syntax alone.

## What comes next

**Does less effort save more in Sugu than in Rust?** All 33 tasks run once at low and once at medium effort,
in both languages. That helps to tell whether the spending before the first edit has to do with Sugu or
with how this model works.

Two forecasts agree that 72 tasks would be enough for a precise answer, if they resemble the public ones.
Whether to open the blind set is a separate decision, and we haven't made it.

## What this can't show

- We have studied all 33 tasks while changing Sugu. These numbers say where to look, not how Sugu does on
  tasks nobody has seen.
- The programs that agents start from in Sugu were written for an older compiler. They repeat `&` and take JSON
  apart by position, where neither is needed any more.
- It's one small model at one setting.

## How it was measured

The round ran at commit [`7b0cfeb`](https://github.com/mia-cx/sugu/blob/7b0cfeb/eval/compare.py) with Sugu
`519548a`. A session had 40 replies, 60,000 tokens and 20 minutes. Nothing was interrupted, and the
total includes the probe of the setup. GPT-6.3 Astra built the harness. Afterwards Astra ran the grader again on
all 528 programs, got the same result for each of 15,896 cases, and matched every request with the journal
of costs. Claude Opus 5.6 wrote this report.
[One row for each session](round-five/runs.csv).
