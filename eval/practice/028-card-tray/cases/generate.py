CARDS, KEYS = 1_000_000, 500_000


def generate(name):
    """Return the largest sessions, each slow for a different shortcut."""
    middle = CARDS // 2
    if name == "held-arrow-keys":  # two open cards, with finished ones between them and at both ends
        pair = (CARDS // 3, CARDS // 3 * 2)
        done = [card for card in range(1, CARDS + 1) if card not in pair]
        return {"cards": CARDS, "done": done, "keys": [["down"], ["up"], ["last"], ["first"]] * (KEYS // 4 - 1) + [["down"], ["read"]]}
    if name == "from-the-front":
        return {"cards": CARDS, "done": [], "keys": [["tick"]] * (KEYS - 1) + [["read"]]}
    # from the middle: the gap grows and is crossed every time
    keys = [["click", middle]] + [["tick"], ["up"]] * (KEYS // 2 - 2) + [["down"], ["read"]]
    return {"cards": CARDS, "done": [], "keys": keys}
