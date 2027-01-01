CARDS, KEYS = 1_000_000, 500_000


def generate(name):
    """Tick outwards from the middle, then take everything back."""
    half = KEYS // 3 - 1
    keys = [["click", CARDS // 2]] + [["tick"], ["up"]] * half + [["read"]] + [["undo"]] * (half - 1)
    return {"cards": CARDS, "done": [], "keys": keys + [["up"], ["read"]]}
