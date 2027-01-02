# Does a worked example in the guide save work?

**Undecided.** With the example, Haiku 5.5 completed 60 of 66 programs instead of 55 and
spent 3% more. Either difference could be chance. By the
[rule we set before the run](../eval-plan.md#does-a-worked-example-save-work), the example
stays out of the guide and we won't try variants on these tasks.

Sugu agents often [write two long replies](effort.md#sugu-agents-more-often-write-two-long-replies)
before their first edit. In a few sessions we saw them work out how to read mixed JSON,
change nested arrays and pass borrowed state between functions. We put all three in
[one program of 42 lines](../../eval/guide-example.md) and added it to the guide in the prompt.

On January 1 and 2, 2027, we ran all [33 public tasks](../../eval/practice/README.md) twice.
Each time, two fresh sessions worked on the same task, one with each guide. They swapped
order for the second pass. Both used the same compiler, references and starting files. We
had studied all 33 tasks already, so this can guide what we ship, but it can't say how
much an example helps elsewhere.

## What a complete program cost

| | Shipped guide | With the example |
| --- | ---: | ---: |
| Spend on all 66 attempts | $1.49654 | $1.54119 |
| Programs that passed every case | 55 | 60 |
| Cents per complete program, failures included | 2.721 | 2.569 |
| Complete when going first, of 33 | 28 | 30 |
| Complete when going second, of 33 | 27 | 30 |

We divided spend with the example by spend without it in each pair. The geometric mean was
**1.033**, with a 95% interval of **0.989 to 1.079**. The rule required a mean of at most
0.95 and the whole interval below 1. The interval leaves out the 5% saving we were looking
for. Completion changed by +7.6 percentage points, with a
90% interval of −0.8 to +15.9 points. Both intervals group the two passes by task.

The longer prompt explains most of the extra spend. Of the 4.5 cents, 3.6 went to writing
and reading the cached prompt and 0.9 to output.

## Where the programs differed

Both programs passed in 54 pairs and neither did in five. Six pairs were complete only with
the example, and one only without it.

| Complete, of 2 | Shipped guide | With the example |
| --- | ---: | ---: |
| [chord-wrap](../../eval/practice/016-chord-wrap/brief.md) | 0 | 2 |
| [hall-floor](../../eval/practice/030-hall-floor/brief.md) | 0 | 2 |
| [tag-field](../../eval/practice/018-tag-field/brief.md) | 1 | 2 |
| [scarf-window](../../eval/practice/020-scarf-window/brief.md) | 1 | 2 |
| [tote-origin](../../eval/practice/015-tote-origin/brief.md) | 2 | 1 |

**Most failures ran out of tokens.** That ended all 11 failed attempts with the shipped
guide and five of six with the example. Eight and four of them never edited the source.
The other failure submitted a program that stopped on an integer overflow.

**In four of the six pairs that only the example won, the other agent never edited.** That
was chord-wrap twice, tag-field and scarf-window. It hints that an example may help an agent
get a program down before the tokens run out, but it comes from three tasks. Agents with
either guide submitted 52 correct programs. Of the attempts that ran out of tokens, 8 of 13
had already passed with the example and 3 of 14 without it. We made these counts after
seeing the result.

Chord-wrap and hall-floor account for four of the six. All eight attempts at them used the
full 60,000 output tokens, including the four that passed, so those runs were close to the
limit either way. Two attempts per guide can't tell whether the example helped there.

## Did agents write fewer long replies?

No. These counts go through the first reply that changes a source file, including that
reply. If none does, they cover the whole attempt. A long reply has at least 4,000 output
tokens.

| Per guide, 66 attempts | Shipped guide | With the example |
| --- | ---: | ---: |
| Output tokens per attempt | 26,272 | 25,446 |
| Attempts with two or more long replies | 37 | 39 |
| Tokens in the second and later long replies, per attempt | 10,523 | 10,759 |
| Attempts with no edit | 8 | 4 |

So the example didn't change the habit it was written for. That doesn't say what causes it.

The example reads JSON, as do 30 tasks. The other three read plain text.

| | Shipped guide | With the example |
| --- | ---: | ---: |
| JSON tasks, complete of 60 | 51 | 54 |
| JSON tasks, cents per complete program | 2.629 | 2.526 |
| Text tasks, complete of 6 | 4 | 6 |
| Text tasks, cents per complete program | 3.899 | 2.952 |

## How to check the result

[One row per attempt](guide-example.csv), in run order. Pair rows by task and trial.
`control` is the shipped guide and `example` adds the example. The
[plan](../eval-plan.md#does-a-worked-example-save-work) gives the calculations. The `cents`
column includes fresh input, cache writes, cache reads and output, at $0.10, $0.125, $0.01
and $0.50 per million tokens respectively. Including the setup request, the run cost at most
$3.0384 at list prices, with no interruptions.

Claude Opus 5.6 ran the [harness](https://github.com/mia-cx/sugu/tree/7568e37/eval) at medium
effort with compiler `519548a`. Each attempt had 40 replies, 60,000 output tokens and 20
minutes. GPT-6.3 Astra calculated every number here separately and graded all 132 programs
again. All 3,304 case outcomes matched. No agent changed a source file just by copying it, so counting with and without
copies gives the same numbers.
