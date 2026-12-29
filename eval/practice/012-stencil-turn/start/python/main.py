"""Plan stencilled walls."""


def turn_back(sheet, pin):
    row, column = pin
    return [line[::-1] for line in sheet], (row, len(sheet[0]) - 1 - column)


def turn(sheet, pin, turns):
    """Turn clockwise. The bottom row becomes the left column."""
    row, column = pin
    height = len(sheet)
    for _ in range(turns):
        sheet = ["".join(line) for line in zip(*reversed(sheet))]
        row, column = column, height - 1 - row
    return sheet, (row, column)


def holes(stencil, stamp):
    """The wall squares that this stamp paints, counted from 0."""
    sheet, pin = stencil["sheet"], (stencil["pin"][0] - 1, stencil["pin"][1] - 1)
    if stamp["back"]:
        sheet, pin = turn_back(sheet, pin)
    sheet, pin = turn(sheet, pin, stamp["turns"])
    top, left = stamp["at"][0] - 1 - pin[0], stamp["at"][1] - 1 - pin[1]
    return [
        (top + row, left + column)
        for row, line in enumerate(sheet)
        for column, spot in enumerate(line)
        if spot == "#"
    ]


def solve(plan):
    wall = [list(row) for row in plan["wall"]]
    refused = []
    for number, stamp in enumerate(plan["stamps"], 1):
        squares = holes(plan["stencils"][stamp["stencil"]], stamp)
        if any(not (0 <= r < len(wall) and 0 <= c < len(wall[0])) for r, c in squares):
            refused.append(number)
            continue
        for row, column in squares:
            wall[row][column] = stamp["paint"]
    return {"wall": ["".join(row) for row in wall], "refused": refused}
