"""The three kinds of firing. Each takes its own equipment and judges its own readings."""

from stock import Missing, is_spare

COOL = 100


class Firing:
    shelves, valve_count, probe_count = 0, 1, 1

    def __init__(self, stock, log):
        self.stock, self.log = stock, log
        self.items = []  # in the order they were taken
        self.probes = []
        self.state = "burning"
        self.heat = None

    def has_enough(self):
        return self.stock.has(self.shelves, self.valve_count, self.probe_count)

    def light(self):
        """Take everything that's needed, or put it all back. Tell whether it worked."""
        try:
            self.collect()
        except Missing:
            self.give(self.items)
            return False
        self.log("lit")
        return True

    def take(self, kind, count=1):
        for _ in range(count):
            self.items.append(self.stock.borrow(kind))

    def take_probe(self, others=()):
        """Take a probe to be used together with the others. Only one of them may be a spare."""
        probe = self.stock.borrow("probe", spare_allowed=not any(map(is_spare, others)))
        self.items.append(probe)
        return probe

    def give(self, items):
        for item in reversed(list(items)):
            self.items.remove(item)
            self.stock.give(item)

    def swap(self, place):
        if not 1 <= place <= len(self.probes):
            self.log("no place")
            return
        old = self.probes[place - 1]
        try:
            self.probes[place - 1] = self.take_probe([p for p in self.probes if p != old])
        except Missing:
            return
        self.give([old])

    def close_valves(self):
        self.give([item for item in self.items if item.startswith("V")])

    def finish(self, reason):
        self.log(reason)
        self.state = "out"
        self.give(self.items)

    def read(self, shown):
        self.judge([self.stock.true_heat(*pair) for pair in zip(self.probes, shown)])

    def judge(self, heats):
        """Act on the true temperatures at the probes."""
        self.heat = sum(heats) // len(heats)
        self.log(f"heat {self.heat}")
        if self.state == "burning" and self.heat >= self.target:
            self.reached()
        elif self.state == "cooling" and self.heat <= COOL:
            self.finish("done")

    def reached(self):
        self.log("hot")
        self.state = "cooling"
        self.close_valves()


class Bisque(Firing):
    def __init__(self, stock, log, shelves, target):
        super().__init__(stock, log)
        self.shelves, self.target = shelves, target

    def collect(self):
        self.take("shelf", self.shelves)
        self.take("valve")
        self.probes = [self.take_probe()]


class Glaze(Firing):
    """Has a probe at the top and one at the bottom, and mustn't burn unevenly."""

    valve_count, probe_count = 2, 2

    def __init__(self, stock, log, shelves, target, spread):
        super().__init__(stock, log)
        self.shelves, self.target, self.spread = shelves, target, spread

    def collect(self):
        self.take("shelf", self.shelves)
        self.take("valve", self.valve_count)
        top = self.take_probe()
        self.probes = [top, self.take_probe([top])]

    def judge(self, heats):
        top, bottom = heats
        if self.state == "burning" and abs(top - bottom) > self.spread:
            self.heat = (top + bottom) // 2
            self.log(f"heat {self.heat}")
            self.finish("uneven")
            return
        super().judge(heats)


class Tile(Firing):
    """A quick test. The tile is pulled out as soon as it's hot enough."""

    def __init__(self, stock, log, target):
        super().__init__(stock, log)
        self.target = target

    def collect(self):
        self.probes = [self.take_probe()]
        self.take("valve")

    def reached(self):
        self.finish("done")


KINDS = {"bisque": Bisque, "glaze": Glaze, "tile": Tile}
