# Floors with something standing on them

We tile the floors of village halls. Our planning program works out the pieces
to cut, what to order, the skirting board and a sketch for the tiler. It only
knows empty rooms. Real halls have stoves, stages and pillars, and until now we
correct all of it by hand. **Teach it about fixtures.**

A plan for a room without fixtures has to come out exactly as it does today.

## What goes in

A JSON object. All lengths are whole centimetres. x counts from the west wall to
the east, y from the north wall to the south.

| Field | Meaning |
| --- | --- |
| `room` | `[width, depth]`, each 50 to 1000. Width runs from west to east. |
| `tile` | `[width, depth]`, each 10 to 120. Tiles are never turned. |
| `start` | `[x, y]` of the first tile lines. Lines repeat every tile width or depth from there. Each is at least 0 and less than the tile's width or depth. Where it isn't 0, the strip before the first line is filled with cut tiles. |
| `doors` | Up to 10 openings `[wall, from, to]`, `from` less than `to`. The wall is `"north"`, `"east"`, `"south"` or `"west"`. The numbers are x on the north and south walls, y on the other two. They go from 0 to 1000. Doors never overlap. |
| `fixtures` | **New.** Up to 10 rectangles `[name, x, y, width, depth]`. x and y give the north-west corner, 0 to 1000. Width and depth are 1 to 1000. Names are 1 to 20 lowercase letters, all different. |
| `spare` | Extra tiles to order, in percent, 0 to 50. |
| `box`, `bag`, `stick` | Tiles in a box (1 to 50), square centimetres that a bag of glue covers (1,000 to 100,000) and the length of a stick of skirting (50 to 500). |

For now the program ignores `fixtures`. The input always has this
form.

## What can be wrong

The answer is `{"problems": [...]}` instead of a plan if there are any of these.

1. `["door", n]` for door number `n`, counted from 1, if it goes beyond the end of
   its wall. The program does this now.
2. `["outside", name]` for a fixture that isn't entirely inside the room.

List all of the first, then all of the second, each in input order. Only if there
are none of either, look for these, in the same way:

3. `["overlap", a, b]` for every two fixtures that overlap, `a` being the earlier one
   in the input. Order by `a`, then by `b`, both by their place in the input and not by
   their names. Fixtures may touch.
4. `["blocks", name, n]` for a fixture that stands right against a wall and covers
   any part of door `n` there. Order by fixture, then by door, again as in the input. Ending exactly where
   the door begins is fine.

## The plan

There are no tiles under a fixture. Every tile position is cut from a tile of its
own, and what counts is the floor left there, inside the walls and outside all
fixtures:

- **whole**: the full tile.
- **straight**: less than that, but a single rectangle.
- **shaped**: any other form, also when it's in two parts or has a hole.
- Nothing left: no tile is needed.

The fields of the plan:

- `pieces` has the number of `whole` pieces, and in `straight` a list of
  `[width, depth, count]`, by width and then by depth. New is `shaped`, with
  `[row, place, area]` for each shaped piece. Rows count from the north, places from
  the west, both from 1. Positions without a tile count too. The list goes row
  by row, from west to east.
- `order` has the `tiles` (one for each piece of any kind, plus the spare percent,
  rounded up), the `boxes` for those, the `bags` for the floor that gets tiles, and
  the `sticks` for all skirting.
- `skirting` lists the lengths of the runs along each wall, north and south from
  west to east, east and west from north to south. Doors interrupt a run, and now
  so does a fixture that stands right against the wall. There's no run of length 0.
- `around` is new. It has the runs around each fixture under its name, also if there
  are none. Skirting goes wherever a side of the fixture borders on open floor,
  and not where it touches a wall or another fixture. List the runs of the north
  side, then east, south and west, in the same directions as for the walls. A run
  ends at the corner.
- `sketch` has a line for each row of tiles and a character for each position: `#`
  whole, `+` straight, `%` shaped and `.` for no tile.

Sticks are counted as they are now. A run first uses up as many full sticks as
fit into it. The rests are then cut one by one, longest first, each from the first
stick already started for a rest that still has enough left, or else from a new
stick. Runs around fixtures are treated like all others.

If `fixtures` is empty, leave out `shaped` and `around`.

## Examples

A stove against the north wall and a pillar in the middle:

```json
{
  "room": [100, 80],
  "tile": [40, 30],
  "start": [20, 0],
  "doors": [["south", 10, 90]],
  "fixtures": [["stove", 60, 0, 30, 30], ["pillar", 30, 40, 10, 10]],
  "spare": 10,
  "box": 4,
  "bag": 3000,
  "stick": 100
}
```

```json
{
  "pieces": {
    "whole": 2,
    "straight": [[10, 30, 1], [20, 20, 1], [20, 30, 2], [40, 20, 2]],
    "shaped": [[2, 2, 1100]]
  },
  "order": {"tiles": 10, "boxes": 3, "bags": 3, "sticks": 4},
  "skirting": {"north": [60, 10], "east": [80], "south": [10, 10], "west": [80]},
  "around": {"stove": [30, 30, 30], "pillar": [10, 10, 10, 10]},
  "sketch": ["+#+", "+%#", "+++"]
}
```

And one that can't be built:

```json
{
  "room": [300, 200],
  "tile": [50, 50],
  "start": [0, 0],
  "doors": [["north", 0, 90], ["west", 100, 200]],
  "fixtures": [["stage", 0, 150, 300, 50], ["bar", 80, 0, 100, 60], ["lift", 250, 140, 50, 20]],
  "spare": 0,
  "box": 10,
  "bag": 50000,
  "stick": 250
}
```

```json
{"problems": [["overlap", "stage", "lift"], ["blocks", "stage", 2], ["blocks", "bar", 1]]}
```
