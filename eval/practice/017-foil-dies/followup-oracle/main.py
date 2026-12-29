"""Run a job from a flat proof through the last press operation."""

from paper import Sheet
from report import Press


class Invalid(Exception):
    """Stop the job and identify the first rejected instruction."""


def cells(left, top, mask):
    """Grid positions touched by a die, before clipping."""
    for dy, row in enumerate(mask):
        for dx, symbol in enumerate(row):
            if symbol == "#":
                yield left + dx, top + dy


def check_die(mask):
    if not mask or not mask[0]:
        raise Invalid("shape")
    if any(len(row) != len(mask[0]) for row in mask):
        raise Invalid("shape")
    if any(symbol not in ".#" for row in mask for symbol in row):
        raise Invalid("symbol")


class Job:
    def __init__(self, size):
        self.sheet = Sheet(*size)
        self.press = Press(self.sheet)
        self.proofs = []

    def register(self, marks):
        for index, (name, side, x, y) in enumerate(marks, 1):
            error = self.press.register(name, side, (x, y))
            if error:
                return {"mark": index, "error": error}
        return None

    def execute(self, number, command):
        op, *args = command
        if op == "proof":
            self.proofs.append(self.press.proof())
        elif op == "stamp":
            colour, side, x, y, mask = args
            check_die(mask)
            self.press.stamp(number, colour, side, cells(x, y, mask))
        elif op == "peel":
            side, x, y, mask = args
            check_die(mask)
            self.sheet.peel(side, cells(x, y, mask))
        elif op == "punch":
            x, y, mask = args
            check_die(mask)
            self.sheet.punch(cells(x, y, mask))
        elif op == "fold":
            if not self.sheet.fold(*args):
                raise Invalid("fold")

    def run(self, commands):
        for index, command in enumerate(commands, 1):
            try:
                self.execute(index, command)
            except Invalid as error:
                return {"command": index, "error": str(error)}
        return {"proofs": self.proofs, "final": self.press.proof()}


def solve(value):
    """Return all requested proofs and the last state, or just the first error."""
    job = Job(value["size"])
    error = job.register(value["marks"])
    if error:
        return error
    return job.run(value["commands"])
