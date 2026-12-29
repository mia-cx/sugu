"""A grid of paper stacks. Each stack runs from the table to the viewer."""

from dataclasses import dataclass, field


@dataclass
class Surface:
    stamp: int | None = None
    marks: list[str] = field(default_factory=list)


@dataclass
class Layer:
    top: Surface = field(default_factory=Surface)
    bottom: Surface = field(default_factory=Surface)

    def turn(self):
        """Flip both the printed image and all marks on this piece of paper."""
        return Layer(self.bottom, self.top)


class Fold:
    """Map old sheet positions to the retained rectangle."""

    def __init__(self, edge, amount, width, height):
        self.horizontal = edge in ("L", "R")
        self.near = edge in ("L", "T")
        self.amount = amount
        self.span = width if self.horizontal else height
        self.width = width - amount if self.horizontal else width
        self.height = height if self.horizontal else height - amount

    def fits(self):
        return 0 < self.amount <= self.span // 2

    def place(self, x, y):
        """Return the new coordinates and whether this stack moves."""
        old = x if self.horizontal else y
        distance = old if self.near else self.span - old - 1
        moving = distance < self.amount
        if moving:
            offset = self.amount - distance - 1
        else:
            offset = distance - self.amount
        new = offset if self.near else self.span - self.amount - offset - 1
        if self.horizontal:
            return new, y, moving
        return x, new, moving


class Sheet:
    def __init__(self, width, height):
        self.width = width
        self.height = height
        self.stacks = {
            (x, y): [Layer()]
            for y in range(height)
            for x in range(width)
        }

    def exposed(self, side, position):
        """Look directly through holes. Off-sheet positions are empty too."""
        stack = self.stacks.get(position)
        if not stack:
            return None
        return stack[-1].top if side == "T" else stack[0].bottom

    def punch(self, positions):
        """Punch through every layer at once."""
        for position in positions:
            self.stacks.pop(position, None)

    def fold(self, edge, amount, direction):
        crease = Fold(edge, amount, self.width, self.height)
        if not crease.fits():
            return False

        fixed = {}
        moving = {}
        for (x, y), stack in self.stacks.items():
            col, row, turns = crease.place(x, y)
            if turns:
                moving[col, row] = [layer.turn() for layer in reversed(stack)]
            else:
                fixed[col, row] = stack
        for position, flap in moving.items():
            base = fixed.get(position, [])
            fixed[position] = flap + base if direction == "under" else base + flap

        self.width = crease.width
        self.height = crease.height
        self.stacks = fixed
        return True

    def peel(self, side, positions):
        """Remove one outer layer at each covered cell."""
        for position in positions:
            stack = self.stacks.get(position)
            if stack:
                stack.pop(-1 if side == "T" else 0)
                if not stack:
                    del self.stacks[position]
