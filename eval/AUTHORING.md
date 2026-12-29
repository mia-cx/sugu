# Writing eval tasks

Rules for whoever writes tasks for the [comparison of languages](../docs/eval-plan.md).
The practice set and the blind set follow the same rules and the same mix, so their
scores can be compared.

## Who may see what

| | Practice set | Blind set |
| --- | --- | --- |
| Lives in | [`eval/practice/`](practice/) in this repository | A private repository of its own |
| Written by | Its own two agents | Two other agents |
| May be read by | Everyone | Its authors, and whatever runs the eval |

**If you work on Sugu, never open the blind set,** including its issues, commits, agent
threads and logs. Its authors report counts and problems with these rules, never what a
task is about. If you see a blind task by accident, say so, and it retires.

Authors of the blind set may read the practice set, to avoid writing the same task twice.
They read nothing else about how Sugu is built.

## One task

```text
NNN-short-name/
  brief.md           what the agent is asked to do
  task.json          kind, area, size, requirements with weights, limits
  start/             working or broken code to begin with, for changes and repairs
  cases/             input and expected output, hidden from the agent
  followup.md        a later change to the finished work
  followup-cases/
  solution/          a reference solution, hidden from the agent
```

- **The brief names no language,** library or language feature, and says nothing that only
  makes sense in one. It gives two or three examples and everything a solution must do. A
  careful reader never has to guess what a hidden check wants.
- **Write briefs the way people ask.** Vary them: a tidy specification, a rambling
  request, a bug report, a short message. The required outcomes are always in there.
- **Requirements** are outcomes someone would notice, each with a weight from 1 to 3.
  Three to ten per task. Every case names the requirement it checks.
- **Input and output are plain text or JSON,** in memory, with no files, network, clock or
  randomness. The harness supplies input and output for languages that lack them.
- **Whole numbers unless decimals are the point.** Then the brief states the precision.
  Numbers stay within 32 bits unless large ones are the point.
- **Cases** cover ordinary use, edges, bad input and failure halfway. At least a third are
  not hinted at by the examples.
- **`start/` and `solution/` are in Python,** as the common version that others are
  translated from. Use only the standard library and plain code: functions, records,
  lists and dictionaries.
- **`followup.md`** asks for a realistic later change that can break the first version.

## The mix

Kinds: about a third each of **new** programs, **changes** to working code, and **repairs**
where the cause has to be found.

Sizes, by the reference solution: about a third each of **small** (up to 60 lines),
**medium** (60 to 200) and **large** (200 to 600, in several files).

Areas, spread evenly:

1. Text: search, layout, comparing
2. Reading and writing formats
3. Reshaping data: grouping, joining, summarising
4. Numbers, money, dates and units
5. State with undo, history or merging
6. Rules and games
7. Queues, scheduling and limits
8. Pixels, grids and geometry
9. Resources that must be opened, shared and released exactly once, with failures
10. Interface logic without a screen: selection, forms, layout

Avoid famous exercises such as FizzBuzz, well-known puzzle sites and textbook problems.
Agents have seen the answers.

## Before a task counts

1. The reference solution passes every case, and the follow-up solution passes its own.
2. Three plausible wrong solutions each fail at least one case. Record which.
3. Somebody else, on a different model, solves it from the brief alone. Where their answer
   differs, either the brief was unclear or a case is wrong. Fix it, and record it.
4. No case checks something the brief doesn't say.
