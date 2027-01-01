"""A prop sheet as a list of entries. Whatever isn't changed keeps its lines."""

from dataclasses import dataclass, field as made_from

from fields import fold, join_parts, split_parts


@dataclass
class Entry:
    """A prop line, a field, or a line without meaning, with its lines in the file."""

    lines: list
    prop: int | None = None
    name: str | None = None
    parts: list = made_from(default_factory=list)

    def carry_on(self, line):
        """A folded line goes on with the last part and may bring more."""
        first, *others = split_parts(line[1:])
        self.lines.append(line)
        self.parts[-1] += first
        self.parts += others


def field(prop, name, parts):
    return Entry(fold(f"{name}={join_parts(parts)}"), prop, name, parts)


def read(text):
    entries = []
    prop = None
    for line in text.splitlines():
        if line.startswith(" "):
            entries[-1].carry_on(line)
        elif line.startswith("prop "):
            prop = int(line[5:])
            entries.append(Entry([line], prop))
        elif not line or line.startswith("#"):
            entries.append(Entry([line]))
        else:
            name, _, text = line.partition("=")
            entries.append(Entry([line], prop, name, split_parts(text)))
    return entries


def write(entries):
    return "".join(line + "\n" for entry in entries for line in entry.lines)
