"""Replay an evening in the pottery studio."""

from desk import Desk


def solve(evening):
    desk = Desk(evening)
    return [desk.do(command) for command in evening["commands"]]
