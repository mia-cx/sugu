# What the starter does

The starter replays the edits of both phones and merges the two plans, with every rule and
problem that the brief lists under "What the program does now". All of this stays, for plans with
and without the new field.

**Missing:** it ignores the field `parties` and never answers with one. It doesn't know the edits
`party` and `split`, and may stop at them. All other edits move single guests only, and the merge
looks at tables and guests, but not at who belongs together.

The starter fails exactly these cases, which are all those with a `parties` field:

```text
fails = ["example-parties", "seat-the-whole-party", "no-room-for-all", "room-counts-their-own-seats", "unseat-the-whole-party", "swap-party-with-one", "swap-does-not-fit", "swap-two-parties", "swap-with-nowhere", "swap-at-one-table", "party-problems", "problems-before-later-guests", "cancel-leaves-a-pair", "split-then-move", "remove-the-table-of-a-party", "too-small-for-a-party", "undo-parties", "undo-a-split", "one-splits-one-moves", "same-name-on-both", "two-parties-want-one-guest", "conflict-ends-a-party", "old-member-kept-in-a-conflict", "cancelled-on-one-phone", "gone-guest-is-no-member", "cancelled-but-kept", "new-guests-in-a-party", "two-parties-torn-apart", "both-moved-the-party", "torn-apart", "torn-between-table-and-nowhere", "grown-party-torn-apart", "table-gone-for-all", "half-of-them-at-a-gone-table", "party-leaves-as-a-whole", "one-newcomer-makes-a-new-party", "party-goes-by-its-first-guest", "stop-as-soon-as-it-fits", "large-party-frees-too-much", "parties-listed-even-if-none"]
```
