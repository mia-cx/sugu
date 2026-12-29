Our knitting machine runs from pattern files, and the fabric they describe has got so long
that I can't print it any more just to check it. I need something that reads a pattern and
answers questions about the finished fabric.

## The pattern

A pattern is a JSON object:

- `width`: how many stitches wide the fabric is, 1 to 60.
- `blocks`: a list of named pieces. A block is one of two things:
  - a chart, with `rows`: a list of strings, one per knitted row in the order they are knitted.
    Each letter A to Z is the yarn colour of one stitch, from left to right.
  - an assembly, with `steps`: things to knit one after the other. Each step has
    - `block`: the name of a block that comes **earlier in the list**
    - `times`: how many copies to knit, one after another, 1 or more
    - `flip`: `"none"`, `"sides"` (every row reads right to left instead) or `"ends"` (the
      block's last row is knitted first)
    - `drift`: 0 or more. The first copy sits where it is, the second is moved `drift`
      stitches to the right, the third twice that, and so on. What falls off the right edge
      comes back in on the left. The count starts again at every step, and the flip is done
      before the move.
- `fabric`: the name of the block that is the finished fabric.
- `ask`: a list of questions. Rows and columns are counted from 1. The first knitted row is
  row 1 and the leftmost stitch is column 1.
  - `{"show": [first, how_many]}`: the rows as they look, `how_many` of them starting at row
    `first`.
  - `{"count": "A", "rows": [from, to], "columns": [from, to]}`: how many stitches of that
    colour lie in the rectangle, both ends included. A colour that isn't there gives 0.

## The answer

`{"answers": [...]}` with one answer per question, in the same order: a list of strings for
`show`, a whole number for `count`.

If the pattern has a mistake, I only want to hear about the first one and get no answers:
`{"mistake": kind, "where": where}`. Look for them in this order: go through the blocks as
listed, and within a block check its name first and then its rows or steps in order. Then check
`fabric`, then the questions in order.

| `mistake` | when | `where` |
| --- | --- | --- |
| `"name used twice"` | an earlier block already has this name | the name |
| `"wrong width"` | a chart row is not exactly `width` letters | the chart's name |
| `"unknown block"` | a step or `fabric` names a block that isn't there, or a step names its own block or a later one | the missing name, as written |
| `"outside the fabric"` | a question reaches a row or column that doesn't exist | the question's place in the list, from 1 |

Everything else about the file can be trusted: fields are present and of the right kind,
charts have at least one row, assemblies at least one step, `from` is never above `to`, and
`how_many` is 1 to 40.

## Example

```json
{
  "width": 5,
  "blocks": [
    {"name": "arrow", "rows": ["ABBBB", "AABBB"]},
    {"name": "scarf", "steps": [
      {"block": "arrow", "times": 3, "flip": "none", "drift": 2},
      {"block": "arrow", "times": 1, "flip": "sides", "drift": 0}
    ]}
  ],
  "fabric": "scarf",
  "ask": [
    {"show": [1, 8]},
    {"count": "A", "rows": [2, 5], "columns": [1, 3]}
  ]
}
```

```json
{
  "answers": [
    ["ABBBB", "AABBB", "BBABB", "BBAAB", "BBBBA", "ABBBA", "BBBBA", "BBBAA"],
    4
  ]
}
```

And one with a mistake in it:

```json
{
  "width": 3,
  "blocks": [
    {"name": "edge", "steps": [{"block": "rib", "times": 2, "flip": "none", "drift": 0}]},
    {"name": "rib", "rows": ["ABA"]}
  ],
  "fabric": "edge",
  "ask": [{"show": [1, 1]}]
}
```

```json
{"mistake": "unknown block", "where": "rib"}
```

## How big it gets

Up to 200 blocks, 50 rows or steps in each, `drift` up to 1,000 and 300 questions. No block
comes out taller than 30,000,000 rows. Even the biggest pattern has to be answered within
3 seconds.
