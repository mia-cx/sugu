# Reading seed library tags

Volunteers type a tag for every jar in the seed library. We need those tags as data, and when
a tag is wrong we need to tell the volunteer exactly where to look.

## Input

The input is one text with one tag per line. Only the newline character (U+000A) ends a line.
Every other character, however odd, is an ordinary character of the line it is in. A line that
is empty or holds nothing but spaces is skipped, but it still counts when lines are numbered.
"Space" always means U+0020 here.

A tag is a list of fields separated by `;`. A field is a name, then `=`, then a value:

```text
name=Käferbohne; from=Graz; sown=2024
```

- The first `=` in a field ends the name. Any later `=` belongs to the value.
- Spaces at both ends of a name and of a value are dropped.
- A field that is empty or holds only spaces is ignored, so a `;` at the end does no harm.
- A value may be empty. A name may not.
- Names are compared character by character. Upper and lower case differ, and so do two
  spellings that merely look the same.

`~` starts an escape, in names and values alike:

| Written | Means |
| --- | --- |
| `~;` `~=` `~~` | that character |
| `~` and a space | a space |
| `~n` | a newline |
| `~{1F331}` | the character with that Unicode number: 1 to 6 hexadecimal digits, upper or lower case |

A character written with an escape never has a special meaning and is never dropped, whichever
escape it is: `~{3B}` is a plain semicolon and `~{20}` a space that stays.

A `~` followed by anything else, or by nothing, is a bad escape. So is a number that is 0, is
above 10FFFF, or lies from D800 to DFFF. The characters after the `~` of a bad escape have
their usual meaning.

## Output

A JSON list with one object for each line that isn't skipped, in order. A good tag gives its
line number and its fields:

`{"line": 1, "tag": {"name": "Käferbohne", "from": "Graz", "sown": "2024"}}`

A tag with a problem gives only the problem:

| `problem` | `column` points at |
| --- | --- |
| `"bad escape"` | the `~` |
| `"no equals sign"` | the field's first character that isn't a space |
| `"no name"` | the `=` |
| `"name used twice"` | the first character of the second name, spaces not counted |

Lines and columns are numbered from 1. A column counts Unicode code points, so 🌱 is one
column and an `e` followed by a combining accent is two. An escape takes as many columns as it
is written with. If a tag has several problems, report the one with the lowest column. If two
share a column, it is the bad escape.

## Examples

```text
name=Käferbohne; from=Graz; sown=2024

name = Pea ~; bean mix;note=2 = 1~{bd} jars;
🌱 name=Mangold; Mangold
```

```json
[
  {"line": 1, "tag": {"name": "Käferbohne", "from": "Graz", "sown": "2024"}},
  {"line": 3, "tag": {"name": "Pea ; bean mix", "note": "2 = 1½ jars"}},
  {"line": 4, "problem": "no equals sign", "column": 17}
]
```

```text
from=Graz; from=Linz; sown=~x
=2024
```

```json
[
  {"line": 1, "problem": "name used twice", "column": 12},
  {"line": 2, "problem": "no name", "column": 1}
]
```
