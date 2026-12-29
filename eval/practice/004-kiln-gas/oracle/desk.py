"""Carries out the commands of one evening."""

from firings import KINDS
from stock import Stock


class Desk:
    def __init__(self, evening):
        self.page = []
        self.stock = Stock(evening, self.log)
        self.firings = {}

    def log(self, row):
        self.page.append(row)

    def do(self, command):
        """Carry out one command and return what was logged."""
        self.page = []
        action, *details = command
        if action in KINDS:
            self.start(action, *details)
        elif action == "list":
            self.list()
        elif action == "block":
            self.stock.move_block(details == ["out"])
        else:
            self.tend(action, *details)
        return self.page

    def start(self, kind, name, *settings):
        if name in self.firings:
            self.log("busy")
            return
        firing = KINDS[kind](self.stock, self.log, *settings)
        if firing.light():
            self.firings[name] = firing

    def tend(self, action, name, *details):
        firing = self.firings.get(name)
        if not firing:
            self.log("not firing")
            return
        if action == "read":
            firing.read(*details)
        elif action == "swap":
            firing.swap(*details)
        elif action == "stop":
            firing.finish("stopped")
        if firing.state == "out":
            del self.firings[name]

    def list(self):
        for name, firing in self.firings.items():
            heat = "-" if firing.heat is None else firing.heat
            self.log(f"{name} {firing.state} {heat} {' '.join(firing.probes)}")
