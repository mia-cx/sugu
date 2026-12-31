# Counting Unicode code points in two programs

GPT-6.3 Astra and Claude Opus 5.6 tried [two functions in ordinary Sugu](points.sg)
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

## How to count

Count each formatted caller file separately with `o200k_base`, removing whole comment
lines and keeping the final newline. The shared module costs 207 code tokens once.
To measure the cost to each caller, assume it lives in `std::text`.

- In the issue report, replace `issue.title` in the output with `first50(issue.title)`,
  `fromList(issue.title)` or `text#prefix(issue.title, 50)`. Include the relevant
  function from [main.sg](main.sg) and its imports. Spell `points#` as `text#`.
- In the editor, start with the agent's own helper in [cells.sg](../../../eval/practice/018-tag-field/start/sugu/cells.sg).
  Remove its definition and call `text#codePoints` at all four uses. Both affected files
  already import `std::text`. Keeping comments gives 4,399 and 4,263 tokens respectively.

The interpreter, direct generator and native build matched Python on 127 strings,
including empty text, combining marks, emoji sequences and UTF-8 boundaries. The three
issue reports matched Python on five titles with no labels. The editor produced the
same output as the original starter on all 47 cases, including its 22 expected failures.
