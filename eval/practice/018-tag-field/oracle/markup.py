"""Messages as plain text: a mention is written @{id|name}, and a plain @ as @@."""

import re

from cells import Mention, split

PIECE = re.compile(r"@@|@\{([a-z0-9-]+)\|([^|{}\n]+)\}")


def read(text):
    """Turn marked-up text into cells. What isn't a proper mention stays as it is."""
    cells, plain, at = [], "", 0
    for piece in PIECE.finditer(text):
        plain += text[at:piece.start()]
        at = piece.end()
        if piece[0] == "@@":
            plain += "@"
        else:
            cells += [*split(plain), Mention(piece[1], piece[2])]
            plain = ""
    return cells + split(plain + text[at:])


def write(cells):
    return "".join(
        f"@{{{cell.id}|{cell.name}}}" if isinstance(cell, Mention) else cell.replace("@", "@@")
        for cell in cells
    )
