from pickups import locate, open_rows


class Slate:
    """Track the two ends of the current selection."""

    def __init__(self, lines):
        self.lines = lines
        self.anchor = None
        self.focus = None

    def click(self, number):
        row = locate(self.lines, number)
        if isinstance(row, str):
            return row
        self.anchor = self.focus = row
        return [row]

    def extend(self, number):
        row = locate(self.lines, number)
        if isinstance(row, str):
            return row
        if self.anchor is None:
            self.anchor = row
        self.focus = row
        first, last = sorted((self.anchor, self.focus))
        return list(open_rows(self.lines, first, last))

    def advance(self):
        start = 1 if self.focus is None else self.focus + 1
        for number in open_rows(self.lines, start, len(self.lines)):
            return self.click(number)
        return "end"

    def apply(self, command):
        if command[0] == "next":
            return self.advance()
        if command[0] == "extend":
            return self.extend(command[1])
        return self.click(command[1])


def solve(value):
    """Return one selection or error for each command on a fresh slate."""
    slate = Slate(value["lines"])
    return [slate.apply(command) for command in value["actions"]]
