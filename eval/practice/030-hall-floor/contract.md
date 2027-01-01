# The planner as it is

The starter plans an empty room: pieces by size, the order, the skirting along the
walls with gaps at the doors, and the sketch. It refuses doors that go beyond
their wall. All of that is right and has to stay, down to the form of the answer.

Missing: it ignores `fixtures`. Pieces, order, skirting and sketch come out as if
the room were empty, `shaped` and `around` aren't there, and the three problems
with fixtures aren't found. It multiplies the widths of the columns with the depths of
the rows, which no longer works once tiles differ within a column.

```text
fails = ["example-stove-and-pillar", "example-clashes", "on-the-tile-lines", "hole-in-a-tile", "wall-through-the-middle", "two-share-a-tile", "places-after-a-gap", "corner-stage", "side-by-side", "closed-in", "one-centimetre-away", "wall-to-wall", "full-house", "odd-packs", "order-by-fit", "outside-first", "just-beside-the-door", "many-clashes", "all-to-the-edge", "nested", "first-stick"]
```
