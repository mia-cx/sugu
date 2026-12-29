# Do agents build better software with Sugu?

> **Status:** Proposed on 2026-12-29 by GPT-6.3 Astra and Claude Opus 5.6 for
> [#45](https://github.com/mia-cx/sugu/issues/45). The pilot runs after stage 2.
> The full run needs Mia's approval of its cost.

Agents build the same things in several languages, from many different prompts, and
every result is measured the same way.

## What is measured

| Measure | How |
| --- | --- |
| Cost per finished task | All spending, failed attempts included, divided by the results that were fully accepted. Dividing by attempts would reward giving up. |
| Time to finish | Until the hidden checks first pass, kept apart from when the agent says it is done. Model, build, test and waiting time are split. |
| Completeness | A list of requirements with weights, written before any run. Each counts once, however many tests it has. "Fully complete" is reported separately. |
| Speed and memory of the result | Only between correct solutions, on the same data, with optimised builds. |
| Compile time | From nothing, and after a small edit. |
| Breakage later | A follow-up change to the finished work, and what it breaks. |
| Help needed | How often a person had to step in. |
| Reach | The share of tasks possible without the host filling a gap in the language. |

There is no overall score. One number would hide which of these Sugu wins and loses.

## Languages

Sugu, Rust, TypeScript and Python, and C or Go where a task suits them.
**Blood** too, as a second language that models know less well. If Sugu and Blood
both trail Rust, unfamiliarity is one possible explanation. Blood also differs in
its libraries, tools and design, so it can't prove it.

Two comparisons are kept apart:

- **Same building blocks.** Whatever a language lacks is supplied to all of them in
  the same form. This compares the languages.
- **As people really use it.** Ordinary, pinned libraries are allowed. This compares
  the products, and shows what Sugu's missing library costs.

## Tasks

- **Pilot:** six. Two new programs, two changes to working code, and two repairs where
  the agent has to find the cause.
- **Full run:** 60 to 100, covering text handling, data transformation, state and undo,
  scheduled work, calls to a host, and later interfaces.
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

Both sets cover the same kinds of tasks and aim for the same difficulty. A large gap
between their scores needs an explanation: Sugu may be tuned to the practice set, or one
set may be harder. Languages that weren't tuned show which.

## Keeping it honest

- **Everything is frozen first:** the compiler, tools, scoring and budgets, and then the
  eval tasks are opened.
- **Used eval tasks move to the practice set.** New ones replace them.
- **Rewordings of one task count as one,** so a hundred versions of a question can't pass
  for a hundred tasks.
- **No choosing a winner halfway.** The number of runs is fixed in advance, and a result
  that could go either way is reported as undecided.

## How agents work

The same models at the same effort, with the same sandboxed shell, editing, search,
compiler and tests, and no network. Every language comes with local documentation. Sugu's
short reference is counted in its cost, with cached tokens shown separately. The order of
runs is random, and each starts from a clean copy.

## Size and cost

- **Pilot:** 6 tasks, 3 languages, 2 models and 2 attempts each, so 72 runs, plus 24 with
  Blood. Limits on cost, tokens, tool calls and time are set beforehand.
- The pilot shows what a run costs and how much results vary. From that comes the price of
  a full run that can detect a difference worth having, such as 15% in cost or 10
  percentage points in completion.
- More tasks are worth more than more repeats of the same task.

## When

| After | Tasks that become possible |
| --- | --- |
| Stage 2 | The pilot, on programs that work in memory, with input and output supplied |
| Stage 3 | Images, host calls, permissions and cancelling |
| Stage 4, the web prototype | Interfaces with real input and undo, and the full comparison |

## Open

Who writes and keeps the eval set. It can't be Claude Opus or GPT-6.3 Astra, because both
build Sugu. It also can't live in this repository, which agents read and which is public.

- **Proposed:** an independent evaluator in a separate private project, which sees only
  the published language reference and the harness. It writes the tasks and hidden checks,
  runs them, and shares only totals until the tasks retire.
- **If nobody independent can do that:** draw real briefs that were published after
  Sugu's version was frozen, so nobody could have prepared for them.
