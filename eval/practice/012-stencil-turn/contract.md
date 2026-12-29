# What the starter does

The starter reads the plan, lays sheets on their back, turns the sheets themselves, refuses
stamps and paints, all as the brief describes. That behaviour stays.

**The defect:** each quarter turn swaps a sheet's height and width, and the pin's new column is
the height of the sheet *as it lies before that turn*, minus one, minus the pin's old row. The
starter uses the height of the unturned sheet for every quarter turn. The first turn is right,
because nothing has been swapped yet. The second and third are wrong for every sheet that
isn't square, so the whole stencil moves and may be refused, or accepted, by mistake.

The starter fails exactly these cases:

```text
fails = ["example-lily-twice", "three-turns", "all-four-ways", "pin-in-a-corner", "one-row-sheet", "one-row-on-its-back", "pole-twice", "back-turned-twice", "back-all-ways", "room-after-all", "really-too-low", "card-may-stick-out", "pin-on-card"]
```
