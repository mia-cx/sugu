# Does asking for an early draft save work?

**Undecided.** A complete program cost Haiku 5.5 slightly less with the extra sentence,
but the difference could be chance. By the [rule we set before the run](../eval-plan.md#decision-about-the-sentence),
we leave the sentence out of the guide and won't try other wordings on these tasks.

In the [previous comparison](version-run.md), 20 long replies accounted for 65% of the
output tokens spent before the first edit. We tried adding one sentence below the title
of the guide in the prompt.

> For a large change, write and check one working part before planning the rest.

On January 1, 2027, we ran all [33 public tasks](../../eval/practice/README.md) twice.
Each time, two fresh sessions worked on the same task, one with each guide. They
swapped order for the second pass. Both used the same compiler, references and starting
files. We had studied all 33 tasks already. This comparison can guide what we ship,
but we'd need fresh tasks to say how much it saves elsewhere.

## What a complete program cost

| | Shipped guide | With the sentence |
| --- | ---: | ---: |
| Spend on all 66 attempts | $1.64311 | $1.55938 |
| Programs that passed every case | 59 | 58 |
| Cents per complete program, failures included | 2.785 | 2.689 |
| Complete when going first, of 33 | 30 | 29 |
| Complete when going second, of 33 | 29 | 29 |

We divided spend with the sentence by spend without it in each pair. The geometric
mean was **0.943**, with a 95% interval of **0.871 to 1.021**. The rule required a
mean of at most 0.95 and the whole interval below 1. Only the upper limit missed.
Cost per complete program fell, and completion changed by −1.5 percentage points
(90% interval −4.1 to +1.1 points), within the limits we set. Both intervals group
the two passes by task. Only one pair differed in completion, so that interval is
particularly rough.

In 58 pairs both programs passed. In seven neither did. Agents ran out of tokens
15 times with each guide, including every failure. The [earlier gap on hall-floor](version-run.md#ten-more-pairs-on-that-task)
didn't repeat. Across the 66 pairs, 59 agents going first and 58 going second finished successfully.

**The one split came from a backup.** On the first pass at
[hall-floor](../../eval/practice/030-hall-floor/brief.md), the agent with the sentence
left copies of the five starting files under `orig/`. The compiler checked them as
part of the new program. Removing just those copies made all 25 cases pass. The
score stands. On the second pass both programs passed.

## Did agents start earlier or smaller?

These counts cover all 66 attempts per guide. We stop just before the first reply
that changes a Sugu source file. If none does, we count the whole attempt.

| Before the first edit | Shipped guide | With the sentence |
| --- | ---: | ---: |
| Replies | 274 | 273 |
| Output tokens | 1,249,803 | 1,100,326 |
| Attempts with no edit | 5 | 5 |
| Replies, ignoring copies | 274 | 276 |
| Output tokens, ignoring copies | 1,249,803 | 1,159,998 |
| Attempts with no edit, ignoring copies | 5 | 6 |

One command explains the difference between the two ways of counting. On the second
pass at [chord-wrap](../../eval/practice/016-chord-wrap/brief.md), the agent with
the sentence copied the starting files after 328 output tokens and spent the other
59,672 without another edit.

**First edits tended to be smaller.** In 59 pairs both agents edited source beyond
making copies. With the sentence, the first editing reply added fewer lines in 34
pairs, more in 22 and the same number in three. The median difference within pairs
was eight fewer lines. In 32 pairs the agent spent fewer output tokens before that
edit. In 21 it did both.

After the first such reply the program compiled 30 times with each guide. It already
passed every case 28 times with the shipped guide and 27 with the sentence.

## How to check the result

[One row per attempt](early-draft.csv), in run order. Pair rows by task and trial.
`control` is the shipped guide and `early` adds the sentence. The
[plan](../eval-plan.md#does-an-early-working-draft-save-work) gives the calculations.
The `cents` column includes fresh input, cache writes, cache reads and output, at
$0.10, $0.125, $0.01 and $0.50 per million tokens respectively. No request reached
the higher price for long prompts. Including the setup request, the 1,379 requests
cost $3.2031 at list prices, with no interruptions.

Claude Opus 5.6 ran the [harness](https://github.com/mia-cx/sugu/tree/f3ee359/eval)
at medium effort with compiler `d4dd7f3`. Each attempt had 40 replies, 60,000 output
tokens and 20 minutes. GPT-6.3 Astra graded all 132 programs again, matched every
charge to the journal and replayed all 1,420 commands in the sandbox. The grades,
command exit statuses, source change flags and final source files all matched.

We measured edit size after the run. The `noncopy` columns ignore commands that only
add exact copies. The `first_` columns describe the source after the first remaining
editing reply, including scratch programs. We compared lines per file with Python's
`difflib.SequenceMatcher` (`autojunk=False`), skipping new files identical to an
existing one. A replacement counts as a removal and an addition. A blank count means
there was no such edit. We graded that source against the same cases as the final program.
