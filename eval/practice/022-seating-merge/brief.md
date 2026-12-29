# Parties that sit together

For our association's dinners, two people work on the seating plan at the same time, each on a phone
without a connection. In the evening our program replays what they did and merges it into one
plan. It works well for single guests. But nearly everybody comes with somebody, and couples keep
ending up at different tables. So we want **parties**: guests who always sit together.

## What the program does now

`tables` has the number of seats of each table by name, `guests` the table of each guest or
`null`, and `phones` two lists of edits. Each phone starts from the same plan. An edit that
isn't possible changes nothing and is listed under `problems` for that phone, with its number
from 1.

| Edit | Problems, the first one counts |
| --- | --- |
| `["invite", guest]`: a new guest, without a seat | `already invited` |
| `["cancel", guest]` | `no such guest` |
| `["seat", guest, table]` | `no such guest`, `no such table`, `table full` |
| `["unseat", guest]` | `no such guest` |
| `["swap", guest, guest]`: they trade places, and "no seat" is a place too | `no such guest` |
| `["table", name, seats]`: a new table, or a new size for one | `too small` for those who sit there |
| `["remove", table]`: whoever sat there has no seat now | `no such table` |
| `["undo"]`: takes back the last edit that worked and wasn't taken back yet | `nothing to undo` |

Then the two plans are merged. What only one phone changed is taken from there. Where both came
to the same result, that's it. Where they came to different ones, the plan from the start counts
for that table or guest, and it's listed in `conflicts`. In the merged plan, guests at a
table that is gone lose their seat. If there are too many at a table, some lose theirs: first
those who didn't sit there at the start, and among equals the last by name. They are listed in
`unseated` with the table that they lost, sorted by guest.

## What we want

If there is a new field `parties`, it has the guests of each party by name, for example
`{"lund": ["ida", "per"]}`, and the answer gets a `parties` field of the same form with the
merged parties, the guests in each sorted by name. Without the field, everything stays as it is
and there are no party edits.

A party has two guests or more, and nobody is in two parties. At the start, all guests of a party
are at the same place. Two new edits:

- `["party", name, guests]` makes a party. It always names at least two guests, each once.
  Problems, in this order: `party exists`, `no such guest`,
  `in a party` if one of the guests is in one already, `not together` if they aren't all at the
  same place. "No seat" counts as the same place.
- `["split", name]` ends a party. Everybody stays where they are. Problem: `no such party`.

And the old edits, for guests in a party:

- **`seat` and `unseat` move the whole party,** whichever guest is named. If there isn't room for all of
  them, it's `table full`.
- **`swap` trades the places of the two parties,** where a guest without a party counts as a party of
  one. Now it can be `table full` as well, if one of them doesn't fit where the other one was. If
  both guests are in the same party, nothing changes, but it still counts as an edit.
- **`cancel` only takes that one guest away.** A party with a single guest left is no party any
  more, and that guest stays seated.
- `undo` takes back everything that an edit did, parties included.

**Merging.** Which party a guest is in, if any, is merged guest by guest, by the same rule as the table
of a guest. A guest who isn't on a phone's plan any more is in no party there. A conflict is listed
as `["member", guest]`. So if both phones make a party of the same name, it becomes one. A guest
who is gone from the merged plan is in no party and isn't listed as a member. A party with fewer
than two guests left is gone too, without a conflict. After that:

1. Guests at a table that is gone lose their seat, as now.
2. If the guests of a party aren't all at the same place now, all of them lose their seats, and
   the party is listed as `["party", name]`. Those who had a seat until then are listed in
   `unseated` too.
3. If there are too many at a table, a party loses its seats as a whole. A party didn't sit
   there at the start if any of its guests didn't, and it goes by the name of its
   alphabetically first guest. So go through the parties and single guests in the order described above until the
   others fit.

`conflicts` has the tables first, then the guests, then the members, then the parties, each sorted by
name. All names are made of lower-case letters and digits, and are sorted as text, digits before
letters. There are at most 20 tables, 200 guests and 200 edits on a phone. The plan at the start is
in order: nobody sits at a table that isn't there, and no table has too many guests.

## Examples

```json
{
  "tables": {"1": 4, "2": 2},
  "guests": {"ida": "1", "per": "1", "ole": "2", "liv": null},
  "parties": {"lund": ["ida", "per"]},
  "phones": [
    [["seat", "liv", "2"], ["seat", "ida", "2"], ["unseat", "ole"], ["swap", "liv", "per"]],
    [["party", "moe", ["ole", "liv"]], ["seat", "liv", "1"], ["party", "moe", ["liv", "ole"]]]
  ]
}
```

```json
{
  "problems": [[[2, "table full"]], [[1, "not together"], [3, "not together"]]],
  "tables": {"1": 4, "2": 2},
  "guests": {"ida": "2", "liv": "1", "ole": null, "per": "2"},
  "conflicts": [],
  "unseated": [],
  "parties": {"lund": ["ida", "per"]}
}
```

```json
{
  "tables": {"1": 3, "2": 2},
  "guests": {"ann": "1", "bo": null, "cy": null, "di": "1"},
  "phones": [
    [["seat", "bo", "1"], ["seat", "cy", "1"], ["table", "2", 5]],
    [["seat", "cy", "1"], ["undo"], ["undo"], ["seat", "cy", "2"], ["table", "1", 2]]
  ]
}
```

```json
{
  "problems": [[[2, "table full"]], [[3, "nothing to undo"]]],
  "tables": {"1": 2, "2": 5},
  "guests": {"ann": "1", "bo": null, "cy": "2", "di": "1"},
  "conflicts": [],
  "unseated": [["bo", "1"]]
}
```
