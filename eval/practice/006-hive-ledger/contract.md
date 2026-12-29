# What the starter does

The starter carries out all commands, checks them, and undoes and redoes finished steps as the
brief describes. That behaviour stays. It keeps a list of changes for each open inspection. Each
change records the frame, where it hung before (hive and index, or nowhere) and where it hung
after.

**First defect:** abandoning takes the changes back in the order they were made, the earliest
first. Undoing a finished step does it the right way, the latest first. To take back one change,
the starter takes the frame out of whichever hive it hangs in, if any, and puts it at the index
it had before that change, or at the end when the hive is now too short. Taking back a new frame
lowers the next number to that frame's.

**Second defect:** every change clears the list of undone steps right away, also inside an
inspection. It should only happen when a step is finished: at a change outside any inspection,
or when the outermost inspection with changes in it is closed.

The starter fails exactly these cases:

```text
fails = ["example-put-back", "example-redo-after-abandon", "two-out-of-one-hive", "two-into-one-hive", "same-frame-twice", "new-frame-moved-then-melted", "problem-inside-then-abandon", "inner-abandoned-outer-closed", "inner-closed-outer-abandoned", "three-deep", "redo-after-inner-abandoned", "undo-and-redo-wait-for-the-inspection"]
```
