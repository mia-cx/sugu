"""Carries out the commands of one evening."""

from firings import KINDS
from stock import Stock


class Desk:
    def __init__(self, evening):
        self.page = []
        self.stock = Stock(evening, self.log)
        self.firings = {}
        self.may_wait = evening.get("waiting", False)
        self.waiting = {}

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
        if action in ("read", "swap", "stop", "block"):
            self.try_waiting()
        return self.page

    def start(self, kind, name, *settings):
        if name in self.firings or name in self.waiting:
            self.log("busy")
            return
        firing = KINDS[kind](self.stock, self.log, *settings)
        if firing.light():
            self.firings[name] = firing
        elif self.may_wait:
            self.waiting[name] = firing
            self.log("waiting")

    def try_waiting(self):
        for name, firing in list(self.waiting.items()):
            if not firing.has_enough():
                continue
            self.log(f"try {name}")
            if firing.light():
                self.firings[name] = self.waiting.pop(name)

    def tend(self, action, name, *details):
        if action == "stop" and name in self.waiting:
            del self.waiting[name]
            self.log("stopped")
            return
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
        for name in self.waiting:
            self.log(f"{name} waiting")
