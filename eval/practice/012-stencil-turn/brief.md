# Some stencils land in the wrong place when they are turned

We plan our painted walls with the stencil program before anyone climbs a ladder. The lily
comes out right when it hangs upright, and also with one quarter turn. With two or three turns
it lands a few squares away from its mark, and once it was refused although it clearly had
room. The sun and the clover have never gone wrong, however we turn them. It also happens
with stencils laid on their back. The shape itself always looks right, it's just not where it
should be.

Please find out what is wrong and fix it. Everything else has to stay as it is.

## What it should do

Rows and columns count from 1, starting at the top left.

- `wall` is a list of rows of equal length, at least one row and one column. `.` is bare wall, a
  capital letter is paint.
- `stencils` are sheets of card by name. A `sheet` has rows of equal length, in which `#` is a
  hole and `.` is card. `pin` is the row and column of the pin hole, always somewhere on the
  sheet, whether or not that spot is a hole for paint.
- `stamps` are worked through in order. The sheet is laid on its back first if `back` is true,
  which swaps left and right. Then it is turned clockwise by `turns` quarter turns, 0 to 3. The
  pin turns with the sheet, and it goes exactly on the wall square `at`. Every hole then paints
  its square with `paint`, over whatever was there.
- A stamp with a hole outside the wall is refused and paints nothing. Card may stick out.

The answer is the wall afterwards, and the numbers of the refused stamps, counting from 1.

## The lily, upright and turned twice

This is what we should get:

```json
{
  "wall": ["........", "........", "........", "........"],
  "stencils": {"lily": {"sheet": ["##..", ".###"], "pin": [1, 2]}},
  "stamps": [
    {"stencil": "lily", "at": [1, 2], "back": false, "turns": 0, "paint": "W"},
    {"stencil": "lily", "at": [4, 7], "back": false, "turns": 2, "paint": "G"}
  ]
}
```

```json
{"wall": ["WW......", ".WWW....", "....GGG.", "......GG"], "refused": []}
```

And with one turn, where the second one really doesn't fit:

```json
{
  "wall": ["....", "....", "....", "...."],
  "stencils": {"lily": {"sheet": ["##..", ".###"], "pin": [1, 2]}},
  "stamps": [
    {"stencil": "lily", "at": [2, 3], "back": false, "turns": 1, "paint": "R"},
    {"stencil": "lily", "at": [3, 3], "back": false, "turns": 1, "paint": "B"}
  ]
}
```

```json
{"wall": ["..R.", ".RR.", ".R..", ".R.."], "refused": [2]}
```
