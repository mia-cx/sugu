The spares work well. Now we'd like to stop running back to the desk whenever something is
missing. With `"waiting": true` in the input, a firing that can't be lit goes on a waiting list
instead of being forgotten:

- After its usual rows, log `waiting`. New ones go to the end of the list.
- After every `read`, `swap`, `stop` and `block` command, go through the waiting list once, from
  the front. For each firing, see whether there is enough now: shelves, valves and good probes,
  where one spare can stand in for one probe if any spare is free and the block isn't out. If
  there isn't enough, skip it and log nothing.
- If there is, log `try` and its name, and light it as usual. If it's lit, it leaves the list. If
  it fails after all, because of bad checks, it keeps its place in the list, without another
  `waiting` row.
- All these rows go at the end of the list of rows of that command.

A waiting firing isn't burning yet, so `read` and `swap` answer `not firing`. Its name is taken,
so lighting another one with the same name is `busy`. `stop` takes it off the list and logs
`stopped`. `list` shows the waiting firings after the others, in the order of the list, as the
name and `waiting`.

Without the field, or with `false`, nothing changes.
