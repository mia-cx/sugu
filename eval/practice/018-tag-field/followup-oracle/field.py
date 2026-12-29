"""The message field: what the keys and the mouse do."""

from itertools import accumulate, takewhile

import markup
from cells import Mention, length, rejoin, split
from layout import Layout


class Field:
    def __init__(self, columns, text, limit):
        self.columns = columns
        self.limit = limit
        self.cells = markup.read(text)
        self.caret = self.anchor = len(self.cells)
        self.goal = None  # the column that up and down try to keep

    def layout(self):
        return Layout(self.cells, self.columns)

    def selection(self):
        return min(self.anchor, self.caret), max(self.anchor, self.caret)

    # Changing the message

    def replace(self, start, end, cells):
        """Put cells in place of others, with the caret behind them."""
        before, after = self.cells[:start] + cells, self.cells[end:]
        self.cells = rejoin(before + after)
        # Behind them can be in the middle of a character now. Then go behind that one.
        size, place = sum(map(size_of, before)), 0
        while size > 0:
            size -= size_of(self.cells[place])
            place += 1
        self.caret = self.anchor = place

    def fits(self, cells):
        """Whether the message is within its limit with these cells instead of what's selected."""
        if self.limit is None:
            return True
        start, end = self.selection()
        return length(rejoin(self.cells[:start] + cells + self.cells[end:])) <= self.limit

    def put_in(self, cells):
        count = len(cells)
        if self.limit is not None:
            # At most one character joins at either end, so longer beginnings can't fit.
            start, end = self.selection()
            room = self.limit - length(self.cells[:start]) - length(self.cells[end:]) + 2
            sizes = accumulate(length([cell]) for cell in cells)
            count = sum(1 for _ in takewhile(lambda size: size <= room, sizes))
        while count and not self.fits(cells[:count]):
            count -= 1
        self.replace(*self.selection(), cells[:count])

    def type(self, text):
        self.put_in(split(text))

    def paste(self, text):
        self.put_in(markup.read(text))

    def mention(self, id, name):
        if self.fits([Mention(id, name)]):
            self.put_in([Mention(id, name)])

    def back(self):
        start, end = self.selection()
        self.replace(max(start - (start == end), 0), end, [])

    def delete(self):
        start, end = self.selection()
        self.replace(start, end + (start == end), [])

    def copy(self):
        start, end = self.selection()
        return markup.write(self.cells[start:end])

    def cut(self):
        copied = self.copy()
        self.replace(*self.selection(), [])
        return copied

    def send(self):
        sent = markup.write(self.cells)
        self.replace(0, len(self.cells), [])
        return sent

    # Moving about

    def go(self, place, extend):
        self.caret = place
        if not extend:
            self.anchor = place

    def left(self, extend):
        start, end = self.selection()
        if start < end and not extend:
            self.go(start, extend)
        else:
            self.go(max(self.caret - 1, 0), extend)

    def right(self, extend):
        start, end = self.selection()
        if start < end and not extend:
            self.go(end, extend)
        else:
            self.go(min(self.caret + 1, len(self.cells)), extend)

    def home(self, extend):
        layout = self.layout()
        self.go(layout.starts[layout.where(self.caret)[0]], extend)

    def end(self, extend):
        layout = self.layout()
        self.go(layout.last_place(layout.where(self.caret)[0]), extend)

    def up(self, extend):
        self.climb(-1, extend)

    def down(self, extend):
        self.climb(1, extend)

    def climb(self, by, extend):
        layout = self.layout()
        row, column = layout.where(self.caret)
        if self.goal is None:
            self.goal = column
        if 0 <= row + by < len(layout.starts):
            self.go(layout.place_at(row + by, self.goal), extend)
        else:
            self.go(self.caret, extend)

    def click(self, row, column, extend):
        self.go(self.layout().place_at(row - 1, column), extend)

    def double(self, row, column):
        layout = self.layout()
        place = layout.mention_at(row - 1, column)
        if place is not None:
            self.anchor, self.caret = place, place + 1
            return
        start = end = layout.place_at(row - 1, column)
        while start > 0 and in_word(self.cells[start - 1]):
            start -= 1
        while end < len(self.cells) and in_word(self.cells[end]):
            end += 1
        self.anchor, self.caret = start, end

    def all(self):
        self.anchor, self.caret = 0, len(self.cells)

    def look(self):
        layout = self.layout()
        row, column = layout.where(self.caret)
        return {"rows": layout.rows(), "caret": [row + 1, column], "selected": self.copy()}


def in_word(cell):
    return not isinstance(cell, Mention) and cell not in (" ", "\n")


def size_of(cell):
    """How many code points a cell has. A mention counts as one."""
    return 1 if isinstance(cell, Mention) else len(cell)
