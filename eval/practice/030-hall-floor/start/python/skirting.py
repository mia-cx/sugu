"""Skirting board: the runs along the walls and the sticks to cut them from."""

from room import WALLS, wall_length


def without(length, gaps):
    """Return the lengths that are left of a wall between its gaps."""
    runs = []
    position = 0
    for begin, end in sorted(gaps):
        if begin > position:
            runs.append(begin - position)
        position = max(position, end)
    if length > position:
        runs.append(length - position)
    return runs


def wall_runs(room, doors):
    """Return the runs along each wall, which a door interrupts."""
    return {
        wall: without(wall_length(room, wall), [(begin, end) for side, begin, end in doors if side == wall])
        for wall in WALLS
    }


def count_sticks(runs, stick):
    """Cut full sticks first, then fit the rests, longest first, into the first stick with room."""
    full = sum(run // stick for run in runs)
    rests = sorted((run % stick for run in runs if run % stick), reverse=True)
    spare = []
    for rest in rests:
        for index, left in enumerate(spare):
            if left >= rest:
                spare[index] -= rest
                break
        else:
            spare.append(stick - rest)
    return full + len(spare)
