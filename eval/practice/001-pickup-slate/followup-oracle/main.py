from pickups import locate, open_rows


class Slate:
    """Track the two ends of the current selection."""

    def __init__(self, lines, mode):
        self.mode = mode
        self.lines = lines
        self.anchor = None
        self.focus = None

    def click(self, number):
        pickup = locate(self.lines, number, self.mode)
        if isinstance(pickup, str):
            return pickup
        self.anchor = self.focus = pickup
        return list(range(pickup[0], pickup[1] + 1))

    def extend(self, number):
        pickup = locate(self.lines, number, self.mode)
        if isinstance(pickup, str):
            return pickup
        if self.anchor is None:
            self.anchor = pickup
        self.focus = pickup
        first = min(self.anchor[0], self.focus[0])
        last = max(self.anchor[1], self.focus[1])
        return list(open_rows(self.lines, first, last))

    def advance(self):
        start = 1 if self.focus is None else self.focus[1] + 1
        actor = None
        if self.mode == "breath" and self.focus is not None:
            actor = self.lines[self.focus[0] - 1][0]
        for number in open_rows(self.lines, start, len(self.lines)):
            if actor is None or self.lines[number - 1][0] == actor:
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
    slate = Slate(value["lines"], value["mode"])
    return [slate.apply(command) for command in value["actions"]]
