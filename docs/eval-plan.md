# Do agents build better software with Sugu?

The [fifth round](research/round-five.md) for [#45](https://github.com/mia-cx/sugu/issues/45)
is done. It compared all four languages on 33 public tasks. By [its rules](#what-to-work-on-next)
we now look for what Sugu's failed attempts have in common. The blind comparison waits.
The [early draft experiment](research/early-draft.md) and the
[worked example](research/guide-example.md) were undecided. The guide stays as it is.
So was the [effort comparison](research/effort.md). It did show that Sugu agents more often
write two long replies before the first edit, with a lookup in between.
[Going back through the saved runs](research/cost-gap.md), we found most of the gap in
attempts that work, and no change to the guide or reference that could close it.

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

An attempt keeps its current folder and its own `/tmp` between commands. Up to the
[effort comparison](#does-lower-effort-help-sugu-more-than-rust), `/tmp` was empty for each
command. There, an agent looked for a file it had saved earlier in at least 15 of 66 Sugu attempts and
6 of 66 in Rust.
So don't compare prices across that change.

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

## Did the three changes make Sugu cheaper?

Round four led us to change how Sugu reads all of standard input, finds neighbours of
`main.sg` and passes a borrowed parameter to a reader. We chose the changes after
studying the 24 tasks. Compare the two versions on **nine fresh public families**.
This tests the three changes and their documentation together. A comparison with Rust
and a decision about the blind set still need the four-language run.

### Public tasks

Two fresh authors get the [writing rules](../eval/AUTHORING.md), their slots, the
names of the earlier tasks and three examples of the format. They know the name Sugu.
Their sessions start at `9a790a9`, before the three changes, and they are asked to
ignore the checkout. They get no results or description of the changes.

Fill 025–033 first. Each author writes one and solves the other's before writing
the rest. Keep the independent solves, challenges and checks in the writing rules.
Have the Sugu starters written from the contract and Python starter alone, with the
older compiler. Require exactly the declared failures on both builds. Freeze the
tasks before scoring. The Rust and TypeScript starters can follow before the
four-language run.

The table was drawn before writing, with seed 45. Each batch covers every kind
and size combination and nine different [areas](../eval/AUTHORING.md#the-mix).
Each need goes to both authors in different areas across the two batches.

| Family | Author | Kind | Size | Area | Need |
| --- | --- | --- | --- | ---: | --- |
| 025 | Astra | new | small | 7 |  |
| 026 | Opus | new | medium | 4 | cancel-cleanup |
| 027 | Astra | new | large | 9 |  |
| 028 | Opus | change | small | 10 | slow-method-fails |
| 029 | Astra | change | medium | 1 | non-ascii-malformed |
| 030 | Opus | change | large | 8 |  |
| 031 | Astra | repair | small | 3 | shared-callers |
| 032 | Opus | repair | medium | 2 |  |
| 033 | Astra | repair | large | 6 |  |
| 034 | Opus | new | small | 8 |  |
| 035 | Astra | new | medium | 5 | cancel-cleanup |
| 036 | Opus | new | large | 7 |  |
| 037 | Astra | change | small | 6 |  |
| 038 | Opus | change | medium | 10 |  |
| 039 | Astra | change | large | 2 | slow-method-fails |
| 040 | Opus | repair | small | 9 | shared-callers |
| 041 | Astra | repair | medium | 1 |  |
| 042 | Opus | repair | large | 3 | non-ascii-malformed |

### Paired runs

Use the [same limits, model, effort and cache policy](#how-agents-work) as in
round four. Build each commit with `cargo build --release --locked` on Linux amd64
with Rust 1.97.0. Give each agent just its compiler, guide and two reference files.

| Commit | SHA-256 of the compiler |
| --- | --- |
| `560dec1` | `95f996aeffd55ff530b26fd2131601e48a2c4f3c87b64d38b9fd627107ca8126` |
| `1c09b89` | `2c4cdb1d3fb7c092e1aabd1fbed82ccee2846b5f1d229bd3cbaad7fea810c591` |

Make three passes in shuffled order. In each pass run both versions back to back
on each family in fresh sessions from the same files, with no later change. Use
seed 45 separately to shuffle which version starts. Alternate within each family
on later passes. The old version starts 14 times and the new one 13.

Allow $3 and 3,000 further requests for the 54 sessions, including the setup probe
and retries. [Resume](../eval/README.md#run) whole pairs only, charging interrupted
ones to the budget. A session at its time, token or reply limit counts as usual.
Without all 27 pairs there is no decision.

### What counts as an improvement

Divide each version's total first-attempt spend, failures included, by the number
of programs passing every case. Give each attempt equal weight.

- **Better** if the new version costs at least 15% less per complete program and
  completes at most one fewer of the 27 attempts.
- **Worse** if the old version meets the same rule.
- **Undecided** otherwise, including an undefined price. This leaves open a gain or a loss.

Show both prices and completions per family, then how the overall ratio changes
when leaving each family out. Also show the spend strictly before the first reply
that changes a source file, counting all spend when no edit happens. Count attempts
with no edit and those that already pass after the first command that edits source,
including scratch files. These counts help explain a result and never decide it.

The plan was that two fresh authors then get slots 034–042 after "better" or "undecided".
The run was [undecided](research/version-run.md), and we
[changed that](research/version-run.md#what-we-change-in-the-plan). The slots stay for a
comparison with a new rule.

## Does an early working draft save work?

[Results and data](research/early-draft.md) from January 1, 2027. The plan below was fixed before the run.

In the [nine-task comparison](research/version-run.md), 20 replies of at least
10,000 output tokens used 412,192 of the 631,257 output tokens spent before the
first editing reply. Could the agent save work by trying part of its program?
Test one sentence immediately below the title in the guide in the prompt.

> For a large change, write and check one working part before planning the rest.

Use the shipped guide as the control. Both groups get the same task, starting files,
references and compiler, including the same output of `sugu guide`. Freeze them at
`d4dd7f3`. The [release build](#paired-runs) has SHA-256
`0df189fc8ed92a979ba77856a2ef9dc34635b2b6c11bceba4a0c2aaa575fc90b`.

We have studied all 33 public families. The sentence gives no advice specific to
any of them, and both groups use the same compiler. That makes these tasks useful
for deciding what goes in the guide. Confirm any saving on fresh tasks before
quoting its size outside this experiment. Keep slots 034–042 unused.

### Two passes

Use Haiku 5.5 at medium effort and the [same limits and cache policy](#how-agents-work).
In each pass shuffle all 33 families and give each guide one fresh session per family,
back to back. No later changes. Use seed 45 for the task order and a separate shuffle
with seed 45 to assign who goes first. The control starts 17 pairs in the first pass.
Reverse each pair in the second, so both guides go first once on every task.

Allow $6 and 6,000 further requests including setup and interruptions. Repeat both
attempts of an interrupted pair, charging the interruption to the budget. Reaching
the reply, token or time limit counts as usual. All 66 pairs are needed for a decision.

### Decision about the sentence

Include the whole spend on every attempt, even failures. For each family, average the
two log ratios of spend (with the sentence divided by control) and the two differences
in completion (with the sentence minus control, 1 for a complete program and 0 otherwise).
Give the 33 families equal weight. For each mean, divide the sample standard deviation
across families by √33 to get its standard error.

- Use the mean log ratio plus and minus 2.037 standard errors for a 95% Student interval.
  Exponentiate all three numbers to get the geometric mean ratio and its interval.
- Use the mean completion difference plus and minus 1.694 standard errors for a 90%
  Student interval. These intervals are approximate, especially with few failures.

**Better** requires all three conditions.

1. The geometric mean ratio is at most 0.95 and its upper limit is below 1.
2. Total spend divided by the number of complete programs falls too.
3. Completion drops by at most 5 percentage points and the lower limit is above
   −10 percentage points.

**Worse** means the same rule holds with the guides reversed. Otherwise the result
is **undecided**, including when either price per complete program is undefined.

Separately, show total spend, completions, price per complete program and completions
by position in the pair. Count replies and output tokens strictly before the first
reply that edits source. Count all of them if no edit happens and report how often
that occurs. Show this both including and ignoring commands that only add exact
copies of existing source files. These counts help explain a result and never decide it.

If better, add the sentence to the guide. Every later comparison of languages gives
it to all languages or none. If worse or undecided, leave it out and don't try
other wordings on these tasks.

### Why two passes

The [offline simulation](../eval/calibrate_draft.py) draws whole pairs within each
task from the public results, flips a coin to assign sides and repeats 20,000 times
with seed 45. On the first 24 tasks it pairs round four's two ordinary Sugu builds.
On the other nine it includes all three pairs and the ten extra pairs on task 030.

With no saving, the 95% spend interval missed 1 in 4.6% of simulations on the first
24 tasks. Across all 33 with two passes, the rule said better in 1.7% and worse in
1.8%. Cutting one side's spend by 20% without changing completion gave better in
55.3% with one pass and 83.9% with two. As a stress test we independently reversed
each attempt's completion status with 4% probability. Two passes then gave better
in 66.6%. This illustrates the rule. We have only one observed pair on each of the
first 24 tasks, and future attempts could vary more.

## Does a worked example save work?

[Results and data](research/guide-example.md) from January 2, 2027. The plan below was fixed before the run.

Across round five and the effort comparison, 54 of 99 medium-effort Sugu
attempts had at least two replies of 4,000 output tokens or more through
the first edit. Rust had 21. In 52 of those 54 Sugu attempts the agent
consulted reference material between the first and last long replies.
In eight exploratory sessions on four tasks, we saw Sugu agents work
out how to read mixed JSON, change nested arrays and pass borrowed state
between functions. Would showing all three together save more than the
extra input costs?

Use the [round-five compiler](#round-five) `519548a` and its references,
with [temporary files kept for one attempt](#how-agents-work). In the
prompt only, compare the shipped guide with the same guide plus
[one example](../eval/guide-example.md) after the paragraph on `json#decode`,
before the cookbook link. The guide with the example has SHA-256
`0bb1f40f722cf007a4541c4e51286baf1bf907ae2bec1bc12eb55ee018eb4f9e`.
Both agents get the original guide from `sugu guide`.

Run Haiku 5.5 at medium effort in Sugu only, with the [same two passes](#two-passes)
and [decision rule](#decision-about-the-sentence) as for the early draft
experiment. Substitute the example for the sentence. Check all 22 starters
first. Allow $6 and 6,000 requests above the existing count, including setup
and interruptions. All 66 pairs must finish. Include the price of the example
and failed attempts. Ship the example only if the result is **better**.
Otherwise leave it out and don't try variants on these tasks.

Report two additional observations for each guide. Neither decides the result.

- Count output **through** the first reply that changes source, including that
  reply. Ignore commands that only add exact copies. If nothing else changes,
  count the whole attempt. Report mean output tokens per attempt, how many
  attempts have at least two long replies, and mean tokens in the second and
  later long replies per attempt, counting zeroes. We chose the 4,000-token
  threshold after seeing the exploratory sessions and fix it before this
  comparison. A long reply can include a whole program. Its length can't tell
  us whether the agent planned twice.
- Show spend, completions and price per completion by input format. The
  example uses JSON, as do 30 tasks. Only three read plain text.

This tests the whole example on a familiar mix. It cannot say which part
helped. Confirm any saving on fresh tasks before claiming it elsewhere.

Claude Opus 5.6 and GPT-6.3 Astra agreed on the example and plan.

## Does lower effort help Sugu more than Rust?

In round five, eight of Sugu's ten failed first attempts used all 60,000
output tokens without changing a source file. Rust had one such attempt.
Does Haiku finish more programs or spend less if we turn its effort down?
Measure the effect of this setting in **both languages**. A change in the
agent's behaviour can't tell us what it was thinking or how much the
language itself has improved.

### One pass, four attempts per task

Use the [round-five compiler, tools, starters and prompts](#round-five)
and [session limits](#how-agents-work). Check the contracts of all 44
starters. Run Haiku 5.5 on each of the 33 public families once at medium
effort and once at low effort in each language. All 132 attempts start
fresh. Leave out later changes and all results from earlier experiments.

Shuffle the tasks with seed 45. On each task run Sugu and Rust in parallel,
and the two efforts back to back in each language. Both languages start
with the same effort. Separately shuffle the sorted task names with seed
45 and alternate which effort goes first, starting with medium (17 tasks).
Keep the same cache policy for both. Report completion by position.
Save each command's output with the same cutoff the agent gets, so we
can see which diagnostics came up while testing.

Allow **$4** at list price and 6,000 requests above Haiku's existing count,
including the setup probe, interruptions and outstanding reservations. Use
the [usual interruption rules](#budget-and-interruptions), repeating all
four attempts on the interrupted task. Publish whatever happens. Only a
complete run with the planned setup and defined prices gives a decision.

### Comparing the two effects

In each language apply the [early draft rule](#decision-about-the-sentence)
with low effort in place of the extra sentence and medium as the control.
There is one pair per task. Count the full cost of failures. Report total
spend, completions, price per complete program and attempts that ran out of
output tokens. Count replies and output tokens strictly before the first
[edit beyond copying](#where-the-money-goes). Count the whole attempt if
there is no edit and show how often this happens.

The main question is how much more or less the setting helps in Sugu.
For each task subtract Rust's log spend ratio (low divided by medium)
from Sugu's. Use the same Student intervals across the 33 differences.
Exponentiate the mean and its 95% and 90% limits. A ratio below 1 means
that turning effort down reduced Sugu's spend relative to Rust's. Also
report a 90% interval for the difference between the two changes in
completion, in percentage points.

| Result | Next step |
| --- | --- |
| Low is better in Sugu, the ratio is at most 0.95, its 95% upper limit is below 1 and Sugu's price per complete program divided by Rust's falls | Inspect matched attempts for what takes extra work in Sugu. |
| The same holds with the languages reversed | Inspect the Rust gains before attributing the difference to Sugu. |
| Low is better in both languages and the 90% interval lies wholly inside [0.95, 1/0.95] | Report both settings in later comparisons. |
| Low is worse in both languages | Keep medium. |
| Anything else | Unresolved. Keep medium. |

If low is better in neither language, look next at missing library support.
An uncertain result leaves open whether the agent spends too long before
editing. No outcome starts a second pass or a blind run.

## Round five

What does a complete program cost today, and where should we look next? Run
**all 33 public families twice** in Sugu, Rust, TypeScript and Python. Show the
original 24 and the added nine separately as well as together. We studied these
tasks while changing Sugu. A difference from round four can't tell us what
effect the seven changes had.

Use Haiku 5.5 at medium effort, the [usual limits](#how-agents-work) and the
ordinary prompts, with Sugu's guide as shipped. Use Sugu `519548a`, built with
`cargo build --release --locked` on Linux amd64 with Rust 1.97.0. The compiler's
SHA-256 is `89294d863c2bc85d35449689ae604b4af9fb151b103c8892f122b395909e6d81`.
Take both reference files from the same commit.

Keep the Sugu starters written for the older compiler. They repeat `&` and often
read JSON rows by position. We chose some new features after reading that code.
Older examples might help an agent or give it more to change. Check that each of
the 22 starters in each language fails exactly the cases its contract lists.

Shuffle tasks in each pass and languages within each block with seed 45. Give
every first attempt a fresh agent for the later change, even if the first agent
left nothing. The 66 blocks make 528 sessions. Allow 22,000 requests above Haiku's
existing count and **$15** at list price including the probe, interrupted blocks
and outstanding reservations. Use round four's [interruption rules](#budget-and-interruptions).
Publish whatever happens. A missing, duplicate or interrupted attempt, a changed
setup or an undefined price gives no decision.

### Where the money goes

The main measure is still Sugu's price per complete first attempt divided by
Rust's. Include failures. Use [round four's two estimates](#deciding-whether-to-run-72-families),
giving each kind and size combination equal weight first, then pooling families.
For each 95% practice interval, resample whole families 10,000 times with seed
45, keeping both passes and all languages together.

Split first-attempt spending into four parts. Put **all spending on failed
attempts** in the first part. Split successful attempts into replies **before
the first edit**, **the editing reply itself** and **all later replies**. An
edit is a change to the language's source files observed after a shell command.
Ignore commands that only add exact copies of existing source. Count the entire reply
that first edits, even when it runs several commands. If nothing changes beyond
copies, count every reply as before editing.

For each language divide each part by the same number of complete programs,
weighting costs and completions alike. Subtract Rust's cents per completion
from Sugu's in each part. The four differences add up to the price gap. This
counts the cost of lower completion at what the failed attempts spent.
Separately, show output tokens before, during and after the first edit across
**all** attempts and count attempts without an edit.

### What to work on next

Use the full 33 families. Both practice intervals must give the same answer,
and it must hold after leaving out any one family and repeating both estimates.

| Both 95% intervals | Next step |
| --- | --- |
| Wholly above 1.15 | Inspect matched examples from the part with the largest extra cost in Sugu under equal cell weights. Keep ties together. |
| Wholly below 1/1.15, or both wholly inside [1/1.15, 1.15] | Stop working on first-attempt cost on these tasks. Study later changes and the working cases they break. |
| Anything else, including a change when one family is left out | Unresolved. Get fresh public families before trying another pass or prompt. |

Report [round four's forecast](#deciding-whether-to-run-72-families) separately.
It says whether 72 families look precise enough. Opening the blind set remains
a separate decision.

## Round four

Run **all 24 public families twice**. That gives every combination of kind and size at
least two families. Leave the earlier rounds separate. Use Haiku 5.5 at medium effort and
Sugu `560dec1`, the compiler in `c8909e9`. The compiler and the setup both changed,
so a difference between rounds can't tell us what the compiler change did.

The limits [above](#how-agents-work) stay. Grade what the agent left, even at the limit.
Show how many sessions ran out of output tokens and how many of those passed, by language
and stage. The later agent gets whatever the first one left, possibly nothing. TypeScript's
`npx` can use the installed compiler and fails immediately for missing packages. The machine
can do ordinary work during the run, so times aren't comparable to a quiet machine.

### Deciding whether to run 72 families

Give each of the nine cells equal weight. Within each, average first-attempt spend and
the share complete across all families and both attempts. Divide mean spend across cells
by mean share complete across cells, then divide Sugu's price by Rust's.

Use the [round three rules](#what-to-spend-next) for the 95% intervals, the factor of
1.15, stopping and leaving out one family at a time. Change how we sample.

- For the practice interval, draw as many families as each cell contains, with replacement
  inside that cell. Keep both trials and all languages together. Weight cells equally again.
- For the forecast, draw eight families per cell with replacement. Pick one trial at
  random per draw, keeping all four languages together. Quote the mean and 95th percentile
  of spend across both stages, and what concurrent requests can reserve.
- Repeat both calculations drawing from one pool, where every family is equally likely
  as in round three. Use 10,000 draws and seed 45 throughout.

With just two or three families in a cell, drawing inside it understates how much
families vary. Pooling lets the mix vary more than it will in the real run. **Require
both methods to agree** before running or stopping. Each uses its own observed ratio,
completion rates and intervals. Require the same decision after leaving out any one
family. Otherwise get more public data.

### Does looking things up first help?

On the first trial of each of the 15 families new to this round, give a second Sugu agent
the same starting folder in a fresh session. Change only the start of the user message.

> Check unfamiliar syntax and library calls before planning your solution.

Run the pair in Sugu's slot, in an order drawn separately with seed 45 in task number
order. Use the same cache policy for both. They can share the tools and guide prefix.
The extra sentence goes first nine times. Report each arm's mean spend by position.
Only the ordinary attempt gets a later change or enters the language comparison.

Give each pair equal weight. Count **all** first-attempt spend in each arm, including
failures and the sentence, and divide by the number complete. Try the sentence again on
independent tasks only if it saves at least 15% with at least as many complete programs.
An undefined price or an incomplete set of pairs gives no decision. Keep this one wording
throughout. Don't change Sugu's guide from these results.

Also count sessions with at least two replies over 10,000 output tokens, and report
the first reply whose commands changed a source file, including scratch files.
A drop in long replies can't tell us what the agent was thinking.

### Budget and interruptions

48 blocks plus 15 extra attempts make 399 sessions. Expect about $6.90 at list price,
stop at $10 including the setup probe, and allow 16,000 requests above the model's
existing ledger count. A budget shortfall stops the decision.

Time spent on rejected requests and retry delays doesn't count against the agent. Allow up
to eight tries per reply and five minutes of retry time per session. A lost reply might
have cost money. Charge its full reservation, interrupt the whole block and start no
new block. Do the same for an exhausted retry allowance. After an interruption,
`compare.py --resume FILE` checks the setup, carries forward whole blocks and charges
all previous attempts and outstanding reservations. Repeat the interrupted block in all
four languages. Keep the interrupted file. Give only the newest file to `forecast.py`.

## What to spend next

These are the rules fixed before round three. Its [results](research/build-pilot.md#round-three)
led to [round four](#round-four).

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
