# Starting slate

The starter implements line mode for both values of `mode`. Preserve its
one-row pickups in line mode, its handling of unavailable rows, its
anchor and focus rules and its per-command results. The script numbers
include hidden and signed lines throughout.

Breath mode is missing. Even when two rows qualify to be recorded
together, clicking selects one row, extending can stop in the middle of
a breath, and next can advance to another row of the same breath.

The starter must fail exactly the following original cases. It must pass
every other original case.

```text
fails = ["example-sentence", "quarter-second", "actor-spelling", "cross-anchor", "range-reversal", "reverse-next", "cast-change", "lead-in", "stay-at-end"]
```
