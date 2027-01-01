"""Divide the floor into tiles and sort the pieces for the saw."""

from collections import Counter
from dataclasses import dataclass

from room import Box


@dataclass(frozen=True)
class Piece:
    """What is left of one tile. Nothing at all when its area is 0."""

    width: int
    depth: int
    area: int

    def kind(self, tile):
        if not self.area:
            return "none"
        if self.area < self.width * self.depth:
            return "shaped"
        return "whole" if [self.width, self.depth] == tile else "straight"


def strips(length, tile, start):
    """Return begin and end of each column or row, from wall to wall."""
    lines = [0, *range(start or tile, length, tile), length]
    return list(zip(lines, lines[1:]))


def cut(place, fixtures):
    """Take the fixtures out of a tile and measure the smallest rectangle around the rest."""
    near = [box for box in fixtures if box.overlaps(place)]
    if not near:
        return Piece(place.right - place.left, place.bottom - place.top, place.area)

    # Between two neighbouring edges the floor is either all free or all taken.
    across = sorted({place.left, place.right, *(min(max(x, place.left), place.right) for b in near for x in (b.left, b.right))})
    down = sorted({place.top, place.bottom, *(min(max(y, place.top), place.bottom) for b in near for y in (b.top, b.bottom))})
    cells = [
        Box(left, top, right, bottom)
        for left, right in zip(across, across[1:])
        for top, bottom in zip(down, down[1:])
    ]
    free = [cell for cell in cells if not any(cell.overlaps(box) for box in near)]
    if not free:
        return Piece(0, 0, 0)
    width = max(cell.right for cell in free) - min(cell.left for cell in free)
    depth = max(cell.bottom for cell in free) - min(cell.top for cell in free)
    return Piece(width, depth, sum(cell.area for cell in free))


def lay(floor, tile, start, shift, fixtures):
    """Return the rows of pieces from north to south, each from west to east."""
    straight = strips(floor.right, tile[0], start[0])
    shifted = strips(floor.right, tile[0], (start[0] + shift) % tile[0])
    return [
        [cut(Box(left, top, right, bottom), fixtures) for left, right in (shifted if index % 2 else straight)]
        for index, (top, bottom) in enumerate(strips(floor.bottom, tile[1], start[1]))
    ]


def sort_pieces(laid, tile):
    """Count whole and straight pieces, and list the shaped ones by their place."""
    kinds = Counter(piece.kind(tile) for row in laid for piece in row)
    sizes = Counter((p.width, p.depth) for row in laid for p in row if p.kind(tile) == "straight")
    return {
        "whole": kinds["whole"],
        "straight": [[width, depth, count] for (width, depth), count in sorted(sizes.items())],
        "shaped": [
            [number, place, piece.area]
            for number, row in enumerate(laid, 1)
            for place, piece in enumerate(row, 1)
            if piece.kind(tile) == "shaped"
        ],
    }
