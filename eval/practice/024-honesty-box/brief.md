Can you look at the weekly stall report? It accuses people. Last week it said Hill Road was
£4.40 short, and I know for a fact that they weren't, I counted that tin myself. It was a busy
Saturday and we emptied it twice, if that matters. I went through some older weeks too. Most
stalls are fine, but some come out too good to be true, and I can't see a pattern.

How it's meant to work, since the person who wrote it has left: our stalls have no staff. In
the morning somebody puts goods out and writes a line on the sheet, in the evening they write
down what is left, and people put money in a tin.

- `sheets` has a line for each batch: stall, day (1 to 7), item, how many were put out, how
  many were left, and the price of one in pence. A stall can put the same item out twice in a
  day, that's simply two batches, maybe at two prices.
- `tins` has a line each time a tin was emptied: stall, day, pence. That can happen any number
  of times in a day, also on a day without a sheet. And if nobody emptied the tin on a day when
  goods were sold, then nothing was taken that day and the stall is short by the lot.

Lines are in no particular order. The report has one entry for every stall that appears in
either list, sorted by name (names are lower-case letters only):

- `sold`: how many of each item were sold over the week. Items that were put out but never sold
  are in there with 0.
- `owed`: what the goods sold should have brought in, in pence.
- `taken`: everything from the tins.
- `short`: owed minus taken. People round up, so this is often negative.
- `worst`: the day with the largest shortfall, counting the whole day together. The earliest one
  if there are several, and `null` if the stall wasn't short on any day.

A sheet line with more left than was put out is a slip of the pen. It is not counted anywhere,
not even as a 0 in `sold`, but the stall still gets its entry. All such lines are listed in
`queries` as stall, day and item, in the order they came in.

This is how last Saturday should have looked:

```json
{
  "sheets": [
    ["hillroad", 6, "eggs", 20, 5, 30],
    ["hillroad", 6, "jam", 4, 4, 250]
  ],
  "tins": [["hillroad", 6, 300], ["hillroad", 6, 160]]
}
```

```json
{
  "stalls": [
    {"stall": "hillroad", "sold": {"eggs": 15, "jam": 0}, "owed": 450, "taken": 460, "short": -10, "worst": null}
  ],
  "queries": []
}
```

And this one was always right:

```json
{
  "sheets": [
    ["mill", 2, "leeks", 10, 2, 50],
    ["church", 1, "eggs", 6, 8, 30],
    ["mill", 1, "leeks", 10, 7, 60]
  ],
  "tins": [["church", 1, 90], ["mill", 1, 150], ["mill", 2, 390]]
}
```

```json
{
  "stalls": [
    {"stall": "church", "sold": {}, "owed": 0, "taken": 90, "short": -90, "worst": null},
    {"stall": "mill", "sold": {"leeks": 11}, "owed": 580, "taken": 540, "short": 40, "worst": 1}
  ],
  "queries": [["church", 1, "eggs"]]
}
```
