"""Answer questions about a knitted fabric without expanding it."""

from bisect import bisect_right
from functools import lru_cache
from math import gcd
from sys import setrecursionlimit

# Blocks can be 200 deep, and older Python versions count several calls for each.
setrecursionlimit(10_000)


class Mistake(Exception):
    pass


def shifted(row, by):
    """Move a row to the right, wrapping around."""
    by %= len(row)
    return row[-by:] + row[:-by] if by else row


def add(vectors, width):
    return [sum(column) for column in zip(*vectors)] if vectors else [0] * width


class Chart:
    def __init__(self, rows):
        self.rows = rows
        self.height = len(rows)
        self.width = len(rows[0])

    def row(self, index):
        return self.rows[index]

    @lru_cache(None)
    def counts(self, color, height):
        """How often the colour appears in each column of the first `height` rows."""
        return [sum(row[c] == color for row in self.rows[:height]) for c in range(self.width)]


class Assembly:
    def __init__(self, steps, blocks, width):
        self.width = width
        self.steps = [(blocks[s["block"]], s["times"], s["flip"], s["drift"]) for s in steps]
        self.starts = [0]
        for block, times, _, _ in self.steps:
            self.starts.append(self.starts[-1] + block.height * times)
        self.height = self.starts[-1]

    def row(self, index):
        at = bisect_right(self.starts, index) - 1
        block, _, flip, drift = self.steps[at]
        copy, inner = divmod(index - self.starts[at], block.height)
        row = block.row(block.height - 1 - inner if flip == "ends" else inner)
        return shifted(row[::-1] if flip == "sides" else row, copy * drift)

    @lru_cache(None)
    def before(self, color):
        """For each step, the column counts of all steps before it. The last item is the total."""
        counts = [[0] * self.width]
        for at in range(len(self.steps)):
            whole = self.starts[at + 1] - self.starts[at]
            counts.append(add([counts[-1], self.within(color, at, whole)], self.width))
        return counts

    @lru_cache(None)
    def counts(self, color, height):
        at = bisect_right(self.starts, height) - 1
        if self.starts[at] == height:
            return self.before(color)[at]
        return add([self.before(color)[at], self.within(color, at, height - self.starts[at])], self.width)

    def within(self, color, at, height):
        """Column counts of the first `height` rows of one step."""
        block, _, flip, drift = self.steps[at]

        def one_copy(rows):
            if flip == "ends":
                kept = block.counts(color, block.height - rows)
                return [a - b for a, b in zip(block.counts(color, block.height), kept)]
            counts = block.counts(color, rows)
            return counts[::-1] if flip == "sides" else counts

        copies, rest = divmod(height, block.height)
        cycle = self.width // gcd(self.width, drift)  # copies until the drift comes round
        rounds, extra = divmod(copies, cycle)
        whole = one_copy(block.height)
        parts = [shifted(one_copy(rest), copies * drift)] if rest else []
        parts += [shifted(whole, i * drift) for i in range(extra)]
        if rounds:
            full = add([shifted(whole, i * drift) for i in range(cycle)], self.width)
            parts.append([n * rounds for n in full])
        return add(parts, self.width)


def read_blocks(pattern):
    width, blocks = pattern["width"], {}
    for block in pattern["blocks"]:
        name = block["name"]
        if name in blocks:
            raise Mistake("name used twice", name)
        if "rows" in block:
            if any(len(row) != width for row in block["rows"]):
                raise Mistake("wrong width", name)
            blocks[name] = Chart(block["rows"])
        else:
            for step in block["steps"]:
                if step["block"] not in blocks:
                    raise Mistake("unknown block", step["block"])
            blocks[name] = Assembly(block["steps"], blocks, width)
    return blocks


def inside(span, size):
    return 1 <= span[0] and span[1] <= size


def fits(question, fabric):
    if "show" in question:
        first, many = question["show"]
        return inside((first, first + many - 1), fabric.height)
    return inside(question["rows"], fabric.height) and inside(question["columns"], fabric.width)


class Mended:
    """A fabric with rectangles embroidered over it, the latest on top."""

    def __init__(self, fabric, mends):
        self.fabric = fabric
        self.height, self.width = fabric.height, fabric.width
        self.mends = mends
        edges = {0, fabric.height}
        for mend in mends:
            edges |= {mend["rows"][0] - 1, mend["rows"][1]}
        self.edges = sorted(edges)  # between two edges the same stitches are covered
        self.covers = [self.cover(top) for top in self.edges[:-1]]

    def cover(self, row):
        """The mend colour of each column in a row, or None where the yarn shows."""
        colors = [None] * self.width
        for mend in self.mends:
            if mend["rows"][0] <= row + 1 <= mend["rows"][1]:
                left, right = mend["columns"]
                colors[left - 1:right] = [mend["color"]] * (right - left + 1)
        return colors

    def row(self, index):
        cover = self.covers[bisect_right(self.edges, index) - 1]
        return "".join(over or yarn for over, yarn in zip(cover, self.fabric.row(index)))

    @lru_cache(None)
    def counts(self, color, height):
        total = [0] * self.width
        for top, bottom, cover in zip(self.edges, self.edges[1:], self.covers):
            bottom = min(bottom, height)
            if top >= bottom:
                break
            above, upto = self.fabric.counts(color, top), self.fabric.counts(color, bottom)
            for c, over in enumerate(cover):
                total[c] += upto[c] - above[c] if over is None else (bottom - top) * (over == color)
        return total


def answer(question, fabric):
    if "show" in question:
        first, many = question["show"]
        return [fabric.row(i) for i in range(first - 1, first - 1 + many)]
    (top, bottom), (left, right) = question["rows"], question["columns"]
    upto = fabric.counts(question["count"], bottom)
    above = fabric.counts(question["count"], top - 1)
    return sum(upto[left - 1:right]) - sum(above[left - 1:right])


def solve(pattern):
    try:
        blocks = read_blocks(pattern)
        if pattern["fabric"] not in blocks:
            raise Mistake("unknown block", pattern["fabric"])
        fabric = blocks[pattern["fabric"]]
        mends = pattern.get("mends", [])
        for place, mend in enumerate(mends, 1):
            if not (inside(mend["rows"], fabric.height) and inside(mend["columns"], fabric.width)):
                raise Mistake("mend outside the fabric", place)
        for place, question in enumerate(pattern["ask"], 1):
            if not fits(question, fabric):
                raise Mistake("outside the fabric", place)
    except Mistake as mistake:
        kind, where = mistake.args
        return {"mistake": kind, "where": where}
    if mends:
        fabric = Mended(fabric, mends)
    return {"answers": [answer(q, fabric) for q in pattern["ask"]]}
