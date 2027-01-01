# The program as it is

The commands, their answers, the place of new fields, writing and folding work, and
lines that aren't changed are kept. All of that has to stay.

The defect is in reading. The program resolves the codes of each line by itself and then
puts the lines together. If a field is folded between a backslash and the character
that belongs to it, the backslash stays in the text as an ordinary one, and the
character begins the next line with its bare meaning: a semicolon splits the part, an
`n` is a letter, and a second backslash is a backslash of its own, or begins a code
with what follows. Show and find give wrong answers, and add writes the damage into the
file. A field that was written by the program itself in the same session is fine,
because it isn't read again.

The repair is to join the lines before looking for codes. Changing where we fold is no
repair: the lending house folds where it likes.

```text
fails = ["example-lantern", "torn-line-break", "torn-backslashes", "whole-codes-at-the-fold", "one-letter-lines", "add-to-a-torn-field", "fold-of-theirs-stays"]
```
