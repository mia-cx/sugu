"""Replay the control desk's event list, including gaps between commands."""

from collections import deque
from itertools import groupby
from operator import itemgetter

from yard import Yard


def batches(events):
    """Keep the original order of external commands at each tick."""
    for tick, same_time in groupby(events, key=itemgetter(0)):
        yield tick, list(same_time)


def solve(value):
    """Report the yard immediately after the final tick's dispatch."""
    yard = Yard(value)
    requests = deque(batches(value["events"]))
    while True:
        due = yard.deadlines()
        if requests:
            due.append(requests[0][0])
        if not due:
            break

        tick = min(due)
        if tick > value["until"]:
            break
        yard.tick = tick
        yard.complete()
        if requests and requests[0][0] == tick:
            _, events = requests.popleft()
            for event in events:
                yard.handle(event)
        yard.dispatch()

    return yard.report()
