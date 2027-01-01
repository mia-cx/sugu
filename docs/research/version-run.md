# Did three changes make Sugu cheaper for agents?

**Undecided.** On nine fresh tasks a complete program cost Haiku 5.5 about the same in both versions of
Sugu: 2.16 cents before and 2.20 cents after. The [rule](../eval-plan.md#what-counts-as-an-improvement) was
fixed before the run, January 1, 2027.

Studying [24 public tasks](build-pilot.md#round-four) led to three changes. `input#all()` reads the input
unchanged, `main.sg` can stand for its folder, and a borrowed parameter goes on to a reader without another
`&`. We chose them by looking at those tasks, so only new ones can say whether they help.

## The result

Nine tasks, one for each kind and size, three times with each version. An attempt has 40 replies, 60,000
tokens and 20 minutes.

| | `560dec1`, before | `1c09b89`, after |
| --- | ---: | ---: |
| Programs that meet every requirement, of 27 | 27 | 24 |
| Cents for each complete program, failures included | 2.161 | 2.203 |
| Cents for each attempt | 2.161 | 1.958 |
| First drafts that already passed | 10 | 13 |
| Replies for each attempt | 11.6 | 9.3 |

"Better" needed a price at least 15% lower, with at most one program fewer. Leaving out any one task doesn't
change the answer.

| Task | Complete of 3, before | After | Cents per complete, before | After | Cents before the first edit, before | After | Price ratio without this task |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [`025-island-launch`](../../eval/practice/025-island-launch/brief.md) | 3 | 3 | 0.89 | 0.75 | 0.28 | 0.29 | 1.039 |
| [`026-pellet-round`](../../eval/practice/026-pellet-round/brief.md) | 3 | 3 | 2.53 | 2.72 | 0.94 | 1.00 | 1.006 |
| [`027-reef-wall`](../../eval/practice/027-reef-wall/brief.md) | 3 | 3 | 3.67 | 3.53 | 1.10 | 1.04 | 1.021 |
| [`028-card-tray`](../../eval/practice/028-card-tray/brief.md) | 3 | 3 | 1.51 | 0.97 | 0.23 | 0.27 | 1.061 |
| [`029-proof-strip`](../../eval/practice/029-proof-strip/brief.md) | 3 | 3 | 1.52 | 1.62 | 0.73 | 0.67 | 1.020 |
| [`030-hall-floor`](../../eval/practice/030-hall-floor/brief.md) | 3 | 0 | 4.71 | — | 2.55 | 2.41 | 0.915 |
| [`031-hide-count`](../../eval/practice/031-hide-count/brief.md) | 3 | 3 | 0.54 | 0.69 | 0.29 | 0.22 | 1.023 |
| [`032-prop-sheet`](../../eval/practice/032-prop-sheet/brief.md) | 3 | 3 | 2.75 | 2.31 | 0.90 | 0.65 | 1.048 |
| [`033-bell-regatta`](../../eval/practice/033-bell-regatta/brief.md) | 3 | 3 | 1.35 | 0.89 | 0.52 | 0.22 | 1.056 |
| All | 27 | 24 | 2.16 | 2.20 | 0.84 | 0.75 | 1.019 |

The ratio is the newer version's price divided by the older one's. "Before the first edit" is for one attempt,
up to the last reply before a source file changes. A backup copy counts as a change too, so it's rough. One
attempt with the newer version never changed a file, and none with the older one.

**All three incomplete programs belong to `030-hall-floor`,** a large change. All six attempts at it used up
their 60,000 tokens. With the older version the program was complete by then, with the newer one it wasn't.

| Attempt with the newer version | What was left |
| --- | --- |
| First | One case of 25 fails: fixtures outside the room aren't reported when a door is wrong as well |
| Second | The program as it was at the start. One reply took 54,587 tokens |
| Third | Half a rewrite. `main.sg` still uses a file that's gone |

The older version's three solutions pass unchanged with the newer one. So nothing points at the compiler, but
three attempts can't rule out the guide, or chance.

### Ten more pairs on that task

Nine other tasks couldn't have answered that, so we asked it directly, with a
[rule published first](https://github.com/mia-cx/sugu/issues/45#issuecomment-8271405963): if the newer version
completes at least 4 fewer of 10, look for the cause before shipping anything else.

| `030-hall-floor`, ten new pairs | Before | After |
| --- | ---: | ---: |
| Complete | 5 | 6 |
| Cents for each attempt | 4.30 | 4.30 |
| Attempts that used up their tokens | 10 | 10 |

**The split didn't repeat.** The first comparison stays undecided, and these ten pairs aren't part of it.
[One row for each attempt](version-run/hall-floor.csv).

**Another pattern turned up that we can't explain.** Whoever went second in a pair completed 9 of 10, and whoever
went first 2 of 10. Each version went first five times, so this doesn't favour one of them. We looked for a way
in which the second agent could see something of the first, and found none: every command gets a new file system,
and every attempt a folder of its own. We saw no comparable gap elsewhere: in the 27 pairs of the main run, 25
programs of those who went first and 26 of those who went second were complete. We noticed this only afterwards,
so it may be chance.
Taking turns stays part of every comparison.

In the [early draft experiment](early-draft.md) we found that a backup folder could
make a working program fail to compile. We checked these ten pairs again. In pairs
5 and 8 the agent going first left a copy of the starting program in a subfolder.
Removing just the backup made both programs pass. That would give 6 and 7 completions
by version and 4 and 9 by position. The original scores stand.

## What did change

This part wasn't in the rule. It explains, and decides nothing. We ran all 575 commands again to see the
errors that agents saw.

| | Before | After |
| --- | ---: | ---: |
| "pass the folder", for a program of several files | 19 errors in 10 attempts | 1 in 1 |
| A missing `&` or `&mut` | 41 in 10 | 47 in 8 |

- **The newer version spent less in 18 of 27 pairs.** The geometric mean of the 27 ratios, new divided
  by old, is 0.91. Drawing the nine tasks again 10,000 times puts the middle 95% of that mean between 0.80 and
  1.04, so it could be chance.
- **Agents use the shorter form.** 15 of the 27 final programs pass a borrowed parameter on without `&`, 77
  times in all.
- **The missing marks that remain are of another kind.** About 38 of the 47 are a `&mut` parameter that goes
  on to a function that changes it. 30 of them come from the three attempts at one task, so this looks like one
  misunderstanding. The mark stays, because it shows every place where something can change.
  The guide now [says so with a pair of examples](https://github.com/mia-cx/sugu/pull/352).

## What we change in the plan

The plan said that nine more tasks would follow after "undecided". We decided against that, in public and
[before the next run](https://github.com/mia-cx/sugu/issues/45#issuecomment-8271405963).

Nine other tasks can't tell whether the split on `030` repeats. In the resampling below, most draws also left
the question open. We drew nine tasks from these nine, with whole pairs, 10,000 times:

| If the newer version's spend were | Better | Worse | Undecided |
| --- | ---: | ---: | ---: |
| as measured | 6% | 14% | 80% |
| another 10% lower | 24% | 5% | 71% |
| another 20% lower | 35% | 1% | 64% |
| another 30% lower | 36% | 0% | 64% |

That's a check of how sensitive the rule is, and no prediction. Any draw that contains `030`, about 65% of
them, loses at least three programs, so it assumes that the split repeats. Real new tasks would also
balance kind and size.

The [next comparison](early-draft.md) tested one sentence across all 33 public tasks
with a new rule.

## How the tasks were made

Two fresh authors, Claude Opus 5.6 and GPT-6.3 Astra, wrote them from a
[table drawn in advance](../eval-plan.md#public-tasks). They were told that one language had changed, but not
which one or how. Their sessions did open in a checkout of Sugu, from before the changes. A fresh session of the other model solved each task from its request alone, and each author tried to
break the other's. 45 plausible wrong programs got past the first cases, and 31 more cases catch them all.
A third fresh session wrote the starting programs in Sugu.

## What this can't say

- Every input is one line of JSON. So the run can't show what `input#all()` is worth where line ends matter.
- The starting programs repeat `&` on borrowed parameters, because the older version needs it. Agents who copy
  that style use the new form less. We don't know which way that moves the price.
- The three changes came together, with a new guide. Nothing here separates them.
- It says nothing about Sugu against other languages.

## How it was measured

The run used commit [`71df4b9`](https://github.com/mia-cx/sugu/blob/71df4b9/eval/versions.py). Both compilers were
built twice from clean checkouts, with the same bytes. Each agent saw only its own compiler, guide and
reference. The versions took turns at going first. After 20 minutes the connection dropped once. That pair
was charged and repeated. This run cost at most $1.18 at list price, and the ten extra pairs $0.86.

GPT-6.3 Astra wrote the harness, and Claude Opus 5.6 ran it. Astra then graded all 54 programs and 53 drafts
again with the same results, and the 20 programs of the extra pairs, and matched every charge with the journal. It wrote down its reading of the failures
before it saw Claude's. [One row for each attempt](version-run/runs.csv).
