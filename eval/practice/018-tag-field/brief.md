# Message field: three bugs reported by users

The message field of our chat lets people mention each other in the middle of a text. We have a
replay program that takes a recorded session and shows what the field did, and it has the same
bugs as the field. Fix them there first.

1. **"Backspace only takes off the accent."** A user on a tablet, whose keyboard sends an `e` and
   then the accent, gets an é that takes two presses to delete, and the cursor can stand in the
   middle of it. It never happens with a pasted é. Another user has the same with family emoji.
2. **"With emoji in my message, the cursor lands in the wrong place."** Clicking behind a 👩‍🌾 puts
   it somewhere else, and rows with such emoji are broken long before the edge.
3. **"Half my text was gone after pasting."** Support had this three times. The pasted texts had
   nothing in common, except that they were pieces of program code or half-copied messages.

Nothing else should change.

## How the field works

**Characters.** The field works with characters as people see them, not with code points. A code
point belongs to the character before it if it is one of U+0300 to U+036F, U+FE00 to U+FE0F, U+1F3FB
to U+1F3FF or U+200D, or if it comes right after U+200D. Everything else starts a new character.
Newlines and mentions are always on their own: nothing joins them, and what comes right behind them
starts a new character. This goes for the message as it stands, whichever way it got there. If the
cursor would end up inside a character after a change, it goes behind that character.

**Mentions** count as one thing for the cursor and for deleting. They are shown as `[name]`.

**Marked-up text.** A mention is written `@{id|name}`. The id has one or more of `a` to `z`, `0` to
`9` and `-`. The name has one or more characters, but no `|`, `{`, `}` or newline. `@@` stands
for a plain `@`. Read from left to right, everything that isn't one of these two stays exactly
as it is. When the field writes marked-up text, it writes each plain `@` as `@@`.

**Rows.** The field is `columns` wide. A character takes one column, a mention as many as `[name]`
has characters. A newline ends a row and takes no column. When the next thing doesn't fit in the
row, the row is broken behind its last space, or if it has none, right before that thing. A space
always fits, even over the edge. A mention that is too wide for any row sticks
out of a row of its own, where only spaces can follow it.

**Places.** The cursor stands between two things, or at the start or the end. The place where a
row is broken belongs to the next row, so the last place in a row that isn't the last one is
before its last thing, which can be the newline.

**Pointing at a place** by row and column picks a place in that row. If the column is inside a
mention, it is the place before it for the left half, and the one behind it from exactly the
middle on. A row number that is too high means the last row, one that is too low the first. A
column too far to the right means the last place in the row, and so does a place that would
belong to the next row.

## The session

A session has up to 500 actions, and no text in it has more than 5,000 code points.

`text` is the marked-up text in the field at the start, with the cursor at its end. The answer
has one entry for each action that shows something. What is selected lies between the cursor and
the place where selecting began.

| Action | What it does |
| --- | --- |
| `["type", text]` | puts the text in, exactly as it is, instead of what is selected |
| `["paste", text]` | the same with marked-up text |
| `["mention", id, name]` | the same with a mention |
| `["back"]`, `["delete"]` | deletes what is selected, or else one thing before or behind the cursor |
| `["left", more]`, `["right", more]` | moves by one thing |
| `["home", more]`, `["end", more]` | goes to the first or last place in the row |
| `["up", more]`, `["down", more]` | goes to the row above or below, pointing at the column where the cursor was before the first of several `up` and `down` in a row. On the first or last row the cursor stays |
| `["click", row, column, more]` | goes to that place. Rows count from 1. The column is how many columns lie to the left |
| `["all"]` | selects everything, with the cursor at the end |
| `["copy"]`, `["cut"]` | shows what is selected as marked-up text. `cut` also deletes it |
| `["send"]` | shows the whole message as marked-up text and empties the field |
| `["look"]` | shows the `rows`, the `caret` as row (from 1) and column (from 0), and what is `selected` as marked-up text |

With `more` true, the selection is extended. With false it is dropped, and `left` and `right` then
only go to the left or right end of it, if there was one. `look` and `copy` don't interrupt
several `up` and `down` in a row.

## Examples

```json
{
  "columns": 12,
  "text": "Ask @{mo-1|Moë} about 🌱",
  "actions": [
    ["look"], ["click", 1, 7, false], ["back"], ["type", "e"], ["type", "\u0301"], ["look"],
    ["back"], ["look"]
  ]
}
```

```json
[
  {"rows": ["Ask [Moë] ", "about 🌱"], "caret": [2, 7], "selected": ""},
  {"rows": ["Ask e\u0301 about ", "🌱"], "caret": [1, 5], "selected": ""},
  {"rows": ["Ask  about 🌱"], "caret": [1, 4], "selected": ""}
]
```

```json
{
  "columns": 30,
  "text": "",
  "actions": [
    ["paste", "if @{x} then @{a|b"], ["look"], ["all"], ["paste", "a@@b @{7|Z}"], ["left", true], ["look"],
    ["send"]
  ]
}
```

```json
[
  {"rows": ["if @{x} then @{a|b"], "caret": [1, 18], "selected": ""},
  {"rows": ["a@b [Z]"], "caret": [1, 4], "selected": "@{7|Z}"},
  "a@@b @{7|Z}"
]
```
