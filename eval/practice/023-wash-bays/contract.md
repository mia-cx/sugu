Preserve normal dispatch, tick order, bay failures, repairs, ID checks and
the final inventory. Cancellation in a bay returns its brush, and a
vehicle still waiting to wash has none. The starter handles both queues
as though neither held a brush. When a transfer is withdrawn the brush
vanishes instead of entering cleaning. This can prevent later dispatch.

```text
fails = ["example-transfer", "transfer-late", "two-at-once", "cancel-after-repair", "collision", "last-tick"]
```
