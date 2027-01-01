"""Plan the tiles and the skirting for the floor of a hall."""

from room import Box, problems, read_fixtures
from sketch import draw
from skirting import count_sticks, fixture_runs, wall_runs
from tiles import lay, sort_pieces


def divide_up(amount, size):
    """Return how many packs of this size hold the amount."""
    return (amount + size - 1) // size


def solve(value):
    """Return the plan, or the problems that stand in its way."""
    floor, tile, doors = Box(0, 0, *value["room"]), value["tile"], value["doors"]
    fixtures = read_fixtures(value["fixtures"])
    found = problems(floor, doors, fixtures)
    if found:
        return {"problems": found}

    boxes = list(fixtures.values())
    laid = lay(floor, tile, value["start"], value.get("shift", 0), boxes)
    skirting = wall_runs(floor, doors, boxes)
    around = {name: fixture_runs(floor, box, boxes) for name, box in fixtures.items()}
    every_run = [run for runs in (*skirting.values(), *around.values()) for run in runs]

    needed = sum(piece.area > 0 for row in laid for piece in row)
    tiles = divide_up(needed * (100 + value["spare"]), 100)
    plan = {
        "pieces": sort_pieces(laid, tile),
        "order": {
            "tiles": tiles,
            "boxes": divide_up(tiles, value["box"]),
            "bags": divide_up(floor.area - sum(box.area for box in boxes), value["bag"]),
            "sticks": count_sticks(every_run, value["stick"]),
        },
        "skirting": skirting,
        "sketch": draw(laid, tile),
    }
    if fixtures:
        plan["around"] = around
    else:
        del plan["pieces"]["shaped"]  # a plan for an empty room looks as it always did
    return plan
