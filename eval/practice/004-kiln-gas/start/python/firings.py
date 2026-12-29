"""The three kinds of firing. Each takes its own equipment and judges its own readings."""

from stock import Missing

COOL = 100


class Firing:
    def __init__(self, stock, log):
        self.stock, self.log = stock, log
        self.items = []  # in the order they were taken
        self.probes = []
        self.state = "burning"
        self.heat = None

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

    def take_probe(self):
        self.take("probe")
        self.probes.append(self.items[-1])

    def give(self, items):
        for item in reversed(list(items)):
            self.items.remove(item)
            self.stock.give(item)

    def swap(self, place):
        if not 1 <= place <= len(self.probes):
            self.log("no place")
            return
        try:
            new = self.stock.borrow("probe")
        except Missing:
            return
        old, self.probes[place - 1] = self.probes[place - 1], new
        self.items.append(new)
        self.give([old])

    def close_valves(self):
        self.give([item for item in self.items if item.startswith("V")])

    def finish(self, reason):
        self.log(reason)
        self.state = "out"
        self.give(self.items)

    def read(self, readings):
        self.heat = readings[0]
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
        self.take_probe()


class Glaze(Firing):
    """Has a probe at the top and one at the bottom, and mustn't burn unevenly."""

    def __init__(self, stock, log, shelves, target, spread):
        super().__init__(stock, log)
        self.shelves, self.target, self.spread = shelves, target, spread

    def collect(self):
        self.take("shelf", self.shelves)
        self.take("valve", 2)
        self.take_probe()
        self.take_probe()

    def read(self, readings):
        top, bottom = readings
        if self.state == "burning" and abs(top - bottom) > self.spread:
            self.heat = (top + bottom) // 2
            self.log(f"heat {self.heat}")
            self.finish("uneven")
            return
        super().read([(top + bottom) // 2])


class Tile(Firing):
    """A quick test. The tile is pulled out as soon as it's hot enough."""

    def __init__(self, stock, log, target):
        super().__init__(stock, log)
        self.target = target

    def collect(self):
        self.take_probe()
        self.take("valve")

    def reached(self):
        self.finish("done")


KINDS = {"bisque": Bisque, "glaze": Glaze, "tile": Tile}
