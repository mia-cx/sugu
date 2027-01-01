"""The room, its walls, and what can be wrong with its doors and fixtures."""

from dataclasses import dataclass

WALLS = ("north", "east", "south", "west")


@dataclass(frozen=True)
class Box:
    """A rectangle on the floor, measured from the north-west corner."""

    left: int
    top: int
    right: int
    bottom: int

    @property
    def area(self):
        return (self.right - self.left) * (self.bottom - self.top)

    def overlaps(self, other):
        """Touching isn't overlapping."""
        return (
            self.left < other.right and other.left < self.right
            and self.top < other.bottom and other.top < self.bottom
        )

    def side(self, wall):
        """Return where this side lies, and from where to where it runs."""
        if wall == "north":
            return self.top, self.left, self.right
        if wall == "south":
            return self.bottom, self.left, self.right
        if wall == "west":
            return self.left, self.top, self.bottom
        return self.right, self.top, self.bottom


OPPOSITE = {"north": "south", "south": "north", "west": "east", "east": "west"}


def read_fixtures(rows):
    """Return the fixtures by name, in the order of the list."""
    return {name: Box(left, top, left + width, top + depth) for name, left, top, width, depth in rows}


def misfits(floor, doors, fixtures):
    """List doors beyond their wall, then fixtures beyond the room."""
    for number, (wall, _, end) in enumerate(doors, 1):
        if end > floor.side(wall)[2]:
            yield ["door", number]
    for name, box in fixtures.items():
        if box.right > floor.right or box.bottom > floor.bottom:
            yield ["outside", name]


def clashes(floor, doors, fixtures):
    """List fixtures in each other's place, then fixtures against a door."""
    named = list(fixtures.items())
    for index, (name, box) in enumerate(named):
        for other, place in named[index + 1:]:
            if box.overlaps(place):
                yield ["overlap", name, other]
    for name, box in named:
        for number, (wall, begin, end) in enumerate(doors, 1):
            place, first, last = box.side(wall)
            if place == floor.side(wall)[0] and first < end and begin < last:
                yield ["blocks", name, number]


def problems(floor, doors, fixtures):
    """Clashes are only worth listing once everything fits into the room."""
    return list(misfits(floor, doors, fixtures)) or list(clashes(floor, doors, fixtures))
