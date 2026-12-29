"""A flat sheet with printable front and back faces."""

from dataclasses import dataclass, field


@dataclass
class Surface:
    stamp: int | None = None
    marks: list[str] = field(default_factory=list)


@dataclass
class Layer:
    top: Surface = field(default_factory=Surface)
    bottom: Surface = field(default_factory=Surface)


class Sheet:
    def __init__(self, width, height):
        self.width = width
        self.height = height
        self.cells = {
            (x, y): Layer()
            for y in range(height)
            for x in range(width)
        }

    def exposed(self, side, position):
        """Look directly through holes. Off-sheet positions are empty too."""
        cell = self.cells.get(position)
        if cell is None:
            return None
        return cell.top if side == "T" else cell.bottom

    def punch(self, positions):
        """Cut holes in the sheet."""
        for position in positions:
            self.cells.pop(position, None)
