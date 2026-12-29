# What the starter does

The starter bills plots whose `readings` hold only `[day, reading]` pairs, and does so
correctly. These stay as they are:

- Use between two readings goes round once when the later one is lower, by the meter's `digits`.
- Water is charged on the plot's total litres and rounded to the penny once, halves going up.
- The standing charge runs from the first entry's day to the last one's.
- A list with fewer than two entries gives `not enough readings`.
- Plots are answered in order, also when two have the same name.

It knows nothing about swaps: an entry that isn't a pair may stop it or give a wrong bill. The
starter fails exactly these cases:

```text
fails = ["example-swaps", "one-swap", "swap-first", "swap-last", "only-swaps", "both-go-round", "new-meter-starts-higher", "seized-first-entry", "seized-last-entry", "several-gaps-rounded-once", "half-litre-goes-up", "average-of-days-not-stretches", "measured-but-dry", "rounds-to-nothing", "seized-twice-nothing-known", "mixed-plots", "heavy-use"]
```
