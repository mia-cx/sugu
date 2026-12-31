# Which language choices save agents tokens?

> Measured on December 29, 2026 with a prototype. [Two days later](agent-tokens-2.md) the real compiler
> had a library, and Sugu took 1.3 times the tokens of Rust without the guide.

**Answer for [#27](https://github.com/mia-cx/sugu/issues/27).** Sugu does not save
tokens today. A correct change to existing code cost **1.5 to 2.6 times** the tokens of
the same change in Rust or TypeScript. Agents can learn Sugu from a short reference:
with it, every run in the main comparison ended correct.

The cost has three parts, and punctuation is not one of them:

1. **Missing library functions and loops.** The same six modules take 8,074 tokens in
   Sugu, 5,919 in Rust and 5,643 in TypeScript.
2. **The reference.** It adds 1,287 tokens to every request. Prompt caching removes
   most of its price.
3. **One avoidable mistake.** Agents copy the `module` line of an interface into new
   source files, where it is an error. That caused most of Sugu's failed first attempts.

Every spelling I tried (`pub`, `.`, shorter `needs` and so on) changed the length of
the sample source by 5% or less.

## Changes to existing code

Six tasks on a project of six modules: fix two bugs, add a feature, use an unfamiliar
module, and repair code after an interface changed, twice. Two runs per task and model.

**Interfaces only.** The agent sees the file to change and the public interfaces of the
modules it uses.

| Model | Language | Correct | First try | Attempts | Tokens per correct change | Without reference | Written by the model | Price of 1,000 changes |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Haiku 5.5 | Sugu | 12 of 12 | 8 | 1.33 | 9,396 | 7,680 | 3,218 | $2.07 |
| | Rust | 12 of 12 | 12 | 1.00 | 3,889 | 3,889 | 1,524 | $1.00 |
| | TypeScript | 12 of 12 | 12 | 1.00 | 3,645 | 3,645 | 1,805 | $1.09 |
| Sonnet 5.6 | Sugu | 12 of 12 | 9 | 1.42 | 6,536 | 4,713 | 1,280 | $19.84 |
| | Rust | 12 of 12 | 12 | 1.00 | 3,206 | 3,206 | 840 | $13.14 |
| | TypeScript | 12 of 12 | 12 | 1.00 | 2,704 | 2,704 | 864 | $12.32 |
| Opus 5.6, one run per task | Sugu | 6 of 6 | 4 | 1.50 | 6,649 | 4,719 | 1,065 | $36.30 |
| | Rust | 6 of 6 | 6 | 1.00 | 3,159 | 3,159 | 794 | $25.34 |
| | TypeScript | 6 of 6 | 6 | 1.00 | 2,658 | 2,658 | 818 | $23.72 |

**Full source.** The same, with the full source of the modules it uses.

| Model | Language | Correct | First try | Attempts | Tokens per correct change | Without reference | Written by the model | Price of 1,000 changes |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Haiku 5.5 | Sugu | 12 of 12 | 12 | 1.00 | 8,099 | 6,812 | 3,165 | $1.96 |
| | Rust | 12 of 12 | 12 | 1.00 | 4,726 | 4,726 | 1,532 | $1.09 |
| | TypeScript | 12 of 12 | 12 | 1.00 | 4,424 | 4,424 | 1,694 | $1.12 |
| Sonnet 5.6 | Sugu | 12 of 12 | 12 | 1.00 | 6,240 | 4,953 | 1,306 | $20.48 |
| | Rust | 12 of 12 | 12 | 1.00 | 4,106 | 4,106 | 912 | $15.51 |
| | TypeScript | 12 of 12 | 12 | 1.00 | 3,737 | 3,737 | 1,007 | $15.53 |

"Written by the model" includes its thinking. The price counts the reference as read
from the prompt cache every time and everything else as new.

With caching, Sugu still costs **1.3 to 2.1 times** as much. Even with a free reference
and no failed attempts, which is the full source table, it uses 1.2 to 1.5 times the tokens.

**Interfaces save tokens in Rust and TypeScript, not yet in Sugu.** They cut Rust and
TypeScript by 18 to 28%. In Sugu, repairs ate the saving. Agents that saw full source
never failed a first attempt, because it showed them what a source file looks like.

## Small programs

The ten programs from the original harness. Two runs per program and model, one for the
rows marked *.

| Language | Haiku: correct | First try | Tokens | Without reference | Sonnet: correct | First try | Tokens | Without reference |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Sugu, short reference (419 tokens) | 20 of 20 | 19 | 1,842 | 1,402 | 20 of 20 | 19 | 949 | 509 |
| Sugu, reference from the [alpha](../alpha.md) (3,621 tokens) * | 10 of 10 | 10 | 4,876 | 1,255 | 10 of 10 | 10 | 4,089 | 468 |
| Sugu, no reference * | 1 of 10 | 0 | 46,895 | 46,895 | 7 of 10 | 0 | 2,923 | 2,923 |
| Lua | 20 of 20 | 20 | 904 | 904 | 20 of 20 | 20 | 348 | 348 |
| Rust | 20 of 20 | 18 | 1,134 | 1,134 | 20 of 20 | 20 | 362 | 362 |
| TypeScript | 20 of 20 | 20 | 994 | 994 | 20 of 20 | 20 | 392 | 392 |

A reference an eighth of the size did as well. Without one, Haiku failed.

## Where the extra length comes from

| Module, without comments | Sugu | Rust | TypeScript |
| --- | ---: | ---: | ---: |
| `dither`, mostly arithmetic | 1,398 | 1,254 | 1,171 |
| `atlas` | 902 | 745 | 712 |
| `pixels` | 1,264 | 858 | 791 |
| `palette`: find, remove, sort | 1,041 | 657 | 679 |
| `history`: drop the oldest of a list | 966 | 585 | 515 |
| `palette_files`: parse and format text | 1,142 | 638 | 553 |

Sugu comes closest on arithmetic and falls behind wherever Rust and TypeScript call a
library function. Fixing the undo bug is `remove(0)` in Rust. In Sugu it is a loop that
empties the list into another one and back.

I also rewrote the sample source with four shorthands and counted, without a compiler
that accepts them:

| Shorthand | Uses | Tokens saved, of 8,074 |
| --- | ---: | ---: |
| `for i in a..b` | 19 | 238 |
| `xs.length`, `xs.push(x)`, `xs.pop()` | 40 | 222 |
| `x += 1` | 30 | 79 |
| `name:` for `name: name` | 9 | 12 |
| All four | | 511 (6%) |

So most of the gap is the library, not the grammar.

## Syntax variations

One change at a time, on the six Sugu tasks with interfaces, one run each on Haiku and
Sonnet. **Twelve runs cannot rank these.** The token counts are exact; treat the
first-try column as a search for large effects. It found one, the `module` line.

| Variation | Source tokens | First try | Correct | Keep, change or drop |
| --- | ---: | ---: | ---: | --- |
| Current design | 8,074 | 17 of 24 | 24 of 24 | |
| No `module` line in interfaces | 8,074 | 10 of 12 | 12 of 12 | **Change.** Drop the line, or accept it in source. |
| `pub` for `export` | 8,116 | 6 of 12 | 11 of 12 † | **Keep `export`.** `pub` saves nothing. |
| `private` on fields for `opaque` | 8,075 | 8 of 12 | 12 of 12 | **Keep `opaque`.** Agents used either correctly. |
| `needs FileRead, Log` without braces | 8,068 | 9 of 12 | 12 of 12 | **Keep the braces.** They cost 6 tokens in six modules. |
| `.` for `#` in calls | 8,074 | 9 of 12 | 11 of 12 † | **Free choice.** Both cost the same. |
| No `&` or `&mut` in calls | 7,876 | 9 of 12 | 12 of 12 | **Keep the marks**, with one exception below. They cost 2%. |
| Every argument named | 8,465 | 8 of 12 | 12 of 12 | **Drop.** 5% longer, and Haiku forgot the names. |
| No argument named | 8,078 | 9 of 12 | 12 of 12 | **Keep names optional.** Banning them saves nothing. |
| Errors with a code and line only | 8,074 | 8 of 12 | 10 of 12 | **Keep the words.** See below. |

† The one wrong result is my task's fault. It did not say that `mirror` changes the
selection in place. Haiku returned a new selection, which is valid Sugu.

## What agents got wrong

- **Copying `module a::b` from an interface into a new file.** 35 of 42 first attempts
  at a new file did this. None of 8 did after reading full source, and none of 4 when
  the line was left out. ``S001: expected `fn`, found `module` `` was enough to fix it
  in one reply.
- **Leaving off the mark when passing a `&` parameter on.** Agents wrote
  `Array#length(images)` where `images` is already a `&` parameter; Sugu wants
  `Array#length(&images)`. ``O004: `array` takes `&` `` fixed it in one reply. All 7
  cases were Sonnet on `use-atlas`.
- **Permissions went well.** With the short reference, no agent forgot `needs`, even when
  a changed interface forced a new permission onto two functions.
- **No Rust habits** such as `for`, `+=` or `match` appeared in edits with the short
  reference. Without one, they did.

**Words in an error message matter for the small model.** Shown only
`contact.sg:1: S001`, Haiku stopped editing in both of its failed runs: "I can't tell
what S001 means from the message alone." Sonnet guessed right. Sugu's messages are also
short. For the same broken file, the first errors took 662 tokens in Sugu, 438 in
TypeScript and 2,514 in Rust.

## The reference

| Part | Tokens |
| --- | ---: |
| [Core](../../eval/reference/core.md), [data, ownership and modules](../../eval/reference/modules.md) | 1,287 |
| [Approved design that cannot run yet](../../eval/reference/designed.md): `Result`, `match`, `try`, `provide`, `with`, jobs, drafts | 348 |
| **Whole language** | **1,634** |

Only the first row was tested. I also tried a 391-token version and none at all, on the
edit tasks with interfaces:

| | Haiku: correct | Attempts | Tokens | Sonnet: correct | Attempts | Tokens |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1,287 tokens | 12 of 12 | 1.33 | 9,396 | 12 of 12 | 1.42 | 6,536 |
| 391 tokens | 6 of 6 | 2.00 | 12,251 | 6 of 6 | 1.50 | 5,488 |
| None | not run | | | 4 of 6 | 2.00 | 11,778 |

The 391-token version saves Sonnet tokens and costs Haiku more in repairs. Use the longer
one: cached, its price is close to nothing. Without a reference, Sonnet edited existing
files correctly and never got a new file to compile.

## What to do

1. **Make interfaces look like source.** Remove the `module` line, or let source files
   start with it.
2. **Add the library before more syntax.** Start with what the samples wrote by hand:
   remove at an index, find, sort, clamp, larger and smaller, text formatting and number
   parsing.
3. **Add `for` over a range.** It saves the most of the four shorthands and removes the
   counter an agent can forget to increase.
4. **Allow `f(x)` when `x` is already a `&` parameter,** or keep the rule and accept the
   repairs. Marking the owner's `&mut` should stay.
5. **Run this again** once 1 to 3 exist. That run decides whether the token goal holds.

## Limits

**Strongest objection: this compares an unfinished language with finished ones.** The
prototype has almost no library and no `for`, `match` or `Result`. The gap may measure
what is missing, not what was designed badly. The result says Sugu does not save tokens
now. It cannot say that it never will.

- **The tasks are easy.** Nearly every run passed, so they cannot show an advantage in
  correctness, which is where checked ownership and permissions should help. That needs
  larger projects and harder changes.
- **Few tasks.** Resampling the six tasks puts Sonnet's 2.0 times against Rust, with
  interfaces, anywhere from 1.2 to 3.8. Without the reference, the lower end is 0.9.
- **One author.** The same model wrote the tasks, the Rust and TypeScript versions, the
  Sugu reference and this report.
- **The agent is simple.** It gets the right files up front and replies with edits. A real
  agent searches, opens files and runs tests. That adds tokens in every language.
- **Python was not run,** though the ticket names it.
- **A small checker and interpreter judged Sugu.** They are the [module-interface
  prototype](module-interface.md) plus an [interpreter](../../eval/modules/), not a compiler.
- **Not tested:** `Result`, `match`, `try`, `provide`, jobs, `with` and plugin drafts. No checker
  accepts them yet.

## How it was measured

488 runs on 2026-12-29 at medium effort, under 300 requests each on Claude Haiku 5.5 and
Sonnet 5.6 and 23 on Opus 5.6. The API gateway adds 125 tokens to each request; they are
subtracted. Of Sugu's input tokens in the edit tasks, 42% were in fact read from the cache.

The hidden checks were [committed](https://github.com/mia-cx/sugu/commit/d65d90062f6cd960dd1a4cfc00796b457b2b297f)
before any model ran. Three separately written versions of each solution print the same
results. An agent sees compiler errors and can reply up to four times. It never sees the
hidden check, which runs once. Model-written code runs without network, credentials or
access to files.

Three harness faults were fixed between batches. A race on the request counter skipped
some runs, which were run again. `change-files` failed to start in Rust and TypeScript
until a wrong module name was removed. Named arguments failed on `change-pixels`, and those
two runs were repeated.

[`runs.csv`](agent-tokens/runs.csv) has one row of numbers per run. The
[harness](../../eval/README.md) prints these tables from it.
