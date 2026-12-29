The big wheel stopped halfway round when the rain came down. Everyone
on board had already spent their stamp. Can we carry those stamps over
too? Keep the checks the desk already does.

We send one JSON object. All three lists can be empty, each has at most
500 entries, and all IDs are case-sensitive strings of 1–12 English
letters or digits.

- `stamps` lists `[serial, ride]` in print order, each serial once.
- `scans` lists `[action, serial]` in time order. A stamp starts unused.
  Only an unused stamp can `"board"`, and only one on board can
  `"finish"`. A `"credit"` means we've already compensated the holder.
  It can come at any stage, even after a finish, but no scan can follow
  a credit on the same stamp.
- `closed` lists the rides that closed in the rain after those scans.
  A ride needn't have any stamps.

Check all rides, including ones still open. At the first invalid scan
return only `{"scan": n, "reason": reason}`, counting from 1. Use
`"unknown"` for an unissued serial, then `"credited"` if already credited,
otherwise `"order"`.

For a clean log give me a JSON list of the serials to carry over, in
print order. On closed rides include unused stamps and those on board
when the ride stopped. Leave out all finished and credited stamps.

```json
{"stamps":[["c","X"],["a","Y"],["b","X"],["d","X"]],"closed":["X"],"scans":[["board","b"],["board","c"],["finish","c"],["board","a"]]}
```

```json
["b","d"]
```

```json
{"stamps":[["c","X"],["a","Y"],["b","X"],["d","X"]],"closed":["X"],"scans":[["board","c"],["finish","b"]]}
```

```json
{"scan":2,"reason":"order"}
```
