def open_rows(lines, first, last):
    """Yield open script numbers in the inclusive interval."""
    for number in range(first, last + 1):
        if lines[number - 1][3] == "open":
            yield number


def locate(lines, number):
    """Return the selected row or the reason it is unavailable."""
    if not 1 <= number <= len(lines):
        return "missing"
    status = lines[number - 1][3]
    if status != "open":
        return status
    return number
