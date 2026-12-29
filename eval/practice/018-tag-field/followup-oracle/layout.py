"""Rows on the screen, and which place in the message is where."""

from bisect import bisect_right

from cells import Mention, width


class Layout:
    def __init__(self, cells, columns):
        self.cells = cells
        self.starts = [0]  # the index of the first cell of each row
        used, after_space = 0, None
        for index, cell in enumerate(cells):
            if cell == "\n":
                self.starts.append(index + 1)
                used, after_space = 0, None
                continue
            if cell == " ":
                after_space = index + 1
            elif used + width(cell) > columns and index > self.starts[-1]:
                start = after_space or index
                if self.columns(start, index) + width(cell) > columns:
                    if start < index:
                        self.starts.append(start)
                    start = index
                self.starts.append(start)
                used, after_space = self.columns(start, index), None
            used += width(cell)

    def columns(self, start, end):
        return sum(map(width, self.cells[start:end]))

    def last_place(self, row):
        """The last place that belongs to a row. The one after its last cell is in the next row."""
        return self.starts[row + 1] - 1 if row + 1 < len(self.starts) else len(self.cells)

    def where(self, place):
        """The row and column of a place in the message."""
        row = bisect_right(self.starts, place) - 1
        return row, self.columns(self.starts[row], place)

    def place_at(self, row, column):
        """The place nearest to a column of a row."""
        row = min(max(row, 0), len(self.starts) - 1)
        for place in range(self.starts[row], self.last_place(row)):
            size = width(self.cells[place])
            if 2 * column < size or column < 1:
                return place
            column -= size
        return self.last_place(row)

    def mention_at(self, row, column):
        """The place before the mention that this column is on, if there is one."""
        row = min(max(row, 0), len(self.starts) - 1)
        end = self.starts[row + 1] if row + 1 < len(self.starts) else len(self.cells)
        for place in range(self.starts[row], end):
            size = width(self.cells[place])
            if 0 <= column < size:
                return place if isinstance(self.cells[place], Mention) else None
            column -= size
        return None

    def rows(self):
        ends = [*self.starts[1:], len(self.cells)]
        return ["".join(map(str, self.cells[a:b])).rstrip("\n") for a, b in zip(self.starts, ends)]
