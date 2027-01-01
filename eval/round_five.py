"""Score the four-language run in docs/eval-plan.md. No model calls.

    python3 eval/round_five.py FILE

Use the last results file, with its setup and request journal beside it.
"""

import json
import math
import sys
from collections import Counter
from pathlib import Path

import compare
import early_draft
import forecast
import versions

PARTS = ("failed attempts", "before editing", "editing reply", "after editing")


def split(run):
    """Keep the entire first reply that edits source together, even across several commands."""
    i, _, untouched = early_draft.before_edit(run, ignore_copies=True)
    requests = run["requests"]
    return (requests[:i], requests[i:i + 1], requests[i + 1:]), untouched


def contributions(records, pooled=False):
    """Cents per completion. Only successful attempts contribute to the three editing parts."""
    counts = Counter(forecast.cell(r["task"]) for r in records)
    weights = {cell: 1 if pooled else math.lcm(*counts.values()) // n for cell, n in counts.items()}
    costs = [[] for _ in PARTS]
    complete = 0
    for r in records:
        run = r["build"]
        weight = weights[forecast.cell(r["task"])]
        if not run["result"]["complete"]:
            costs[0].append(weight * forecast.cost(run))
            continue
        complete += weight
        for part, requests in zip(costs[1:], split(run)[0]):
            part.extend(weight * q["cost"] for q in requests)
    if complete:
        return [100 * math.fsum(part) / complete for part in costs]


def totals(records):
    """Report unweighted counts, including output tokens from failed attempts."""
    rows = []
    prices = {}
    for lang in compare.LANGS:
        own = [r for r in records if r["lang"] == lang]
        builds = [r["build"] for r in own]
        changes = [r["change"] for r in own]
        done = sum(s["result"]["complete"] for s in builds)
        spent = 100 * math.fsum(map(forecast.cost, builds))
        if done:
            prices[lang] = spent / done
        parts, untouched = zip(*(split(s) for s in builds))
        tokens = [sum(q["output"] for requests in group for q in requests) for group in zip(*parts)]
        rows.append([lang, f"{done}/{len(own)}", f"{spent:.4f}", f"{spent / done:.4f}" if done else "—",
                     *tokens, sum(untouched), sum(s["result"]["complete"] for s in changes),
                     sum(r["build"]["result"]["complete"] and r["change"]["result"]["complete"] for r in own),
                     f"{100 * math.fsum(map(forecast.cost, changes)) / len(own):.4f}",
                     f'{sum(len(s["result"]["broke"]) for s in changes)}/{sum(s["result"]["passed_before"] for s in changes)}'])
    compare.table(["Language", "Complete", "Cents", "Cents per complete", "Tokens before", "During", "After",
                   "No edit", "Complete later", "Both", "Cents per change", "Cases broken"], rows)
    if "sugu" in prices and prices.get("rust"):
        print(f'Pooled Sugu/Rust price ratio: {prices["sugu"] / prices["rust"]:.5f}')


def outcome(study):
    """Both weightings and every omission must put the interval in the same region."""
    def side(interval):
        if interval:
            low, high = interval
            if low > forecast.SAME:
                return "above"
            if high < 1 / forecast.SAME:
                return "below"
            if low >= 1 / forecast.SAME and high <= forecast.SAME:
                return "within"
        return "unresolved"

    sides = {side(method["interval"]) for sample in [study, *study["without"].values()]
             for method in (sample, sample["pooled"])}
    return sides.pop() if len(sides) == 1 else "unresolved"


def report(path, draws=forecast.DRAWS):
    info = json.loads(path.with_suffix(".setup.json").read_text())
    options = info["options"]
    names = early_draft.families()
    records = list(compare.lines(path))
    charged = compare.charged(path)
    print(f"Charged up to ${charged:.5f} including interrupted blocks and the probe.")
    if (not options.get("round_five") or options["paired"] or options["versions"] or options["early_draft"]
            or options["model"] != versions.MODEL or options["effort"] != "medium"
            or options["version"] != compare.ROUND_FIVE or options["tasks"].split(",") != names
            or options["trials"] != forecast.REPEATS or options["langs"] != list(compare.LANGS)
            or info["sugu"] != {compare.ROUND_FIVE: compare.ROUND_FIVE_SHA256}
            or not 0 <= charged <= options["max_dollars"] <= compare.ROUND_FIVE_BUDGET
            or any(r["harness"] != options["harness"] or r["langs"] != options["langs"] or "lookup" in r for r in records)):
        return print("No decision. The setup differs from round five.")
    families, wrong, _ = forecast.collect(records, names, compare.ROUND_FIVE)
    if wrong:
        return print("No decision. " + "; ".join(wrong))
    if any(not s["requests"] for r in records for s in compare.stages(r)):
        return print("No decision. A session has no replies.")
    for label, subset in [("All", records), ("001–024", [r for r in records if r["task"] in compare.TASKS]),
                          ("025–033", [r for r in records if r["task"] not in compare.TASKS])]:
        print(label)
        totals(subset)

    decision, study = forecast.decide(families, draws=draws, leave_out=True)
    forecast.show({"run": "72 precise enough", "stop": "little to gain"}.get(decision, decision), study, "Forecast")
    for pooled in (False, True):
        costs = [contributions([r for r in records if r["lang"] == lang], pooled) for lang in ("sugu", "rust")]
        if None in costs:
            return print("No decision. A price is undefined.")
        gap = [a - b for a, b in zip(*costs)]
        if not pooled:
            priority = [p for p, d in zip(PARTS, gap) if math.isclose(d, max(gap), rel_tol=0, abs_tol=1e-12)]
        print("Pooled" if pooled else "Equal cells")
        compare.table(["Cents per complete", *PARTS, "Total"],
                      [[lang, *(f"{v:.6f}" for v in [*parts, math.fsum(parts)])]
                       for lang, parts in zip(("Sugu", "Rust", "Difference"), [*costs, gap])])
    result = outcome(study)
    if result == "above":
        print("Inspect matched examples for " + ", ".join(priority))
    elif result in ("below", "within"):
        print(f"Price ratio {result} the band. Study later changes and regressions.")
    else:
        print("Unresolved. Use fresh public families.")


if __name__ == "__main__":
    report(Path(sys.argv[1]))
