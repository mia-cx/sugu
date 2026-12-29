"""Process crate cards in desk order. Failed commands leave no slip."""

from cards import Register, Rejected
from history import Journal


class Desk:
    def __init__(self, crates):
        self.register = Register(crates)
        self.journal = Journal(self.register)

    def prepare(self, command):
        """Build a change without touching the displayed cards."""
        action, *arguments = command
        if action == "seal":
            return self.register.fasten(*arguments)
        if action == "open":
            return self.register.open(*arguments)
        return self.register.pack(*arguments)

    def process(self, number, command):
        action = command[0]
        if action == "cards":
            return self.register.display()
        if action == "route":
            return self.journal.route(command[1])
        if action == "seal-log":
            return self.journal.seal_log(command[1])
        if action == "undo":
            return self.journal.undo(command[1], number)
        if action == "reinstate":
            return self.journal.reinstate(command[1])

        try:
            change = self.prepare(command)
        except Rejected as rejected:
            return str(rejected)
        return self.journal.record(number, change)


def solve(value):
    """Return one reply for each instruction on a fresh register."""
    desk = Desk(value["crates"])
    return [
        desk.process(number, command)
        for number, command in enumerate(value["commands"], 1)
    ]
