"""A prop sheet as a list of entries. Whatever isn't changed keeps its lines."""

from dataclasses import dataclass

from fields import fold, join_parts, split_parts, unfold


@dataclass
class Entry:
    """A prop line, a field, or a line without meaning, with its lines in the file."""

    lines: list
    prop: int | None = None
    name: str | None = None

    @property
    def parts(self):
        """Only the joined lines tell where an escape ends."""
        return split_parts(unfold(self.lines).partition("=")[2])


def field(prop, name, parts):
    return Entry(fold(f"{name}={join_parts(parts)}"), prop, name)


def read(text):
    entries = []
    prop = None
    for line in text.splitlines():
        if line.startswith(" "):
            entries[-1].lines.append(line)
        elif line.startswith("prop "):
            prop = int(line[5:])
            entries.append(Entry([line], prop))
        elif not line or line.startswith("#"):
            entries.append(Entry([line]))
        else:
            entries.append(Entry([line], prop, line.partition("=")[0]))
    return entries


def write(entries):
    return "".join(line + "\n" for entry in entries for line in entry.lines)
