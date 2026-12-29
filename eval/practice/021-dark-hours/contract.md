The starter handles a single rate, overnight ordering, booking state,
minimum charges and refunds. It ignores the changes list. Quotes, initial
charges, extensions and refunds all need prices from the same schedule.

```text
fails = ["example-run", "last-change", "before", "cross", "zero", "free", "exact", "boundaries", "retry"]
```
