# Replaying the print room

The university's print room wants to know what happened on a busy day, and whether the rules for
who goes first were kept. Write a program that replays a day from the list of events and reports
on it.

## Printers and jobs

Each printer has a `name` of its own, a list of `kinds` of paper it can print (`"plain"`, `"color"`, `"large"`),
and a `pace`, the whole seconds it needs per page, 1 or more. A job belongs to a person, has a number of
pages, 1 or more, and needs one kind of paper. Printing takes pages times pace, and a printer prints one
job at a time.

The day is given as `events` in order of time. Times are whole seconds, and several events can
have the same time.

| Event | Meaning |
| --- | --- |
| `[time, "submit", job, person, pages, kind]` | A new job. Its number `job` has not been used before |
| `[time, "rush", job]` | The desk marks the job as urgent, for good |
| `[time, "cancel", job]` | The job is withdrawn. If it is printing, the printer stops and is free at once |
| `[time, "jam", printer]` | The printer stops. The job that was printing goes back to waiting and has to start from the first page, on whichever printer gets it. The printer takes no jobs until it is cleared |
| `[time, "clear", printer]` | The jam is cleared |

Events only name printers from the list. A submitted job is **refused** if it has more than `most_pages` pages, if no printer has its kind of
paper (a jammed one still counts), or if the person already has `most_waiting` jobs waiting.
A job that a jam sends back is never refused, but it counts as waiting. Events that can't have an
effect are ignored: rushing or cancelling a job that was refused, is done, was cancelled or
hasn't been submitted yet, jamming a jammed printer, clearing one that isn't jammed.

## Who goes first

A free printer that isn't jammed takes one of the waiting jobs that need a kind of paper it has.
Nobody may have more than `at_once` jobs printing at the same time, so jobs of a person who does
are passed over for now. Of the others, it takes the first by these rules:

1. Jobs that were submitted `patience` seconds ago or more go before all others. Among these, the
   one submitted first goes first, and nothing else matters.
2. Then urgent jobs go before the rest.
3. Then the person goes first who has had the fewest pages so far. All pages of a job count from
   the moment it starts, also if it's cancelled later. If it's thrown out by a jam, its pages no
   longer count until it starts again.
4. Then the job that was submitted first, in the order of the events.

A job that went back to waiting keeps the time and the place at which it was submitted.

At any one second, things happen in this order: jobs that are finished leave their printers, then the
events of that second take effect one by one, then the printers take new jobs, in the order in
which they are listed. A job that is finished in the very second of a cancel or a jam is
therefore done. After the last event the day goes on until nothing is printing any more.

## The report

- `jobs`: for each job number in `ask`, in that order, an object with the fields below. All of them
  were submitted, and one can be asked for twice.
  - `state`: `"done"`, `"refused"`, `"cancelled"` or `"waiting"`, at the end of the day
  - `printer` and `start`: where and when it was last started, or `null` if it never was or if a jam sent
    it back and it has not been started since
  - `end`: when it was done, refused or cancelled, or `null`
  - `tries`: how often it was started
- `printers`: for each printer, as listed, its `name`, the number of `jobs` that it finished, their
  `pages`, and `busy`, the seconds it spent printing, whether or not the job was finished.
- `longest_queue`: the most jobs that were waiting at the end of any second.

## Size

There are up to 30 printers, 3,000 people, 50,000 events and 50 job numbers in `ask`. Times, and
the pages of one person, stay below 2,000,000,000. The whole day has to be replayed within 10
seconds, even if nearly all jobs are waiting at the same time.

## Examples

```json
{
  "printers": [{"name": "north", "kinds": ["plain", "color"], "pace": 2}],
  "most_pages": 100, "most_waiting": 10, "at_once": 1, "patience": 1000,
  "events": [
    [0, "submit", 1, "ann", 10, "plain"],
    [5, "submit", 2, "ann", 5, "plain"],
    [6, "submit", 3, "bea", 20, "color"],
    [7, "submit", 4, "ann", 1, "plain"],
    [7, "submit", 5, "bea", 101, "plain"],
    [8, "rush", 4],
    [30, "jam", "north"],
    [40, "clear", "north"]
  ],
  "ask": [1, 2, 3, 4, 5]
}
```

```json
{
  "jobs": [
    {"state": "done", "printer": "north", "start": 0, "end": 20, "tries": 1},
    {"state": "done", "printer": "north", "start": 80, "end": 90, "tries": 1},
    {"state": "done", "printer": "north", "start": 40, "end": 80, "tries": 2},
    {"state": "done", "printer": "north", "start": 20, "end": 22, "tries": 1},
    {"state": "refused", "printer": null, "start": null, "end": 7, "tries": 0}
  ],
  "printers": [
    {"name": "north", "jobs": 4, "pages": 36, "busy": 80}
  ],
  "longest_queue": 3
}
```

```json
{
  "printers": [
    {"name": "a", "kinds": ["plain"], "pace": 1}, {"name": "b", "kinds": ["plain", "large"], "pace": 1}
  ],
  "most_pages": 100, "most_waiting": 10, "at_once": 1, "patience": 20,
  "events": [
    [0, "submit", 10, "cy", 30, "plain"],
    [0, "submit", 11, "cy", 30, "large"],
    [1, "submit", 12, "dan", 30, "plain"],
    [2, "submit", 13, "eve", 5, "plain"],
    [40, "cancel", 11]
  ],
  "ask": [11, 13]
}
```

```json
{
  "jobs": [
    {"state": "cancelled", "printer": "b", "start": 31, "end": 40, "tries": 1},
    {"state": "done", "printer": "a", "start": 30, "end": 35, "tries": 1}
  ],
  "printers": [
    {"name": "a", "jobs": 2, "pages": 35, "busy": 35},
    {"name": "b", "jobs": 1, "pages": 30, "busy": 39}
  ],
  "longest_queue": 2
}
```
