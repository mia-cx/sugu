"""Messages as plain text: a mention is written @{id|name}, and a plain @ as @@."""

import re

from cells import Mention, split

ID = re.compile(r"[a-z0-9-]+")
NAME = re.compile(r"[^|{}\n]+")


def read(text):
    """Turn marked-up text into cells."""
    cells, plain, at = [], "", 0
    while at < len(text):
        if text.startswith("@@", at):
            plain += "@"
            at += 2
        elif text.startswith("@{", at):
            end = text.find("}", at)
            if end < 0:
                break
            id, _, name = text[at + 2:end].partition("|")
            if ID.fullmatch(id) and NAME.fullmatch(name):
                cells += [*split(plain), Mention(id, name)]
                plain = ""
            at = end + 1
        else:
            plain += text[at]
            at += 1
    return cells + split(plain)


def write(cells):
    return "".join(
        f"@{{{cell.id}|{cell.name}}}" if isinstance(cell, Mention) else cell.replace("@", "@@")
        for cell in cells
    )
