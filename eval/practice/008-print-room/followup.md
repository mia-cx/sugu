We also want to see where paper ran out. A printer can now have a `paper` field, the number of
sheets in it at the start of the day. A page takes one sheet. Printers without the field never
run out.

- A printer chooses its next job by the same rules as before, without looking at its paper. If
  the job it has chosen has more pages than there are sheets left, it doesn't start it. It stands
  still instead, and takes no jobs until somebody brings it paper. The job stays waiting, and
  the printers after it in the list can take it.
- `[time, "paper", printer, sheets]` brings that many sheets, for printers with a `paper` field. The
  printer isn't standing still any more, and chooses anew in the same second. It can also be brought
  at any other time, even while the printer is printing or jammed, and just adds to what is there.
- When a job is stopped by a cancel or a jam, every page that was begun has cost a sheet. A page
  that would only begin in that very second hasn't been begun.
- A jam doesn't change whether a printer is standing still.

In the report, each printer with a `paper` field also has `paper`, the sheets left at the end of the
day, and `stood_still`, how often it came to stand still.
