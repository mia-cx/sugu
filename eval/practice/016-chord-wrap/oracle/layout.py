"""Break lines of text between words, with chords above the letters they belong to."""

import re

CHORD = re.compile(r"\[([^ \[\]]+)\]")


class Row:
    """A row of text and the row of chords above it."""

    def __init__(self, start):
        self.text = start
        self.chords = ""
        self.empty = True

    def add(self, word):
        """Put a word at the end, and pull it apart where its chords come too close."""
        letters, *marked = CHORD.split(word)
        text = self.text if self.empty else self.text + " "
        chords, begin = self.chords, len(text)
        text += letters
        for i in range(0, len(marked), 2):
            chord, letters = marked[i], marked[i + 1]
            gap = max(0, len(chords) + 1 - len(text)) if chords else 0
            inside = text[begin:].strip(" ") and any(marked[i + 1::2])
            text += ("-" if inside else " ") * gap
            chords = chords.ljust(len(text)) + chord
            text += letters
        self.text, self.chords, self.empty = text, chords, False

    def width(self):
        return max(len(self.text), len(self.chords))

    def copy(self):
        other = Row(self.text)
        other.chords, other.empty = self.chords, self.empty
        return other

    def printed(self):
        text = self.text.rstrip(" ")
        if not self.chords:
            return [text]
        return [self.chords, text] if text else [self.chords]


def wrap(line, width, first, rest):
    """Return the rows for one line. `first` and `rest` are what the rows start with."""
    rows, row = [], Row(first)
    for word in filter(None, line.split(" ")):
        longer = row.copy()
        longer.add(word)
        if not row.empty and longer.width() > width:
            rows.append(row)
            longer = Row(rest)
            longer.add(word)
        row = longer
    return [printed for row in [*rows, row] for printed in row.printed()]
