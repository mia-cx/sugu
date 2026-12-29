# What the starter does

The starter reads both lists, sets aside slips of the pen, sorts the stalls and builds each
entry of the report as the brief describes. That behaviour stays.

**The defect:** it adds up a stall's goods while going through the tins, taking in all batches
of that day for each line in `tins`. So a day's goods count once for every time the tin was
emptied: twice for two lines, and not at all when there is no line for that day. Money is always
counted once. `sold`, `owed`, `short` and `worst` all follow from the wrong count.

The starter fails exactly these cases:

```text
fails = ["example-hill-road", "emptied-three-times", "two-batches-two-prices", "emptied-twice-with-nothing-in-it", "tin-never-emptied", "no-tins", "money-a-day-late", "worst-is-a-day-without-a-tin", "worst-counts-the-whole-day", "lines-in-any-order"]
```
