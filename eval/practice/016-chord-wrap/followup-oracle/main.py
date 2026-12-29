"""Wrap typed songs to the width of a page."""

import re

from chords import moved
from layout import wrap

SHIFT = re.compile(r" +\{([+-](?:\d|10|11))\}$")


def heading(line):
    """Return the printed heading, and by how many semitones to move the song's chords."""
    title = line[1:].strip(" ")
    shift = SHIFT.search(title)
    if shift:
        title = title[: shift.start()]
    return [title, "=" * len(title)], int(shift[1]) if shift else None


def blocks(lines):
    """Group the lines between blank lines. A heading is a block of its own."""
    block = []
    for line in lines:
        starts_song = line.startswith("# ")
        if block and (starts_song or not line.strip(" ")):
            yield block
            block = []
        if starts_song:
            yield [line]
        elif line.strip(" "):
            block.append(line)
    if block:
        yield block


def refrain(block, width):
    lines = [block[0][1:], *block[1:]]
    return [row for line in lines for row in wrap(line, width, " " * 6, " " * 8)]


def verse(block, width, number):
    rows = []
    label = f"{number}.".ljust(4)
    for line in block:
        rows += wrap(line, width, label, " " * 6)
        label = " " * 4
    return rows


def solve(text):
    first, *lines = text.split("\n")
    width, number, shift = int(first), 0, None
    printed = []
    for block in blocks(lines):
        if block[0].startswith("# "):
            number = 0
            rows, shift = heading(block[0])
            printed.append("\n".join(rows))
            continue
        if shift is not None:
            block = [moved(line, shift) for line in block]
        if block[0].startswith(">"):
            rows = refrain(block, width)
        else:
            number += 1
            rows = verse(block, width, number)
        printed.append("\n".join(rows))
    return "\n\n".join(printed)
