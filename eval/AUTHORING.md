# Writing eval tasks

Rules for whoever writes tasks for the [comparison of languages](../docs/eval-plan.md).
The practice set and the blind set follow the same rules and the same mix.

## Who may see what

| | Practice set | Blind set |
| --- | --- | --- |
| Lives in | [`eval/practice/`](practice/) in this repository | A private repository of its own |
| Written by | Its own two agents | Two other agents |
| May be read by | Everyone | Its authors, and whatever runs the eval |

**If you work on Sugu, never open the blind set,** including its issues, commits, agent
threads and logs.

Authors of the blind set:

- **Report counts only:** how many tasks are written, checked and rejected, and problems
  with these rules. Never a name, topic, file name, commit, log, failed input or
  measurement of one task.
- **Read nothing about how Sugu is built.** They open the practice set once, after their
  own tasks are finished, to find and replace overlapping ones.
- **Freeze the set before it is used.** A committed list holds a checksum of every file.

A blind task that anybody who works on Sugu has seen is retired.

## One task

```text
NNN-short-name/
  brief.md            what the agent is asked to do
  task.json           family, kind, area, size, requirements with weights, limits
  contract.md         changes and repairs: what the code does now, and what is wrong with it
  cases/              input and expected output, hidden from the agent
  followup.md         a later change to the finished work
  followup-cases/
  oracle/             a reference solution in Python, hidden from the agent
  followup-oracle/    the same after the follow-up
  start/python/       changes and repairs: the code to begin with
  mutants/            plausible wrong solutions, and which cases catch each
```

- **The brief names no language,** library or language feature, and says nothing that only
  makes sense in one. It gives two or three examples and everything a solution must do. A
  careful reader never has to guess what a hidden check wants.
- **Write briefs the way people ask.** Vary them: a tidy specification, a rambling
  request, a bug report, a short message. The required outcomes are always in there.
- **Requirements** are outcomes someone would notice, each with a weight from 1 to 3.
  Three to ten per task. Every case names the requirement it checks.
- **Input and output are plain text or JSON,** in memory, with no files, network, clock or
  randomness. The harness supplies input and output for languages that lack them. Text is
  compared exactly, except for one newline at the end. JSON is compared by value: the order
  of an object's keys and the spacing don't matter, the order of a list does.
- **Whole numbers unless decimals are the point.** Then the brief states the precision.
  Numbers stay within 32 bits unless large ones are the point.
- **Cases** cover ordinary use, edges, bad input and failure halfway. At least a third are
  not hinted at by the examples.
- **`oracle/` only decides what is correct.** No agent sees it and nothing is translated
  from it, so no language has to follow the shape of a Python program.
- **`contract.md` fixes the starting point** of a change or repair: the behaviour to keep,
  the exact defect or missing part, and the cases that must pass and fail at the start.
  Each language gets a natural starter of its own, and all of them must fail exactly the
  same cases. Authors write the Python one.
- **`followup.md`** asks for a realistic later change that can break the first version.
  Write it before anyone solves the task, and keep it hidden until the first part is done.
  The old cases still run afterwards, except those listed as replaced by the new request.
  Some follow-ups should be easy only if the first version stayed simple, others only if it
  was built to be extended. The brief never hints at which.
- **Tasks that share an idea share a `family`** in `task.json`. A family stays within one
  set and counts as one task in the results.

## The mix

Kinds: about a third each of **new** programs, **changes** to working code, and **repairs**
where the cause has to be found.

Sizes, about a third each. Judge by what the request touches. The line counts are a rough
check of the oracle.

- **Small:** one behaviour, up to 60 lines.
- **Medium:** a few behaviours that affect each other, 60 to 200 lines.
- **Large:** several parts that must agree, 200 to 600 lines in several files.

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

Each set also has, spread over the areas, at least two tasks with each of these:

- A changed function that several callers depend on
- Work that is cancelled partway and must clean up, at a scripted step
- Text beyond ASCII, and malformed input
- Input large enough that a slow method fails a stated limit

Time, cancelling and resources are numbered events and pretend handles in the input. These
tasks show whether an agent gets the logic right. They can't show real file access, real
parallel work, calls to a host, or a real interface. Tasks for those come later and are
counted separately.

Avoid famous exercises such as FizzBuzz, well-known puzzle sites and textbook problems.
Agents have seen the answers.

## How a set is written

Both authors of a set share one table of who writes which kind, size and area.

1. Each author finishes **one** task.
2. Each solves the other's, and together they fix the format.
3. Only then do they write the rest.

## Before a task counts

1. The oracle passes every case, and the follow-up oracle passes the new cases and the old
   ones that still apply.
2. Three plausible wrong solutions each fail at least one case. `mutants/` records which.
3. A fresh session on the other author's model solves it from the brief and starter alone.
   It sees no cases, oracle or contract.
4. Where that solution differs, find out why before changing anything. It may simply be
   wrong. Change the task only when the brief was unclear or a case is wrong, and record it.
5. No case checks something the brief doesn't say.
