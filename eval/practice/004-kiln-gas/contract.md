# What the starter does

The starter carries out every command that the brief lists under "How it works today", with the
rows and the order described there. One function hands out all shelves, valves and probes. The
three kinds of firing and the swap all call it, and each then deals with the reading or the
place itself. When something is missing it logs `no shelf`, `no valve` or `no probe`, and the
caller gives everything back. A name that isn't firing gives `not firing`, a place that doesn't
exist `no place`, a name in use `busy`. All of this stays.

**Missing:** it ignores the fields `spares` and `bad_checks`. When no good probe is free, that is
`no probe`, and all heat is what the probes show. It doesn't know the `block` command and takes
its second word for the name of a firing, so it answers `not firing`.

The starter fails exactly these cases:

```text
fails = ["example-bad-check", "example-block-lent", "swap-keeps-the-last-heat", "good-one-came-back", "spares-by-number", "checks-counted-over-the-evening", "every-spare-bad", "last-step-fails-with-spare-in-hand", "tile-gives-spare-back-without-valve", "glaze-fails-on-second-probe", "swap-leaves-old-one-when-checks-fail", "swapped-spare-goes-back-first", "heat-of-one-spare", "heat-of-a-mixed-pair", "uneven-only-by-true-heat", "evened-by-true-heat", "spare-swapped-in-while-cooling", "spare-swapped-out", "heat-of-a-tile", "second-spare-refused", "spare-on-top-after-a-swap", "good-one-frees-the-place", "no-probe-before-no-block", "worn-after-two-uses", "swapped-out-counts-as-a-use", "unlit-counts-as-a-use", "block-out-and-back", "block-out-without-spares", "block-out-with-worn-spares"]
```
