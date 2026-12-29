# Pickups for the dubbing booth

The slate is our list of lines to record again. Sometimes the script editor
cuts a sentence into three lines and clicking the middle one cues half a
sentence. Give us a **breath** mode. Keep **line** mode for the editor who
checks the recording against the script.

The input is a JSON object with three fields.

- `mode` is `"line"` or `"breath"` for the whole session.
- `lines` lists up to 200 rows in script order, numbered from **1** including
  hidden rows. Each row is `[actor, start, end, status]`. Actor names are
  case-sensitive strings of 1–40 characters. Times are whole milliseconds
  from 0 to 10,000,000. Each line starts before it ends and ends at or
  before the next start. Status is `"open"`, `"hidden"` or `"signed"`.
- `actions` lists up to 200 commands, each `["click", n]`, `["extend", n]`
  or `["next"]`. The row number `n` is a whole number from −999 to 999.

You can rely on this shape and these bounds. Either list can be empty.

Only open lines can be selected. In line mode each is a pickup of its own.
In breath mode join two adjacent script rows if both are open, the actor
matches and the gap from the first end to the second start is **at most
250 ms**. Keep joining as long as each neighbouring pair qualifies. A
hidden or signed row always breaks a breath.

Start with nothing selected. Return a JSON list with one result per
command, in order. A successful command returns the entire new selection
as row numbers in increasing order, once each.

- **Click** selects the pickup containing the target row. That pickup
  becomes both the anchor and the focus.
- **Extend** keeps the anchor and moves the focus to the target pickup.
  Select all open rows from the start of the earlier pickup through the
  end of the later one. This replaces the previous selection, even when
  it shrinks. Without an anchor, extend acts like click.
- **Next** clicks the first open row after the focused pickup, even if it
  belongs to another actor or is already selected. With no focus, start
  at the top. Never wrap around.

For click and extend, check the row number first. Outside the list, return
`"missing"`. On a hidden or signed row, return its status, even on the first
extend. For next with nowhere to go, return `"end"`. Each error takes the
place of that command's selection in the output. Leave the selection,
anchor and focus alone and keep going.

### Picking up a sentence

```json
{
  "mode": "breath",
  "lines": [
    ["Jo", 0, 400, "open"],
    ["Jo", 600, 800, "open"],
    ["Jo", 900, 1100, "open"],
    ["Jo", 1500, 1800, "open"]
  ],
  "actions": [["click", 2], ["next"], ["next"]]
}
```

```json
[[1, 2, 3], [4], "end"]
```

### Checking individual lines

```json
{
  "mode": "line",
  "lines": [
    ["Bo", 0, 100, "open"],
    ["Bo", 100, 200, "open"],
    ["Bo", 200, 300, "signed"],
    ["Ren", 300, 400, "open"]
  ],
  "actions": [["click", 2], ["extend", 3], ["extend", 4], ["extend", 1]]
}
```

```json
[[2], "signed", [2, 4], [1, 2]]
```
