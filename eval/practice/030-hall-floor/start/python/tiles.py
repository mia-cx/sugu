"""Divide the floor into tiles and sort the pieces for the saw."""

from collections import Counter


def strips(length, tile, start):
    """Return the widths of the columns, or the depths of the rows, from wall to wall."""
    lines = [0, *range(start or tile, length, tile), length]
    return [end - begin for begin, end in zip(lines, lines[1:])]


def count_pieces(columns, rows, tile):
    """Every row has the same columns, so equal strips can be multiplied."""
    sizes = Counter()
    for width, across in Counter(columns).items():
        for depth, down in Counter(rows).items():
            sizes[width, depth] += across * down
    whole = sizes.pop(tuple(tile), 0)
    straight = [[width, depth, count] for (width, depth), count in sorted(sizes.items())]
    return {"whole": whole, "straight": straight}
