"""What a message is made of: characters as people see them, and mentions."""

from dataclasses import dataclass

GLUE = "\u200d"


@dataclass(frozen=True)
class Mention:
    id: str
    name: str

    def __str__(self):
        return f"[{self.name}]"


def joins(code_point):
    """Whether this code point belongs to the character before it."""
    return (
        "\u0300" <= code_point <= "\u036f"
        or "\ufe00" <= code_point <= "\ufe0f"
        or "\U0001f3fb" <= code_point <= "\U0001f3ff"
        or code_point == GLUE
    )


def split(text):
    """Split a text into its characters."""
    cells = []
    for code_point in text:
        glued = cells and cells[-1] != "\n" and (joins(code_point) or cells[-1].endswith(GLUE))
        if glued and code_point != "\n":
            cells[-1] += code_point
        else:
            cells.append(code_point)
    return cells


def rejoin(cells):
    """Join characters that have come to stand next to each other."""
    joined, text = [], ""
    for cell in cells:
        if isinstance(cell, Mention):
            joined += [*split(text), cell]
            text = ""
        else:
            text += cell
    return joined + split(text)


def length(cells):
    """How many characters a message has, counting mentions by their names."""
    return sum(len(split(cell.name)) if isinstance(cell, Mention) else 1 for cell in cells)


def width(cell):
    """The columns a cell takes up on the screen."""
    if cell == "\n":
        return 0
    return len(split(str(cell))) if isinstance(cell, Mention) else 1
