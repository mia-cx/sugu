The old cue printer has room for a single repeat digit. Can you turn
one line from the stage manager into one line for the printer?

```text
GO,"GO",/,GO
```

```text
"GO"*2;/;"GO"
```

```text
"Q,2","He said ""go""",/
```

```text
"Q,2";"He said ""go""";/
```

Input is plain text, 0 to 2,000 printable ASCII characters, with no
line ending. Read one or more fields separated by commas.

- A bare call is one or more uppercase letters A–Z.
- A quoted call starts and ends with a double quote. Inside, anything
  is literal, even a comma or a space. Write a double quote twice to
  include it in the name. The decoded name must be nonempty.
- A bare `/` is a pause. A quoted slash is a name.

No padding or other syntax is allowed. At the first invalid field
return only `BAD n`, where n counts fields from 1. Empty input fails
at 1. An empty field, missing closing quote or junk after a closing
quote all fail at that field.

Print every name quoted, doubling literal double quotes. Group adjacent
calls with identical decoded names, case and spaces included. Print as
many full groups of nine as possible, then any remainder. Append
`*n` outside the quotes for groups of 2 to 9, nothing for a single.
Print every pause as `/` and never group across it. Join the printed
pieces with semicolons and no added spaces.
