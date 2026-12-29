"""The message field: what the keys and the mouse do."""

import markup
from cells import Mention, split
from layout import Layout


class Field:
    def __init__(self, columns, text):
        self.columns = columns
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
        self.cells[start:end] = cells
        self.caret = self.anchor = start + len(cells)

    def type(self, text):
        self.replace(*self.selection(), split(text))

    def paste(self, text):
        self.replace(*self.selection(), markup.read(text))

    def mention(self, id, name):
        self.replace(*self.selection(), [Mention(id, name)])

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

    def all(self):
        self.anchor, self.caret = 0, len(self.cells)

    def look(self):
        layout = self.layout()
        row, column = layout.where(self.caret)
        return {"rows": layout.rows(), "caret": [row + 1, column], "selected": self.copy()}
