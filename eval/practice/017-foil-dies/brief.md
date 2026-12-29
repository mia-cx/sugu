## Press request • folded sleeves

Our proof shows the flat sheet beautifully. Then the operator folds the
sleeve and a gold patch disappears inside it. Add folding to the press
simulation. We need to check where the registration marks end up and how
much foil we lose, even on a sleeve folded more than once.

Here the left flap covers the red patch and brings a mark to the top.

```json
{"size":[4,1],"marks":[["a","B",0,0]],"commands":[["stamp","R","T",1,0,["#"]],["fold","L",1,"over"]]}
```

```json
{"proofs":[],"final":{"top":["..."],"bottom":["..."],"thickest":[2,1],"marks":[["a","T",0,0]],"waste":[[1,1]]}}
```

The flat jobs must still work. Here one impression misses the edge,
then a punch removes another bit of it.

```json
{"size":[2,1],"marks":[],"commands":[["stamp","G","B",-1,0,["###"]],["proof"],["punch",0,0,["#"]]]}
```

```json
{"proofs":[{"top":[".."],"bottom":["GG"],"thickest":[1,2],"marks":[],"waste":[[1,1]]}],"final":{"top":["-."],"bottom":["-G"],"thickest":[1,1],"marks":[],"waste":[[1,2]]}}
```

### Set up

Input is JSON with `size` equal to `[width, height]`, each 1–40 cells,
`marks` with 0–100 entries and `commands` with 0–100 entries. All numbers
are integers. Positions are always zero-based from the **current** top
left, x to the right, y downwards. Both faces use exactly these coordinates,
as if looking straight through the sheet. Use `"T"` for the top face and
`"B"` for the bottom. Start with one layer of blank paper everywhere.

Each mark is `[name, face, x, y]`. Names are case-sensitive strings of
1–12 English letters or digits. Several marks can share a cell. In list
order check first for a repeated name (`"duplicate"`), then for a position
off the initial sheet (`"outside"`). On error return only
`{"mark": n, "error": reason}`, counting marks from 1.

### Commands in order

- `["stamp", colour, face, x, y, mask]` presses foil on the exposed surface
  of that face. Colour is one uppercase letter A–Z. Each `#` spends one unit
  even over a hole or beyond the sheet. Where there is paper, it covers
  all marks and previous foil at that point on that surface.
- `["punch", x, y, mask]` cuts out every paper layer under each `#`,
  removing its marks and foil. Cutouts don't change the sheet dimensions.
- `["fold", edge, amount, direction]` folds the outermost amount of
  columns from left or right (`"L"` or `"R"`), or rows from top or bottom
  (`"T"` or `"B"`). The amount is from 0 to 40. Reject zero or more
  than half the current dimension with `"fold"`.
- `["proof"]` saves a snapshot of the current job without altering it.

All x and y inputs are from −80 to 80. A mask is a list of 0–40 strings
of 0–40 printable ASCII characters. Reject no rows, zero width or unequal
widths with `"shape"`, then reject any symbol other than `#` or `.`
with `"symbol"`, even outside the sheet. Its first row starts at x,y.
Read across then down. Dots do nothing. Ignore off-sheet hits apart
from foil spent.

On the first command error return just `{"command": n, "error": reason}`,
counting all commands from 1. Input shapes and bounds are otherwise
guaranteed.

### What folds do

Turn the whole moving strip over at its inner edge. The row or column
next to the crease lands on its immediate neighbour across the crease,
the next one lands one further in, and so on. Reverse the order of every
moving stack and swap the two faces of every moving layer. Keep everything
printed on each surface with it. With `"over"` place these stacks above
the stationary paper, with `"under"` below it. A hole adds no layers.
The stationary part defines the new rectangle. Renumber its top left to
0,0 even if a corner is missing.

### Proof ticket

Return `{"proofs": [...], "final": snapshot}` with the requested snapshots
in command order and one more at the end. Each snapshot is an object
with all five fields below.

- `top` and `bottom` are lists of strings, one per current row in the
  same orientation. Show the exposed foil letter, `.` for bare paper
  even with marks on it, or `-` for no paper.
- `marks` lists only marks exposed on the two outer faces, in original
  mark order. Use the same four fields as the input with their current
  face and coordinates.
- `waste` lists `[commandNumber, unitsLost]` in command order for every
  stamp so far, even those wasting zero. Lost units are units spent by
  that stamp minus units from that exact impression now visible across
  both outside faces. Overprinting the same colour still replaces foil.
- `thickest` gives `[maximum layers, number of positions that thick]`,
  or `[0,0]` when no paper remains.
