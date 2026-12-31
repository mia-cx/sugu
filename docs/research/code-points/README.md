# Counting Unicode code points in two programs

GPT-6.3 Astra and Claude Opus 5.6 tried [ordinary Sugu functions](points.sg)
for [#307](https://github.com/mia-cx/sugu/issues/307). Run from the repository root.

```sh
printf '%s\n' '"café"' '"e\u0301"' '""' | sugu run docs/research/code-points
```

For each JSON string, the [program](main.sg) prints the first 50 code points three
ways, then every code point as a separate string. A letter and a combining accent
count separately, so a cut after the letter leaves out the accent. This matches
Python's `title[:50]`.

| Caller | Hand-written | With `codePoints` | With `prefix` |
| --- | ---: | ---: | ---: |
| [Issue report](../real-scripts/issues.sg), cutting titles at 50 like [Python](../real-scripts/issues.py) | 434 | 416 | 357 |
| [Message editor](../../../eval/practice/018-tag-field/start/sugu), all five files | 4,135 | 4,034 | — |

The issue report currently prints the whole title in 341 tokens. The list version
splits even the part it discards. The prefix version stops at 50. The editor needs
the whole list for selection, layout and parsing mentions.

## Where to cut

The [spine label brief](../../../eval/practice/003-spine-break/brief.md) needs both
halves. [Three small functions](cut.sg) take a decoded title and an already chosen
number of code points. They leave finding and choosing the break out of the comparison.
The list took 79 tokens, a prefix and the rest took 48, and finding the byte offset
and slicing twice took 56. All three matched Python at 128 cuts on each backend.
Using just the offset in the editor would still need 83 of the original 105 tokens
to make a list, even with a starting byte to avoid scanning from the start each time.

## What the list costs

A 2,400,000-byte input line of ASCII needs a 353 MiB script budget to split. The same
byte count of 🌱 needs 92 MiB. Both include the input and the list. One MiB less
panics in each case on Linux amd64. To repeat the measurement, put this program
beside a copy of `points.sg` and pipe a single line to `sugu run --memory 353 .`.

```sugu
import points
import std::input

fn main() {
    let source = try input#line() else return
    let parts = points#codePoints(source)
    print(String#len(source), Array#len(&parts))
}
```

## How to count

Count each formatted caller file separately with `o200k_base`, removing whole comment
lines and keeping the final newline. The list and prefix functions together with
their shared helper cost 207 code tokens once.
To measure the cost to each caller, assume it lives in `std::text`.

- In the issue report, replace `issue.title` in the output with `first50(issue.title)`,
  `fromList(issue.title)` or `text#prefix(issue.title, 50)`. Include the relevant
  function from [main.sg](main.sg) and its imports. Spell `points#` as `text#`.
- In the editor, start with the agent's own helper in [cells.sg](../../../eval/practice/018-tag-field/start/sugu/cells.sg).
  Remove its definition and call `text#codePoints` at all four uses. Both affected files
  already import `std::text`. Keeping comments gives 4,399 and 4,263 tokens respectively.
- Count each exported function in [cut.sg](cut.sg) separately with `points#` spelled
  `text#`. Name the three functions that cut a title `cut` for the count.

The interpreter, direct generator and native build matched Python on 127 strings,
including empty text, combining marks, emoji sequences and UTF-8 boundaries. The three
issue reports matched Python on five titles with no labels. The editor produced the
same output as the original starter on all 47 cases, including its 22 expected failures.
