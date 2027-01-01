# Lost spaces

The lending house's mail program cuts spaces off the ends of lines. So no line of a
field that we write may end in a space any more, whether the field is folded there
or ends there.

They have a new code for that: `\s` stands for a space. We have to read it anywhere
in a field. When we write, we use it only where a line would otherwise end in a space.
That last space becomes `\s`. If the line gets longer than 30 characters by this, the
backslash stays as the 30th and the `s` begins the text of the next line, which is
then filled up to 30 as always.

Everything else stays. Lines that we don't write anew are left alone, even if they end
in a space, and that space still counts when we read them.
