"""The studio's equipment: numbered shelves, valves and probes, and old probes as spares."""

LETTERS = {"shelf": "S", "valve": "V", "probe": "P"}
SPARE = "X"
USES = 2  # how often a spare can be given back before it's put aside


class Missing(Exception):
    """Something that was needed couldn't be had."""


def is_spare(item):
    return item.startswith(SPARE)


class Stock:
    def __init__(self, evening, log):
        self.free = {
            "S": set(range(1, evening["shelves"] + 1)),
            "V": set(range(1, evening["valves"] + 1)),
            "P": set(range(1, evening["probes"] + 1)),
            SPARE: set(range(1, len(evening["spares"]) + 1)),
        }
        self.errors = {f"{SPARE}{n}": error for n, error in enumerate(evening["spares"], 1)}
        self.uses = dict.fromkeys(self.errors, 0)
        self.bad_checks, self.checks = set(evening["bad_checks"]), 0
        self.block_out = False
        self.log = log

    def borrow(self, kind, spare_allowed=False):
        """Take the free item with the lowest number and return its name."""
        letter = LETTERS[kind]
        if self.free[letter]:
            return self.take(letter)
        if spare_allowed and self.free[SPARE]:
            return self.borrow_spare()
        self.miss(f"no {kind}")

    def has(self, shelves, valves, probes):
        """Whether a firing could be lit now, if every check goes well."""
        spare = bool(self.free[SPARE]) and not self.block_out
        return (
            len(self.free["S"]) >= shelves
            and len(self.free["V"]) >= valves
            and len(self.free["P"]) + spare >= probes
        )

    def miss(self, row):
        self.log(row)
        raise Missing(row)

    def take(self, letter):
        number = min(self.free[letter])
        self.free[letter].remove(number)
        self.log(f"take {letter}{number}")
        return f"{letter}{number}"

    def borrow_spare(self):
        """Take spares until one passes its check."""
        if self.block_out:
            self.miss("no block")
        while self.free[SPARE]:
            spare = self.take(SPARE)
            self.checks += 1
            self.log("take B")
            if self.checks not in self.bad_checks:
                self.log("give B")
                return spare
            self.log(f"bad {spare}")
            self.log("give B")
            self.log(f"aside {spare}")
        self.miss("no probe")

    def move_block(self, out):
        if out == self.block_out:
            self.log("busy" if out else "not out")
            return
        self.block_out = out
        self.log("take B" if out else "give B")

    def true_heat(self, probe, shown):
        return shown - self.errors.get(probe, 0)

    def give(self, item):
        if is_spare(item):
            self.uses[item] += 1
            if self.uses[item] == USES:
                self.log(f"aside {item}")
                return
        self.free[item[0]].add(int(item[1:]))
        self.log(f"give {item}")
