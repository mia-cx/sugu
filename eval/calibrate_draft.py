#!/usr/bin/env python3
"""Illustrate the early draft rule using only the published practice CSVs.

    python3 eval/calibrate_draft.py

The first 24 tasks have just one pair each. Reusing these pairs is a sensitivity
check, not a forecast of the real saving or of how often agents will finish.
"""

import csv
import random
from collections import Counter, defaultdict
from pathlib import Path

from early_draft import assess, family

RESEARCH = Path(__file__).resolve().parents[1] / "docs" / "research"
DRAWS = 20_000
SEED = 45


def published():
    """Keep cost and completion together, including all 13 pairs on hall-floor."""
    pairs = defaultdict(list)
    with (RESEARCH / "build-pilot/runs-4.csv").open() as file:
        builds = defaultdict(dict)
        for row in csv.DictReader(file):
            if row["language"] == "sugu" and row["session"] == "build":
                builds[row["task"]][row["trial"]] = float(row["cents"]), row["complete"] == "yes"
        for name, trials in builds.items():
            pairs[name].append((trials["1"], trials["2"]))
    for path in ("runs.csv", "hall-floor.csv"):
        with (RESEARCH / "version-run" / path).open() as file:
            trials = defaultdict(dict)
            for row in csv.DictReader(file):
                trials[row["task"], row["trial"]][row["version"]] = float(row["cents"]), row["complete"] == "yes"
            for (name, _), trial in trials.items():
                pairs[name].append((trial["560dec1"], trial["1c09b89"]))
    return [pairs[name] for name in sorted(pairs)]


def simulate(tasks, passes, stress=False):
    """Randomise sides within each observed pair. The artificial saving changes only spend."""
    rng = random.Random(SEED)

    def draw(options):
        x, y = rng.choice(options)
        (a, old), (b, new) = (x, y) if rng.getrandbits(1) else (y, x)
        if stress:
            old ^= rng.random() < 0.04
            new ^= rng.random() < 0.04
        return (a, old), (b, new)

    null, saved = Counter(), Counter()
    for _ in range(DRAWS):
        pairs = [[draw(options) for _ in range(passes)] for options in tasks]
        decision, (_, low, high), _ = assess([family(group) for group in pairs])
        null[decision] += 1
        null["spend interval misses 1"] += low > 1 or high < 1
        cheaper = [family([(x, (0.8 * b, done)) for x, (b, done) in group]) for group in pairs]
        saved[assess(cheaper)[0]] += 1
    print(f"{len(tasks)} tasks, {passes} {'pass' if passes == 1 else 'passes'}, stress={stress}")
    print(f"  No saving: interval misses 1 {null['spend interval misses 1']/DRAWS:.1%}, "
          f"better {null['better']/DRAWS:.1%}, worse {null['worse']/DRAWS:.1%}")
    print(f"  20% saving: better {saved['better']/DRAWS:.1%}")


if __name__ == "__main__":
    tasks = published()
    simulate(tasks[:24], 1)
    simulate(tasks, 1)
    simulate(tasks, 2)
    simulate(tasks, 2, stress=True)
