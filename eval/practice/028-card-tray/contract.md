# The tray as it is

The starter leaves every card in the tray. Down and up go one card at a time and
stop at the ends, first and last go to card 1 and the highest card, click goes to
any card, and a session starts on card 1. Tick puts a mark on the card with the
focus, or takes it off again, and the focus stays. Read and the count of marks at
the end work.

Missing: ticked cards, from this session or an earlier one, must leave the tray,
and the focus has to go on after a tick. The starter has no slow part of its own.
It fails the big sessions because their answers are wrong.

```text
fails = ["example-arrows", "example-end-of-tray", "one-tick-at-the-start", "over-a-run", "links-to-gone-cards", "both-ends-gone", "growing-gap", "back-from-the-end", "gap-after-tick", "all-gone-before", "emptied", "double-tick", "count-only", "new-ends", "held-arrow-keys", "from-the-front", "from-the-middle"]
```
