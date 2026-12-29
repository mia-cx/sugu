The new label printer can't take long lines, so volunteers now break a tag over several lines.
A `~` that is the very last character of a line means that the tag goes on in the next line.
The `~` and the newline vanish, and so do all spaces at the start of the next line. A tag can
go on over any number of lines, and a line that continues a tag is never skipped, even if
nothing is on it. An escape itself can't be broken in two: `~{1F~` at the end of a line starts with a bad
escape.

Volunteers look at the file, so the numbers have to match it:

- For a good tag, `line` is the line it starts on.
- For a problem, `line` and `column` say where that character stands in the file. The first
  problem in reading order counts.

`~~` at the end of a line is still just a `~`. If the last line of the text ends in a single
`~`, there is nothing to go on with, and it is a bad escape as before. A newline after it does
make a next line, even an empty one.

Everything else stays the same.
