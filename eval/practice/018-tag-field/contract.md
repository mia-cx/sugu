# What the starter does

The starter carries out all actions as the brief describes, for text without characters made of
several code points and without broken mentions. It splits a text that is put in into
characters by the right rule. All of this stays. It has three defects.

**Joining.** Cells that are put in are only split among themselves. After a change, the cells to
the left and right of it stay as they were, and the cursor stands right behind what was put in.
So a code point that belongs to the character before it stays a thing of its own when it arrives
separately, or when something between the two is deleted.

**Columns.** A character takes as many columns as it has code points, and a mention as many as
`[name]` has code points. This decides where rows are broken, where a click, `up` and `down` land,
and the column that `look` shows. The rows themselves still print every character.

**Broken mentions.** When reading marked-up text, `@{` always starts a mention that goes to the
next `}`. If what is between them isn't a proper id and name, all of it is left out, from the `@`
to the `}`. If there is no `}` any more, the rest of the text is left out. A plain `@` before
anything else stays.

The starter fails exactly these cases:

```text
fails = ["example-tablet-accent", "example-program-code", "accent-joins-what-was-there", "accent-in-the-middle", "family-typed-in-pieces", "glue-pulls-in-what-follows", "skin-tone-after-paste", "deleting-lets-things-join", "deleting-a-selection-lets-things-join", "edges-of-the-joining-ranges", "nothing-joins-a-mention-or-newline", "accent-at-the-start", "mention-between-glue-and-character", "emoji-rows", "accents-in-rows", "accents-in-a-name", "up-and-down-past-emoji", "half-a-mention", "broken-then-proper", "mention-inside-a-broken-one", "broken-by-a-newline", "json-in-a-message"]
```
