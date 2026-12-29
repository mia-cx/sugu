Now that I trust the report, one more thing. People carry goods from one stall to another
during the day when one runs out, and that makes the first look short and the other odd.

There may be a list `moves` with stall it came from, stall it went to, day, item and how many:

`["hillroad", "mill", 6, "eggs", 5]`

The goods no longer count as put out at the first stall. They count as put out at the second
one instead, so whatever is missing there in the evening was sold there, at that stall's price.

- If a stall has several batches of that item that day, the move belongs to the one that comes
  last in `sheets`, at both ends.
- If the second stall has no batch of that item that day, there is no evening count either.
  Then treat the moved goods as all sold there, at the price of the batch they came from.
- If the first stall has no batch of that item that day, the move is a slip of the pen. Ignore
  it, and list it in `queries` as the first stall, day and item, after all the sheet lines.

Moves are in no particular order and add up. Do all of them before you look for sheet lines
with more left than was put out. A batch that turns out to be such a line stays out of the
report, but the goods moved to or from it have still moved. Both stalls of a move that isn't
ignored get an entry in the report.

No `moves` means nothing was moved.
