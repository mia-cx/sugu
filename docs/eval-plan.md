# Do agents build better software with Sugu?

Next for [#45](https://github.com/mia-cx/sugu/issues/45) is
[one more public run](#what-to-spend-next) with Claude Haiku. The
[two pilots](research/build-pilot.md) tell us what agents spent. We still need to know
how much that varies from task to task before pricing the blind comparison.

Mia decided on 2026-12-31 that Haiku and other small models run without asking her. Larger
ones, such as Terra, Sonnet, Opus and Sol, may follow once we trust both the method and the
language. Dollars here are list prices, because they compare languages better than tokens.

## What is measured

| Measure | How |
| --- | --- |
| Cost per complete result | Divide total spend on first attempts, failures included, by the number passing every case. Show dollars and successes out of attempts for each language. An unsolved family still adds its cost. With no successes overall, report no estimate. |
| Later changes | A fresh agent changes each result, even an incomplete one. Report extra spend per attempt, new requirements met and how many attempts pass both stages. Of the previously passing cases that still apply, how many now fail? |
| Time to finish | Time to submission or the session limit. Split model, build, test and waiting time. Grade once afterwards. |
| Completeness | A list of requirements with weights, written before any run. Each counts once, however many tests it has. "Fully complete" is reported separately. |
| Speed and memory of the result | Only between correct solutions, on the same data, with optimised builds. |
| Compile time | From nothing, and after a small edit. |
| Help needed | How often a person had to step in. |
| Reach | The share of tasks possible without the host filling a gap in the language. |

There is no overall score. One number would hide which of these Sugu wins and loses.

## Languages

The main result is **Sugu's cost per complete result divided by Rust's**. Both are compiled
and statically checked. Report TypeScript and Python alongside them.

The price covers the [pilot setup](../eval/compare.py). Pin the tools and use standard
libraries, plus `serde` and `serde_json` for Rust. Supplying every language with the same
building blocks would be a separate comparison.

Future comparisons could add C, Go or **Blood**, another language models know less well.
If Sugu and Blood both trail Rust, unfamiliarity is one possible explanation. Blood also
differs in its libraries, tools and design, so it can't prove it.

## Tasks

- **Proposed blind run.** 72 independent [task families](../eval/AUTHORING.md#the-mix).
  Take eight per combination of kind (new, change, repair) and size (small, medium, large).
  Once in each of four languages gives 288 first attempts and 288 later changes per model.
- Each task starts as a brief that names no language, with examples and the outcomes it
  requires. A separate, hidden checker is written before any run.
- Checks cover ordinary behaviour, odd inputs, failures halfway, and a later change.
- Where quality is a matter of taste, two reviewers judge without knowing the language or
  the model, and disagreements are recorded.

## Two sets of tasks

Mia decided this on 2026-12-29.

| | Practice set | Eval set |
| --- | --- | --- |
| Used | All the time while building Sugu | Only when the eval runs |
| Seen by | Everyone, including the agents that build Sugu | Nobody who builds Sugu |
| Its scores | Show whether a change helped | Are the only ones that count as evidence |

Both sets aim for the same mix and difficulty. A large gap might mean Sugu is tuned to
the practice set or that one set is harder. Languages that weren't tuned help tell which.

## Keeping it honest

- Freeze the compiler, tools, scoring and budgets before opening the eval tasks.
- **Used eval tasks move to the practice set.** New ones replace them.
- **Rewordings of one task count as one,** so a hundred versions of a question can't pass
  for a hundred tasks.
- **No choosing a winner halfway.** The number of runs is fixed in advance, and so is the
  smallest difference that matters. A result that could go either way is reported as
  undecided.
- **Too easy to tell apart is a result too.** When both languages fully complete at least
  95% of the same tasks, completeness doesn't rank them. Time, tokens and retries on correct
  solutions still can. If more separation is needed, a separate blind set of harder tasks
  is written by a rule fixed beforehand. Tasks are never picked or dropped by which
  language or model failed them, and the first result stays published.

## How agents work

Start with Claude Haiku 5.5 at medium effort. Each session gets 40 replies, 60,000 output
tokens, 20 minutes and one submission. Use the same shell without network access. Count
Sugu's guide in the cost and show cached tokens separately. Shuffle tasks and run each in
all four languages together, each from a clean copy. Those four attempts and their four
later changes make one block.

Results apply to this model and setup. Before adding a second small model, test its tool use
on the same public tasks and measure its own cost and spread. Report it separately.

This comparison covers programs that work in memory with input and output supplied.
Real host calls, permissions, cancellation and user interfaces come later, scored separately.

## Finding out why

Mia's [CRITICAL pillars](https://github.com/mia-cx/skills/blob/main/skills/critical-thinking/SKILL.md)
each name one kind of help a model should manage without. Taking away one kind at a time
can show what holds agents back in Sugu. In a separate practice test, run the same task
once with the language rule it needs in the prompt and once with only the ordinary
reference. A difference points to better documentation, a better error message or a
simpler rule. It doesn't prove which.

A second practice test shows which examples belong in Sugu's reference. The same model does
the same task with no worked programs in the prompt, and with three that are unrelated to
it. If three help, one and ten are tried too. The examples' tokens count towards the cost,
also in failed attempts. A gain says that the examples teach that model Sugu. It says
nothing about other languages, which would need matching examples of their own.

## Who writes the eval set

Two agents that don't work on Sugu, one on Claude Opus and one on GPT-6.3 Astra, in a
private repository. They read the rules for writing tasks and nothing about how Sugu is
built, and report only counts.

They run on the same models that build Sugu, so they may think of the same kinds of tasks.
Real briefs published after Sugu's version is frozen would be stronger evidence, and can be
added before the full run.

## What to spend next

The first pilot ran out of money. The second spent **$0.6006 for three large blocks**.
At that rate, expect $3.60 for 18 blocks. The same calculation gives $14.41 for 72,
but three tasks tried once can't tell us whether 72 would give a useful answer.

Run nine [public tasks](../eval/practice/README.md) twice under the revised prompt and limits.
Keep the three large tasks from round two. For the other six cells, seed Python's
`random.Random(45)` once and use `choice` on sorted task IDs, reading across each row.

| | Small | Medium | Large |
| --- | --- | --- | --- |
| New | 007 | 015 | 008 |
| Change | 011 | 016 | 017 |
| Repair | 003 | 013 | 018 |

Use the repeats to separate variation between attempts from variation between families.
With just one family per cell, the forecast assumes the public mix represents the blind one.
Draw nine families with replacement 10,000 times, keeping each family's languages and
repeats together. Recompute the Sugu/Rust cost ratio from the totals each time.
The middle 95% of those ratios gives the practice interval.

- **Stop** if both languages complete over 95% of first attempts and the whole interval lies
  between 1/1.15 and 1.15. A blind run would buy little. Practice alone can't establish a tie.
- **Otherwise, simulate 10,000 runs** of 72 families drawn with replacement. Pick one of
  the two blocks at random per draw. Draw across all nine families because drawing within
  each cell would repeat its only family and hide how much families differ.
  For the observed ratio R, the middle 95% of simulated
  ratios should fit inside [R / 1.15, R × 1.15]. Quote the mean spend across both stages
  and all four languages, with a cap covering the 95th percentile and request reservations.
- **Get more public data first** if the budget cuts the run short, a ratio is undefined,
  the simulation misses that precision or leaving out one family changes the decision.

Expect $3.60 for the 18 blocks (144 sessions) and stop at $5. Every starting program must
fail exactly the same cases in all four languages. [`forecast.py`](../eval/forecast.py)
applies the rules above, and was written before the run. The blind set stays closed until
the method is fixed.

A first run on 2026-12-31 broke off after six blocks. An agent's own Python script used up
the machine's memory, and the kernel ended the whole run. Its six blocks are kept as a
separate pilot, and all 18 start again. Astra decided that without having seen a score.
From now on:

- A command gets 2 GB of memory. One that needs more is killed, and counts as a command
  that failed, like any other. Nobody gets a new try for it.
- If the machine or the network ends a run again, its whole blocks stay, and only the
  missing ones run, with the same harness.
