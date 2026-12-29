Keep the validation order, simultaneous packing, card ordering, seal
circulation and the original numbering used by the register. Taking
back a slip works for direct dependencies. The starter compares each
later active slip with just the original resources. It misses changes
connected through an intermediate slip. Restoring only part of the
chain can duplicate objects or reattach an already allocated seal.
Undo must withdraw the entire forward chain and preserve independent
work, including earlier slips on resources encountered later.

```text
fails = ["example-ghost", "branch", "reuse-serial", "cross-resource"]
```
