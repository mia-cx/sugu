"""Break lines of text between words."""


def wrap(line, width, first, rest):
    """Return the rows for one line. `first` and `rest` are what the rows start with."""
    rows = []
    row, empty = first, True
    for word in filter(None, line.split(" ")):
        if not empty and len(row) + 1 + len(word) > width:
            rows.append(row)
            row, empty = rest, True
        row += word if empty else " " + word
        empty = False
    return [*rows, row.rstrip()]
