#!/usr/bin/env python3
"""Decides from repeated public blocks of compare.py whether a blind run is worth it, and forecasts
its size. The rules are those of docs/eval-plan.md, "Round four". No API calls.

    python3 eval/forecast.py FILE...
    python3 eval/forecast.py --self-test

A family is one task with all its repeats. The ratio is what Sugu spends per complete first
attempt, failures included, divided by what Rust spends.
"""

import json
import math
import random
import statistics
import sys
import tempfile
from functools import cache
from pathlib import Path

import compare

DRAWS = 10_000
FAMILIES = 72
REPEATS = 2
SAME = 1.15  # A smaller difference than this factor doesn't matter.
EASY = 0.95
LANGS = compare.LANGS
SAVING = 0.15
LONG_REPLY = 10_000


@cache
def cell(name):
    task = compare.rules.read_json(compare.PRACTICE / name / "task.json")
    return task["kind"], task["size"]


CELLS = {name: cell(name) for name in compare.TASKS}


def cost(session):
    return sum(request["cost"] for request in session["requests"])


def load(paths):
    return collect((r for path in paths for r in compare.lines(Path(path))), compare.TASKS, compare.VERSION)


def collect(records, tasks, version):
    """{family: [{language: (cost of the first attempt, whether it is complete, cost of both)}]},
    and what is missing or wrong compared with the plan: every task twice, in every language."""
    runs, wrong, pairs = {}, [], {}
    for record in records:
        runs.setdefault((record["task"], record["trial"], record["lang"]), []).append(record)
    alike = {tuple(r[k] for k in ("model", "effort", "version", "harness")) for found in runs.values() for r in found}
    if len(alike) > 1:
        wrong.append(f"{len(alike)} different setups")
    elif alike and next(iter(alike))[:3] != ("claude-haiku-5-5", "medium", version):
        wrong.append("model, effort or compiler differs from the plan")
    planned = {(task, trial, lang) for task in tasks for trial in range(1, REPEATS + 1) for lang in LANGS}
    families = {}
    for task, trial, lang in sorted(planned | set(runs)):
        found, name = runs.get((task, trial, lang), []), f"{task} #{trial} {lang}"
        if (task, trial, lang) not in planned:
            wrong.append(f"{name} isn't planned")
        elif len(found) != 1:
            wrong.append(f"{name} is there {len(found)} times")
        elif any(s["lost"] for s in compare.stages(found[0])):
            wrong.append(f"{name} has a request whose cost is unknown")
        elif "attempts" in found[0] or not compare.whole(found[0]):
            wrong.append(f"{name} was cut short")
        elif any(q["model"] != found[0]["model"] for s in compare.stages(found[0]) for q in s["requests"]):
            wrong.append(f"{name} got a different model")
        else:
            record = found[0]
            build, change = record["build"], record["change"]
            families.setdefault(task, {}).setdefault(trial, {})[lang] = (cost(build), build["result"]["complete"], cost(build) + cost(change))
            if "lookup" in record:
                if lang != "sugu" or trial != 1 or task not in compare.PAIRS or record.get("first") != compare.pair_order()[task]:
                    wrong.append(f"{name} has an unplanned pair or order")
                else:
                    pairs[task] = record
    return {task: list(blocks.values()) for task, blocks in families.items()}, wrong, pairs


def experiment(pairs):
    """Compare the two prompts on precisely the same 15 first attempts, counting failures."""
    if set(pairs) != set(compare.PAIRS):
        return "incomplete pairs", {}
    arms = {}
    for arm in ("build", "lookup"):
        sessions = [pairs[task][arm] for task in compare.PAIRS]
        complete = sum(s["result"]["complete"] for s in sessions)
        first = [next((c["reply"] for c in s["commands"] if c["source_changed"]), None) for s in sessions]
        positions = [pairs[task]["first"] == arm for task in compare.PAIRS]
        arms[arm] = {"complete": complete, "price": math.fsum(map(cost, sessions)) / complete if complete else None,
                     "positions": [[cost(s) for s, first_arm in zip(sessions, positions) if first_arm == value] for value in (True, False)],
                     "long": sum(sum(q["output"] > LONG_REPLY for q in s["requests"]) >= 2 for s in sessions),
                     "first": first}
    old, new = arms.values()
    if not old["price"] or new["price"] is None:
        return "undefined price", arms
    replicate = new["complete"] >= old["complete"] and new["price"] <= (1 - SAVING) * old["price"]
    return "replicate" if replicate else "do not replicate", arms


