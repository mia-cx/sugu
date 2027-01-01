"""Draw the floor with one character per tile."""

WHOLE, STRAIGHT = "#", "+"


def draw(columns, rows, tile):
    return [
        "".join(WHOLE if [width, depth] == tile else STRAIGHT for width in columns)
        for depth in rows
    ]
