"""Plan the tiles and the skirting for the floor of a hall."""

from room import problems
from sketch import draw
from skirting import count_sticks, wall_runs
from tiles import count_pieces, strips


def divide_up(amount, size):
    """Return how many packs of this size hold the amount."""
    return (amount + size - 1) // size


def solve(value):
    """Return the plan, or the problems that stand in its way."""
    room, tile, doors = value["room"], value["tile"], value["doors"]
    found = problems(room, doors)
    if found:
        return {"problems": found}

    columns = strips(room[0], tile[0], value["start"][0])
    rows = strips(room[1], tile[1], value["start"][1])
    skirting = wall_runs(room, doors)
    tiles = divide_up(len(columns) * len(rows) * (100 + value["spare"]), 100)
    return {
        "pieces": count_pieces(columns, rows, tile),
        "order": {
            "tiles": tiles,
            "boxes": divide_up(tiles, value["box"]),
            "bags": divide_up(room[0] * room[1], value["bag"]),
            "sticks": count_sticks([run for runs in skirting.values() for run in runs], value["stick"]),
        },
        "skirting": skirting,
        "sketch": draw(columns, rows, tile),
    }
