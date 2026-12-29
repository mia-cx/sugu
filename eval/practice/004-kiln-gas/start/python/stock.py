"""The studio's equipment: numbered shelves, valves and probes."""

LETTERS = {"shelf": "S", "valve": "V", "probe": "P"}


class Missing(Exception):
    """Something that was needed couldn't be had."""


class Stock:
    def __init__(self, shelves, valves, probes, log):
        self.free = {
            "S": set(range(1, shelves + 1)),
            "V": set(range(1, valves + 1)),
            "P": set(range(1, probes + 1)),
        }
        self.log = log

    def borrow(self, kind):
        """Take the free item with the lowest number and return its name."""
        letter = LETTERS[kind]
        if not self.free[letter]:
            self.log(f"no {kind}")
            raise Missing(kind)
        number = min(self.free[letter])
        self.free[letter].remove(number)
        self.log(f"take {letter}{number}")
        return f"{letter}{number}"

    def give(self, item):
        self.free[item[0]].add(int(item[1:]))
        self.log(f"give {item}")
