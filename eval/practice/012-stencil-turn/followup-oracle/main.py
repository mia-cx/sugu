"""Plan stencilled walls."""


def turn_back(sheet, pin):
    row, column = pin
    return [line[::-1] for line in sheet], (row, len(sheet[0]) - 1 - column)


def quarter_turn(sheet, pin):
    """Turn clockwise. The bottom row becomes the left column."""
    row, column = pin
    turned = ["".join(line) for line in zip(*reversed(sheet))]
    return turned, (column, len(sheet) - 1 - row)


def holes(stencil, stamp):
    """The wall squares that this stamp paints, counted from 0."""
    sheet, pin = stencil["sheet"], (stencil["pin"][0] - 1, stencil["pin"][1] - 1)
    if stamp["back"]:
        sheet, pin = turn_back(sheet, pin)
    for _ in range(stamp["turns"]):
        sheet, pin = quarter_turn(sheet, pin)
    top, left = stamp["at"][0] - 1 - pin[0], stamp["at"][1] - 1 - pin[1]
    return [
        (top + row, left + column)
        for row, line in enumerate(sheet)
        for column, spot in enumerate(line)
        if spot == "#"
    ]


def solve(plan):
    wall = [list(row) for row in plan["wall"]]
    height, width = len(wall), len(wall[0])
    painted_at = {}  # square: number of the stamp that last painted it
    refused = []
    for number, stamp in enumerate(plan["stamps"], 1):
        squares = holes(plan["stencils"][stamp["stencil"]], stamp)
        if plan.get("round"):
            squares = [(row, column % width) for row, column in squares]

        def smudges(square):
            wet = square in painted_at and number - painted_at[square] <= plan.get("dry", 0)
            return wet and wall[square[0]][square[1]] != stamp["paint"]

        outside = any(not (0 <= r < height and 0 <= c < width) for r, c in squares)
        if outside or any(map(smudges, squares)):
            refused.append(number)
            continue
        for row, column in squares:
            wall[row][column] = stamp["paint"]
            painted_at[row, column] = number
    return {"wall": ["".join(row) for row in wall], "refused": refused}
