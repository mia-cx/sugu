"""Locate the printer's slips against the unchanged page proof."""

from dataclasses import dataclass


@dataclass(frozen=True)
class Mark:
    start: int
    end: int
    text: str

    def overlaps(self, other):
        return self.start < other.end and other.start < self.end


def matching(left, right):
    """Count consecutive matching characters from the start."""
    count = 0
    for a, b in zip(left, right):
        if a != b:
            break
        count += 1
    return count


def score(page, mark, left, right):
    before = matching(reversed(page[:mark.start]), reversed(left))
    after = matching(page[mark.end:], right)
    return before + after, min(before, after)


def matches(page, quote, text):
    start = page.find(quote)
    while start != -1:
        yield Mark(start, start + len(quote), text)
        start = page.find(quote, start + 1)


def locate(page, slip):
    quote, left, right, text = slip[:4]
    if not quote:
        return "blank"
    candidates = list(matches(page, quote, text))
    if not candidates:
        return "absent"
    ranked = [(score(page, m, left, right), m) for m in candidates]
    best = max(rank for rank, _ in ranked)
    winners = [m for rank, m in ranked if rank == best]
    if len(slip) == 5:
        near = slip[4] - 1
        distance = min(abs(m.start - near) for m in winners)
        winners = [m for m in winners if abs(m.start - near) == distance]
    if len(winners) != 1:
        return "tie"
    return winners[0]


def print_page(page, accepted):
    """Apply non-overlapping edits from left to right."""
    cursor = 0
    pieces = []
    for mark in sorted(accepted, key=lambda m: m.start):
        pieces.append(page[cursor:mark.start])
        pieces.append(mark.text)
        cursor = mark.end
    pieces.append(page[cursor:])
    return "".join(pieces)


def solve(value):
    """Return the revised proof and one finding per slip."""
    page = value["page"]
    accepted = []
    findings = []
    for slip in value["slips"]:
        mark = locate(page, slip)
        if isinstance(mark, str):
            findings.append(mark)
        elif any(mark.overlaps(previous) for previous in accepted):
            findings.append("taken")
        else:
            findings.append(mark.start + 1)
            accepted.append(mark)
    return {"page": print_page(page, accepted), "results": findings}
