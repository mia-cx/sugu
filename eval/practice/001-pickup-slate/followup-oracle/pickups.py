MAX_GAP_MS = 250


def open_rows(lines, first, last):
    """Yield open script numbers in the inclusive interval."""
    for number in range(first, last + 1):
        if lines[number - 1][3] == "open":
            yield number


def joined(left, right):
    """A closed row interrupts a breath even when it is hidden."""
    return (
        left[3] == right[3] == "open"
        and left[0] == right[0]
        and right[1] - left[2] <= MAX_GAP_MS
    )


def locate(lines, number, mode):
    """Return inclusive pickup bounds or the reason the row is unavailable."""
    if not 1 <= number <= len(lines):
        return "missing"
    status = lines[number - 1][3]
    if status != "open":
        return status

    first = last = number
    if mode == "breath":
        while first > 1 and joined(lines[first - 2], lines[first - 1]):
            first -= 1
        while last < len(lines) and joined(lines[last - 1], lines[last]):
            last += 1
    return first, last
