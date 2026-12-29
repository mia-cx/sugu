"""A fabric of 27,000,000 rows with 40 overlapping mends."""


def generate(case_id):
    seed, width, height = 90210, 60, 27_000_000

    def pair(size):
        nonlocal seed
        ends = []
        for _ in range(2):
            seed = seed * 48271 % 2147483647
            ends.append(seed % size + 1)
        return sorted(ends)

    def step(block, times, flip, drift):
        return {"block": block, "times": times, "flip": flip, "drift": drift}

    return {
        "width": width,
        "blocks": [
            {"name": "tile", "rows": ["ABC" * 20, "AABBCCDDEE" * 6, "E" * 25 + "D" * 35]},
            {"name": "band", "steps": [step("tile", 2999, "none", 7), step("tile", 1, "ends", 0)]},
            {"name": "all", "steps": [step("band", 1500, "sides", 1), step("band", 1500, "ends", 9)]},
        ],
        "fabric": "all",
        "mends": [{"color": "ABCDEFGH"[i % 8], "rows": pair(height), "columns": pair(width)} for i in range(40)],
        "ask": [{"count": "ABCDEFGHI"[i % 9], "rows": pair(height), "columns": pair(width)} for i in range(300)],
    }
