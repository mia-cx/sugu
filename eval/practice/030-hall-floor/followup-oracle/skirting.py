"""Skirting board: the runs along walls and fixtures, and the sticks to cut them from."""

from room import OPPOSITE, WALLS


def without(begin, end, gaps):
    """Return the lengths that are left of a stretch between its gaps."""
    runs = []
    position = begin
    for first, last in sorted(gaps):
        if first >= end:
            break
        if first > position:
            runs.append(first - position)
        position = max(position, last)
    if end > position:
        runs.append(end - position)
    return runs


def wall_runs(floor, doors, fixtures):
    """Return the runs along each wall, which doors and fixtures interrupt."""
    runs = {}
    for wall in WALLS:
        place, begin, end = floor.side(wall)
        gaps = [(first, last) for side, first, last in doors if side == wall]
        for box in fixtures:
            where, first, last = box.side(wall)
            if where == place:
                gaps.append((first, last))
        runs[wall] = without(begin, end, gaps)
    return runs


def fixture_runs(floor, box, fixtures):
    """Return the runs around one fixture, where it borders on open floor."""
    runs = []
    for wall in WALLS:
        place, begin, end = box.side(wall)
        if place == floor.side(wall)[0]:
            continue
        gaps = []
        for other in fixtures:
            where, first, last = other.side(OPPOSITE[wall])
            if where == place and last > begin:
                gaps.append((first, last))
        runs += without(begin, end, gaps)
    return runs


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
