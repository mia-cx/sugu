# Abandoned inspections don't put everything back

I keep track of which frame hangs where in my beehives with the ledger. When I open a hive I
start an inspection in it, and everything I note until I close it is one step that I can undo
later. If a colony turns out to be in a bad mood I shut the lid, put everything back and abandon
the inspection. That's when it goes wrong:

- After abandoning, the frames are **sometimes** back in the right hives but in the wrong
  places. Once a new frame that I had thrown out again during that same inspection was suddenly
  hanging there. Other times it's fine. If I close the same inspection and
  then undo it, everything is back where it was, every time.
- Say I undo a step from last week, then start an inspection and abandon it. After that the
  ledger says there is nothing to redo. But nothing has changed, I put it all back!

Please fix both. The rest works and must stay as it is.

## The rules

The ledger starts with `hives` (frame numbers from front to back, by hive) and `room`, the most
frames that fit in any hive. It then answers a list of `commands`, one answer each. Places in a
hive count from 1.

| Command | What it does | Answer |
| --- | --- | --- |
| `["add", hive, place]` | hangs a new frame so that it is at that place, later ones move back | its number |
| `["move", frame, hive, place]` | takes a frame out, then hangs it so that it is at that place | `"ok"` |
| `["melt", frame]` | takes a frame out for good | `"ok"` |
| `["open"]` | starts an inspection. Inside another one, it starts an inner one | `"ok"` |
| `["close"]` | ends the innermost inspection. Its changes now belong to the one around it, or are one step to undo | `"ok"` |
| `["abandon"]` | ends the innermost inspection and puts back everything that changed since it was opened | `"ok"` |
| `["undo"]`, `["redo"]` | takes back the last step, or does the last undone step again | `"ok"` |
| `["show"]` | nothing | all hives, as at the start |

- A change outside any inspection is a step of its own. An inspection without changes is not a
  step. A move that leaves the frame exactly where it was is no change, but moving a frame away
  and back again is two.
- A new step means there is nothing to redo any more. Only a finished step does that.
- A new frame gets the number after the highest one ever given out. When an `add` is taken back
  by `undo` or `abandon`, it is as if its number had never been given out. The first new number
  is one higher than the highest at the start, or 1.

A command that can't be done changes nothing and answers `{"problem": ...}`. If several fit,
the one higher in this list counts:

| Problem | When |
| --- | --- |
| `"inspection open"` | `undo` or `redo` during an inspection |
| `"no inspection"` | `close` or `abandon` without one |
| `"nothing to undo"`, `"nothing to redo"` | there is no such step |
| `"no such frame"` | the frame isn't in any hive |
| `"no such hive"` | the hive isn't in the ledger |
| `"hive full"` | the hive already has `room` frames, not counting the one being moved |
| `"no such place"` | the place is below 1 or would leave a gap |

## What I expect

```json
{
  "hives": {"north": [1, 2, 3], "south": [4]},
  "room": 5,
  "commands": [
    ["open"], ["move", 1, "south", 1], ["move", 2, "south", 1], ["show"], ["abandon"], ["show"]
  ]
}
```

```json
[
  "ok", "ok", "ok", {"north": [3], "south": [2, 1, 4]}, "ok", {"north": [1, 2, 3], "south": [4]}
]
```

```json
{
  "hives": {"north": [1, 2]},
  "room": 2,
  "commands": [
    ["melt", 2], ["undo"], ["open"], ["add", "north", 1], ["melt", 1], ["abandon"], ["redo"],
    ["show"], ["add", "north", 3], ["add", "north", 2], ["redo"]
  ]
}
```

```json
[
  "ok", "ok", "ok", {"problem": "hive full"}, "ok", "ok", "ok",
  {"north": [1]}, {"problem": "no such place"}, 3, {"problem": "nothing to redo"}
]
```
