"""Replay the engineer's commands and collect the equipment log."""

from booth import Booth
from rack import Rack


class Desk:
    def __init__(self, slots, heads):
        self.rack = Rack(slots, heads)
        self.booths = {}

    def execute(self, command, fault):
        """Each command starts a fresh page of the log."""
        self.rack.log = []
        action = command[0]
        if action == "audit":
            return [self.booths[name].report() for name in sorted(self.booths)]
        if action == "shutdown":
            self.shutdown()
            return self.rack.log

        name = command[1]
        if name not in self.booths:
            self.booths[name] = Booth(name, self.rack)
        booth = self.booths[name]
        if action == "begin":
            booth.begin(command[2])
        elif action == "step":
            booth.step(fault)
        elif action == "cancel":
            booth.cancel()
        elif action == "stop":
            booth.stop()

        if booth.empty():
            del self.booths[name]
        return self.rack.log

    def shutdown(self):
        """Clear staged work at every booth before stopping any live audio."""
        names = sorted(self.booths)
        for name in names:
            booth = self.booths[name]
            if booth.pending:
                self.rack.log.append(["cancel", name])
                booth.discard()
        for name in names:
            booth = self.booths[name]
            if booth.live:
                self.rack.log.append(["stop", name])
                booth.live.close(self.rack)
        self.booths.clear()


def solve(value):
    """Return one page per command, even when a command does nothing."""
    desk = Desk(value["slots"], value["heads"])
    faults = set(value["faults"])
    return [
        desk.execute(command, number in faults)
        for number, command in enumerate(value["commands"], 1)
    ]
