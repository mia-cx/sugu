The scarves come off the machine with faults, and we now embroider over those by hand. Please
let the pattern say where, so the answers match the scarf we actually sell.

A pattern may have a `mends` list, up to 40 of them:

```json
{"color": "R", "rows": [2, 3], "columns": [4, 5]}
```

Every stitch in that rectangle, both ends included, is that colour from then on. Rows and
columns are those of the finished fabric. When two mends overlap, the one later in the list is
on top. Both kinds of question must see the mended fabric: a covered stitch counts as the
mend's colour and no longer as the yarn underneath.

A mend that reaches a row or column that doesn't exist is a mistake too:
`{"mistake": "mend outside the fabric", "where": 2}`, with its place in the list, from 1. Check
the mends after `fabric` and before the questions. `from` is never above `to`.

Patterns without `mends` work as they did. The 3 seconds still hold.
