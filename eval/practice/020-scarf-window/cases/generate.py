"""Patterns for fabrics of up to 30,000,000 rows."""


def numbers(seed):
    """An endless, repeatable sequence of numbers from 0 to 2**31 - 2."""
    while True:
        seed = seed * 48271 % 2147483647
        yield seed


def questions(values, height, width, many):
    ask = []
    for i in range(many):
        top, bottom = sorted(next(values) % height + 1 for _ in range(2))
        left, right = sorted(next(values) % width + 1 for _ in range(2))
        ask.append({"count": "ABCDE"[i % 5], "rows": [top, bottom], "columns": [left, right]})
    return ask + [{"show": [next(values) % (height - 3) + 1, 3]} for _ in range(3)]


def chart(values, name, width, rows):
    return {"name": name, "rows": ["".join("ABCD"[next(values) % 4] for _ in range(width)) for _ in range(rows)]}


def step(block, times, flip, drift):
    return {"block": block, "times": times, "flip": flip, "drift": drift}


def generate(case_id):
    values = numbers(len(case_id))
    if case_id == "long-single-step":
        width, height = 59, 30_000_000
        blocks = [chart(values, "one", width, 1), {"name": "all", "steps": [step("one", height, "none", 7)]}]
    elif case_id == "long-nested":
        width, height = 60, 50 * 40 * 7 * 2100
        blocks = [
            chart(values, "tile", width, 50),
            {"name": "strip", "steps": [step("tile", 1 + i % 3, ("none", "sides", "ends")[i % 3], i) for i in range(20)] + [step("tile", 1, "ends", 0)]},
            {"name": "band", "steps": [step("strip", 3, "sides", 11), step("strip", 4, "ends", 25)]},
            {"name": "all", "steps": [step("band", 2100, "none", 13)]},
        ]
    else:  # deep-doubling
        width, height = 47, 3 * 2 ** 23
        blocks = [chart(values, "b0", width, 3)]
        for i in range(1, 24):
            flips = ("none", "sides", "ends")
            blocks.append({"name": f"b{i}", "steps": [step(f"b{i - 1}", 1, flips[i % 3], 0), step(f"b{i - 1}", 1, flips[i // 3 % 3], 5)]})
    return {"width": width, "blocks": blocks, "fabric": blocks[-1]["name"], "ask": questions(values, height, width, 297)}
