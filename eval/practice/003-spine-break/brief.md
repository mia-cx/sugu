## Bindery ticket 381 • spine labels

This one came back as overflow. It should have printed on two lines.

```json
{"title":"詩|月光","width":2}
```

```json
["詩","月光"]
```

We also had a title where the break came out one character too far
along. Please fix the label cutter and keep these rules.

We send a JSON object with `title` (0–500 Unicode code points, no line
breaks) and `width` (a whole number from 1 to 80). Count one space per
code point, even for combining marks. Keep every space and character
exactly as entered, apart from the following controls.

- `|` marks somewhere we can break. Remove all such marks, including
  consecutive ones and ones at either end.
- `\|` prints a bar and `\\` prints a backslash. For any other escape,
  even a backslash at the very end, return `{"escape": n}` with the
  position of the first offending backslash in the original title,
  counting from 1. Check the whole title before trying to fit it.

Return a JSON list of strings. If the decoded title fits, give us one
line, even for an empty title. Otherwise split at the last mark in the
original that lets both lines fit. If none works, return
`{"overflow": true}`.

This label already prints correctly.

```json
{"title":"A\\|B|C","width":4}
```

```json
["A|BC"]
```
