"""Draw the floor with one character per tile."""

SYMBOLS = {"whole": "#", "straight": "+", "shaped": "%", "none": "."}


def draw(laid, tile):
    return ["".join(SYMBOLS[piece.kind(tile)] for piece in row) for row in laid]
