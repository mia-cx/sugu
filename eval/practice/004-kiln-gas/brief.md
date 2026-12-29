# Old probes as spares

Our pottery studio plans its evenings with a program that replays a list of commands and logs
which shelf, valve and probe goes where. We are always short of temperature probes, and there is
a drawer full of old ones. They still work, but each shows a fixed number of degrees too much, and
some are about to give up. We want the program to use them as spares when the good probes run
out.

## How it works today

`shelves`, `valves` and `probes` say how many there are. They are called `S1`, `S2`, …, `V1`, …,
`P1`, …, and the free one with the lowest number always goes first. Each command gives one list
of log rows.

- `["bisque", name, shelves, target]` lights a firing with that many shelves, one valve and one
  probe, taken in this order.
- `["glaze", name, shelves, target, spread]` takes shelves, two valves, a top probe and a bottom
  probe.
- `["tile", name, target]` takes a probe and then a valve.
- `["read", name, readings]` gives what the probes of that firing show, the top one first. A glaze
  firing goes by the average of its two, rounded down. While it burns, it is stopped as
  `uneven` when they are more than `spread` apart. At its target, a firing gives its valves back
  and cools down. From then on, a reading of
  100 degrees or less means that it is done and gives the rest back. A tile is done as
  soon as it reaches its target.
- `["swap", name, place]` takes another probe for that place (1 is the top) and then gives the old
  one back.
- `["stop", name]` and `["list"]` do what they say.

When something is missing, a firing gives everything it had taken back, the last thing first. It
does so at its end, too. All of this has to stay.

## What we want

The new field `spares` lists how many degrees too much each old probe shows. They are called `X1`,
`X2`, …. **Whoever needs a probe gets a good one as long as there is one.** Only when no good
probe is free, a spare is used:

1. Take the free spare with the lowest number, and then our test block, `B`, to check it.
2. If the check is fine, give the block back and use the spare.
3. If not, log `bad X1`, give the block back, log `aside X1`, and go on with the next free spare.
   A spare that was put aside is never used again. When there are none left, it's `no probe` as
   before.

The new field `bad_checks` lists which checks go wrong. All checks of the evening are counted
together, starting from 1.

- **Everything the program decides or logs about heat must be the true temperature,** so what a
  spare shows less the degrees it shows too much. `read` still gets what the probes show.
- **A glaze firing may have only one spare** at a time. If it needs a second one, that's
  `no probe`, and no spare is touched. When a probe is being swapped, the old one no longer
  counts for this.
- **A spare is good for two uses.** Every time it's given back counts as one, also when the
  firing never got lit. The second time, log `aside X1` instead of `give X1`.
- `["block", "out"]` lends the test block to somebody and logs `take B`. `["block", "back"]`
  returns it and logs `give B`. If it's already out, or not out, log only `busy` or `not out`.
  While it's out, no spare can be checked. If a spare would be used then, log `no block`
  instead of taking it, and treat it like a missing probe. Without a spare to use, it is still
  `no probe`.

Every input has the new fields, but they may be empty lists. Then nothing changes except for the
`block` command.

You can rely on well-formed commands, with one reading for each probe, and on true temperatures
of 0 or more. A `name` never contains a space.

## Examples

```json
{
  "shelves": 3, "valves": 3, "probes": 1, "spares": [8, 20], "bad_checks": [1],
  "commands": [
    ["glaze", "bowls", 1, 900, 15],
    ["read", "bowls", [905, 915]],
    ["list"],
    ["tile", "blue", 700]
  ]
}
```

```json
[
  ["take S1", "take V1", "take V2", "take P1", "take X1", "take B", "bad X1", "give B", "aside X1", "take X2", "take B", "give B", "lit"],
  ["heat 900", "hot", "give V2", "give V1"],
  ["bowls cooling 900 P1 X2"],
  ["no probe"]
]
```

```json
{
  "shelves": 1, "valves": 1, "probes": 0, "spares": [5], "bad_checks": [],
  "commands": [
    ["block", "out"], ["tile", "a", 700], ["block", "back"], ["tile", "a", 700],
    ["read", "a", [704]], ["read", "a", [705]], ["bisque", "b", 2, 900], ["bisque", "b", 1, 900],
    ["swap", "b", 1], ["stop", "b"]
  ]
}
```

```json
[
  ["take B"],
  ["no block"],
  ["give B"],
  ["take X1", "take B", "give B", "take V1", "lit"],
  ["heat 699"],
  ["heat 700", "done", "give V1", "give X1"],
  ["take S1", "no shelf", "give S1"],
  ["take S1", "take V1", "take X1", "take B", "give B", "lit"],
  ["no probe"],
  ["stopped", "aside X1", "give V1", "give S1"]
]
```
