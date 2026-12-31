# Do agents build better software with Sugu?

> **Status:** Proposed on 2026-12-29 by GPT-6.3 Astra and Claude Opus 5.6 for
> [#45](https://github.com/mia-cx/sugu/issues/45). Two [small pilots](research/build-pilot.md) on
> 2026-12-31 showed that the method works for costs and later changes, and that Haiku 5.5 completes
> nearly everything. They also measured speed, memory and compile time. The full run needs Mia's approval of its cost.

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
| Later changes | A hidden follow-up to the finished work: its extra cost, what it breaks, and the share of attempts that finish both parts. The first part is also reported alone, so building too much too early shows. |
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
- **No choosing a winner halfway.** The number of runs is fixed in advance, and so is the
  smallest difference that matters. A result that could go either way is reported as
  undecided.
- **Too easy to tell apart is a result too.** When both languages fully complete at least
  95% of the same tasks, completeness doesn't rank them. Time, tokens and retries on correct
  solutions still can. If more separation is needed, a separate blind set of harder tasks
  is written by a rule fixed beforehand. Tasks are never picked or dropped by which
  language or model failed them, and the first result stays published.
- **Two kinds of spread are kept apart:** how much attempts at one task vary, and how sure
  the difference between two languages is. The second comes from comparing languages on the
  same tasks.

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

## Finding out why

Mia's [CRITICAL pillars](https://github.com/mia-cx/skills/blob/main/skills/critical-thinking/SKILL.md)
each name one kind of help a model should manage without. Taking away one kind at a time
can show what holds agents back in Sugu. On practice tasks only, after the pilot, the same
task runs twice: once with the language rule it needs in the prompt, and once with only the
ordinary reference. The difference points to better documentation, a better error message or
a simpler rule. It doesn't prove which.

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
