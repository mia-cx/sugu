# Lantern has four parts again

Our theatre swaps prop lists with the lending house as one text file, the
sheet. The program that reads and changes our copy mangles some of it. The
lantern has three parts: a dome, a wick that's described as `wick; waxed`, and a
tin. In our program it has four, and one of them ends in a backslash. Other
props have a stray `\n` in the middle of a note. It's only a few
props, never short ones. If I put one more letter in front of the text it's
often fine. And once we add something to a broken one, the lending house sees the
mess as well.

They say that their files are right, and they are. I checked them against the
format below. **Please find out what's wrong and repair it.** Everything that
works has to stay as it is, and the files we write have to come out exactly as
described here, because they compare them line by line.

## The sheet

```text
# spring season
prop 12
name=Lantern
parts=glass dome, broken;wick\
 ; waxed;tin

prop 7
name=Ladder
```

- Every line ends with a line break. That's always a single line feed (U+000A), here and in
  the commands. Empty lines and lines that begin with `#` mean
  nothing but have to stay where they are.
- `prop` and a number from 1 to 9999 begin a prop. Its fields follow. Each number
  appears once.
- A field is a name of 1 to 20 lowercase letters, `=`, and one or more parts with `;`
  between them. A prop has each field at most once. A part can be empty.
- In a part, `\;` stands for a semicolon, `\n` for a line break and `\\` for a
  backslash. In front of anything else, and at the very end of a field, a backslash
  is just a backslash.
- A long field is folded. Each line that begins with a space carries on the field
  above it. Take away the line break and that one space, and nothing else, to get the
  field back in one piece. A field can be folded anywhere after its `=`, even between
  any two characters of a part, and the lines can have any length. At least one
  character follows the space.

When we write a field, we always write `\;`, `\n` and `\\` for those three characters,
and nothing else gets a backslash. Every line of it but the last is exactly 30
characters long, counting the space at the start of a carried on line. We fold there
even if it's in the middle of a `\;`.

## The program

It gets a JSON object with `file`, the whole sheet as one string of up to 20,000
characters, and `commands`, up to 100 of these:

- `["show", prop, field]` answers with the list of parts, or an empty list if there's
  no such prop or field.
- `["find", text]` answers with the numbers of the props that have a part which is
  exactly this text, in any field, in the order of the sheet and each once.
- `["set", prop, field, parts]` replaces all parts of the field. A new field goes
  directly below the prop's last one, or below the `prop` line if it has none. An
  empty list of parts removes the field and its lines. The answer is `"ok"`, also if
  there was nothing to remove.
- `["add", prop, field, part]` adds one part at the end of the field. If there's no such
  field yet, it does the same as `set` with this one part.

Set and add answer `"no prop"` and change nothing if the prop isn't there.

Everything is printable ASCII, apart from line breaks. A command has at most 20
parts of up to 200 characters. The file is always in the format above.

The program returns `answers`, one per command, and `file`, the sheet at the end. A
field that was set or added to is written anew, even if it has the same parts as
before. All other lines stay exactly as they came, also where they're folded.

## What should come out

```json
{
  "file": "# spring season\nprop 12\nname=Lantern\nparts=glass dome, broken;wick\\\n ; waxed;tin\n\nprop 7\nname=Ladder\n",
  "commands": [["show", 12, "parts"], ["find", "wick; waxed"]]
}
```

```json
{
  "answers": [["glass dome, broken", "wick; waxed", "tin"], [12]],
  "file": "# spring season\nprop 12\nname=Lantern\nparts=glass dome, broken;wick\\\n ; waxed;tin\n\nprop 7\nname=Ladder\n"
}
```

This one works already:

```json
{
  "file": "prop 3\nname=Sceptre\n# ask Ida\n\nprop 4\n",
  "commands": [
    ["add", 3, "note", "gold paint; comes off\nkeep it dry"],
    ["add", 5, "note", "lost"],
    ["set", 4, "name", ["Crown"]],
    ["show", 3, "note"]
  ]
}
```

```json
{
  "answers": ["ok", "no prop", "ok", ["gold paint; comes off\nkeep it dry"]],
  "file": "prop 3\nname=Sceptre\nnote=gold paint\\; comes off\\nk\n eep it dry\n# ask Ida\n\nprop 4\nname=Crown\n"
}
```
