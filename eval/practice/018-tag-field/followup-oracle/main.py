"""Replay what somebody does in the message field."""

from field import Field

KEEPS_COLUMN = {"up", "down", "look", "copy"}


def solve(session):
    field = Field(session["columns"], session["text"], session.get("limit"))
    seen = []
    for name, *details in session["actions"]:
        if name not in KEEPS_COLUMN:
            field.goal = None
        result = getattr(field, name)(*details)
        if result is not None:
            seen.append(result)
    return seen