def ratio(blocks):
    """None when either language completed nothing."""
    price = {}
    for lang in ("sugu", "rust"):
        done = sum(b[lang][1] for b in blocks)
        if not done:
            return None
        price[lang] = sum(b[lang][0] for b in blocks) / done
    return price["sugu"] / price["rust"] if price["rust"] else None


def middle(values):
    """The middle 95% of the values, or None when one of them is undefined."""
    if None in values:
        return None
    values = sorted(values)
    return values[int(0.025 * len(values))], values[math.ceil(0.975 * len(values)) - 1]


def spend(blocks):
    return sum(b[lang][2] for b in blocks for lang in LANGS)


def judge(families, draws=DRAWS, pooled=False):
    """What the numbers of these families say, whichever families they are."""
    rng = random.Random(compare.SEED)
    groups = {}
    for name in sorted(families):
        groups.setdefault(None if pooled else cell(name), []).append(families[name])
    cells = list(groups.values())
    # Give a cell of two families the same total weight as a cell of three.
    weight = math.lcm(*(len(c) for c in cells))

    def practice(resample):
        blocks = []
        for group in cells:
            sample = rng.choices(group, k=len(group)) if resample else group
            blocks.extend([b for family in sample for b in family] * (weight // len(group)))
        return blocks

    every = practice(False)
    seen = ratio(every)
    share = {lang: sum(b[lang][1] for b in every) / len(every) for lang in LANGS}
    interval = middle([ratio(practice(True)) for _ in range(draws)])
    ratios, spent = [], []
    for _ in range(draws):
        run = [rng.choice(family) for group in cells for family in rng.choices(group, k=FAMILIES // len(cells))]
        ratios.append(ratio(run))
        spent.append(spend(run))
    forecast = middle(ratios)
    spent.sort()
    numbers = {"ratio": seen, "complete": share, "interval": interval, "forecast": forecast,
               "mean": statistics.mean(spent), "p95": spent[math.ceil(0.95 * draws) - 1]}
    if seen is None or interval is None or forecast is None:
        return "more: a ratio is undefined", numbers
    if min(share["sugu"], share["rust"]) > EASY and 1 / SAME < interval[0] and interval[1] < SAME:
        return "stop", numbers
    if forecast[0] < seen / SAME or forecast[1] > seen * SAME:
        return "more: 72 families aren't precise enough", numbers
    return "run", numbers


def both(families, draws):
    """A narrow interval within small cells alone can't justify using the blind tasks."""
    grouped, numbers = judge(families, draws)
    pooled, numbers["pooled"] = judge(families, draws, pooled=True)
    if grouped != pooled:
        return f"more: within cells ({grouped}), pooled ({pooled})", numbers
    return grouped, numbers


def decide(families, wrong=(), draws=DRAWS, *, leave_out=False):
    """The decision, which needs the whole plan and must not depend on one family alone."""
    if wrong:
        return "more: " + "; ".join(wrong), None
    decision, numbers = both(families, draws)
    if leave_out or decision in ("run", "stop"):
        other = {name: both({n: b for n, b in families.items() if n != name}, draws) for name in families}
        if leave_out:
            numbers["without"] = {name: n for name, (_, n) in other.items()}
        changed = [f"{name} ({what})" for name, (what, _) in other.items() if what != decision]
        if changed and decision in ("run", "stop"):
            return f"more: `{decision}` depends on " + ", ".join(changed), numbers
    return decision, numbers


def self_test():
    """Made-up families whose decision is known."""
    def block(sugu, rust, done=True):
        return {"sugu": (sugu, done, 2 * sugu), "rust": (rust, True, 2 * rust), "typescript": (1, True, 2), "python": (1, True, 2)}
    same = {name: [block(1 + i / 10, 1 + i / 10)] * 2 for i, name in enumerate(CELLS)}
    apart = {name: [block(1.5 * (1 + i / 10), 1 + i / 10)] * 2 for i, name in enumerate(CELLS)}
    wild = {name: [block(1 + 9 * (i % 2), 1), block(1, 1)] for i, name in enumerate(CELLS)}
    cases = {
        "stop": same,
        "run": apart,
        "more: 72": wild,
        "more: a ratio": {name: [block(1, 1, False)] * 2 for name in CELLS},
    }
    for want, families in cases.items():
        got, numbers = decide(families, draws=200)
        assert got.startswith(want), (want, got, numbers)
    # Only the two large new tasks cost extra. Equal cells give them 1/9, pooling gives 2/24.
    uneven = {name: [block(10 if cell == ("new", "large") else 1, 1)] * 2 for name, cell in CELLS.items()}
    choice, estimate = decide(uneven, draws=200)
    assert choice.startswith("more: within cells (run), pooled (more:"), choice
    assert estimate["ratio"] == 2 and estimate["interval"] == estimate["forecast"] == (2, 2)
    assert estimate["pooled"]["ratio"] == 1.75 and estimate["pooled"]["forecast"] != (2, 2)
    assert middle([None] + [1] * 9999) is None
    # Failures count towards the price of the results that are complete.
    assert abs(ratio([block(1, 1, False), block(1, 1)]) - 2) < 1e-9
    # The whole plan passes. Anything missing, twice, mixed, cut short or unknown stops the decision.
    request = {"cost": 1, "output": 11_000, "model": "claude-haiku-5-5"}
    session = {"requests": [request], "end": "submitted", "lost": [], "result": {"complete": True}, "commands": []}
    plan = [{"task": t, "trial": n, "lang": lang, "model": request["model"], "effort": "medium", "version": compare.VERSION,
             "harness": "h", "build": session, "change": session}
            for t in compare.TASKS for n in (1, 2) for lang in LANGS]
    for r in plan:
        if r["lang"] == "sugu" and r["task"] in compare.PAIRS and r["trial"] == 1:
            r["lookup"] = session | {"requests": [request | {"cost": 0.425}] * 2}
            r["first"] = compare.pair_order()[r["task"]]
    first = plan[0]
    files = {
        "stop": plan,
        "more: 003-spine-break #1 python is there 0 times": [r for r in plan if (r["task"], r["trial"]) != ("003-spine-break", 1)],
        "more: 001-pickup-slate #1 sugu is there 2 times": [*plan, first],
        "more: 2 different setups": [first | {"version": "w"}, *plan[1:]],
        "more: 001-pickup-slate #1 sugu was cut short": [first | {"change": session | {"end": "stopped: x"}}, *plan[1:]],
        "more: 001-pickup-slate #1 sugu has a request": [first | {"build": session | {"lost": [1]}}, *plan[1:]],
        "more: 001-pickup-slate #1 python is there": [],
    }
    for want, records in files.items():
        with tempfile.NamedTemporaryFile("w", suffix=".jsonl") as file:
            file.write("".join(json.dumps(r) + "\n" for r in records))
            file.flush()
            families, wrong, pairs = load([file.name])
            got, numbers = decide(families, wrong, draws=200)
            if not wrong:
                assert numbers["mean"] == 576  # 72 × four languages × two sessions, no lookup.
                outcome, arms = experiment(pairs)
                assert outcome == "replicate" and arms["lookup"]["long"] == 15
                pairs[first["task"]]["lookup"]["result"]["complete"] = False
                assert experiment(pairs)[0] == "do not replicate"
                pairs.pop(first["task"])
                assert experiment(pairs)[0] == "incomplete pairs"
        assert got.startswith(want), (want, got)
    print("ok")


def show(decision, n, label="Decision"):
    if n:
        span = lambda pair: f"{pair[0]:.5f} to {pair[1]:.5f}" if pair else "undefined"
        held = len(LANGS) * compare.dearest_request("claude-haiku-5-5", compare.LONGEST_PROMPT, compare.OUTPUT_TOKENS)
        for method, study in (("Within cells", n), ("Pooled", n["pooled"])):
            print(f"{method}, complete first attempts: " + ", ".join(f"{lang} {part:.1%}" for lang, part in study["complete"].items()))
            print(f"Sugu's cost per complete result divided by Rust's: {study['ratio'] and round(study['ratio'], 3)}, middle 95%: {span(study['interval'])}")
            print(f"With {FAMILIES} families: {span(study['forecast'])}")
        print(f"Balanced run at list price: ${n['mean']:.2f} on average, ${n['p95']:.2f} or less in 95% of the runs. On top, one block of requests can set aside ${held:.2f} at the very most")
    print(f"{label}: {decision}")


def main():
    if sys.argv[1:] == ["--self-test"]:
        return self_test()
    families, wrong, pairs = load(sys.argv[1:])
    show(*decide(families, wrong))
    if not wrong:
        outcome, arms = experiment(pairs)
        for arm, result in arms.items():
            price = f"${result['price']:.5f}" if result["price"] is not None else "undefined"
            print(f"{arm}: {result['complete']} complete, {price} per complete result, {result['long']} sessions with two or more long replies")
            for position, costs in zip(("first", "second"), result["positions"]):
                print(f"  {position} in {len(costs)} pairs, ${statistics.mean(costs):.5f} per attempt")
            print("  First edit by reply: " + ", ".join(f"{task[:3]}={step or 'none'}" for task, step in zip(compare.PAIRS, result["first"])))
        print(f"Extra sentence: {outcome}")


if __name__ == "__main__":
    main()
