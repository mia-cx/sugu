"""The walls of a room and what can be wrong with its doors."""

WALLS = ("north", "east", "south", "west")


def wall_length(room, wall):
    width, depth = room
    return width if wall in ("north", "south") else depth


def problems(room, doors):
    """List the doors that don't fit their wall, numbered from 1."""
    return [
        ["door", number]
        for number, (wall, _, end) in enumerate(doors, 1)
        if end > wall_length(room, wall)
    ]
