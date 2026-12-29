"""Read the theatre's cue strip and combine adjacent bell calls."""

import re
from itertools import groupby

FIELD = re.compile(r'([A-Z]+|/|~|"(?:[^"]|"")+")(?=,|$)')
MAX_RUN = 9


def read(strip):
    """Yield a decoded name or a pause, raising the first bad field number."""
    pos = 0
    number = 1
    last = None
    while True:
        match = FIELD.match(strip, pos)
        if not match:
            raise ValueError(number)
        token = match[1]
        if token == "/":
            yield None
        elif token == "~":
            if last is None:
                raise ValueError(number)
            yield last
        else:
            last = token[1:-1].replace('""', '"') if token.startswith('"') else token
            yield last
        if match.end() == len(strip):
            break
        pos = match.end() + 1
        number += 1


def solve(value):
    """Return canonical printer text or one field error."""
    parts = []
    try:
        for name, run in groupby(read(value)):
            count = sum(1 for _ in run)
            if name is None:
                parts.extend(["/"] * count)
                continue
            label = '"' + name.replace('"', '""') + '"'
            while count:
                size = min(count, MAX_RUN)
                parts.append(label if size == 1 else f"{label}*{size}")
                count -= size
    except ValueError as error:
        return f"BAD {error}"
    return ";".join(parts)
