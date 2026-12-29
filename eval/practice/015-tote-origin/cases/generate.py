"""Thirty-six thousand feed runs. Every recalled band stays in its own tote."""


def generate(name):
    """Shuffle the runs by a coprime stride and alternate their orientation."""
    runs, width = 36_000, 40_000
    batches, totes, recall = [], [], []
    for i in range(runs):
        base = (37 * i % runs) * width
        first, last = base + 1, base + width
        if i % 2:
            first, last = last, first
        batches.append(["A", first, last])
        totes.append(["X", width + (3 if i % 2 == 0 else -3)])
        recall.append([base + 10_001, base + 30_000])
    return {"batches": batches, "totes": totes, "recall": recall}
