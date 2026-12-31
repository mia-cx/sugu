#!/usr/bin/env python3
"""Decides from repeated public blocks of compare.py whether a blind run is worth it, and forecasts
its size. The rules are those of docs/eval-plan.md, "What to spend next". No API calls.

    python3 eval/forecast.py FILE...
    python3 eval/forecast.py --self-test

A family is one task with all its repeats. The ratio is what Sugu spends per complete first
attempt, failures included, divided by what Rust spends.
"""

import json
import math
import random
import sys
import tempfile

import compare

DRAWS = 10_000
FAMILIES = 72
REPEATS = 2
SAME = 1.15  # A smaller difference than this factor doesn't matter.
EASY = 0.95
LANGS = compare.LANGS


def cost(session):
    return sum(request["cost"] for request in session["requests"])


def load(paths):
    """{family: [{language: (cost of the first attempt, whether it is complete, cost of both)}]},
    and what is missing or wrong compared with the plan: every task twice, in every language."""
    runs, wrong = {}, []
    for path in paths:
        for line in open(path):
            record = json.loads(line)
            runs.setdefault((record["task"], record["trial"], record["lang"]), []).append(record)
    alike = {tuple(r[k] for k in ("model", "effort", "version", "harness")) for found in runs.values() for r in found}
    if len(alike) > 1:
        wrong.append(f"{len(alike)} different setups")
    planned = {(task, trial, lang) for task in compare.TASKS for trial in range(1, REPEATS + 1) for lang in LANGS}
    families = {}
    for task, trial, lang in sorted(planned | set(runs)):
        found, name = runs.get((task, trial, lang), []), f"{task} #{trial} {lang}"
        if (task, trial, lang) not in planned:
            wrong.append(f"{name} isn't planned")
        elif len(found) != 1:
            wrong.append(f"{name} is there {len(found)} times")
        elif "change" not in found[0] or found[0]["change"]["end"].startswith("stopped"):
            wrong.append(f"{name} was cut short")
        elif found[0]["build"]["lost"] or found[0]["change"]["lost"]:
            wrong.append(f"{name} has a request whose cost is unknown")
        else:
            build, change = found[0]["build"], found[0]["change"]
            families.setdefault(task, {}).setdefault(trial, {})[lang] = (cost(build), build["result"]["complete"], cost(build) + cost(change))
    return {task: list(blocks.values()) for task, blocks in families.items()}, wrong


def ratio(blocks):
    """None when either language completed nothing."""
    price = {}
    for lang in ("sugu", "rust"):
        done = sum(b[lang][1] for b in blocks)
        if not done:
            return None
        price[lang] = sum(b[lang][0] for b in blocks) / done
    return price["sugu"] / price["rust"]


def middle(values):
    """The middle 95% of the values, or None when one of them is undefined."""
    if None in values:
        return None
    values = sorted(values)
    return values[int(0.025 * len(values))], values[math.ceil(0.975 * len(values)) - 1]


def spend(blocks):
    return sum(b[lang][2] for b in blocks for lang in LANGS)


def judge(families):
    """What the numbers of these families say, whichever families they are."""
    names, rng = sorted(families), random.Random(45)
    every = [b for name in names for b in families[name]]
    seen = ratio(every)
    share = {lang: sum(b[lang][1] for b in every) / len(every) for lang in LANGS}
    interval = middle([ratio([b for name in rng.choices(names, k=len(names)) for b in families[name]]) for _ in range(DRAWS)])
    runs = [[rng.choice(families[name]) for name in rng.choices(names, k=FAMILIES)] for _ in range(DRAWS)]
    forecast, spent = middle([ratio(run) for run in runs]), sorted(map(spend, runs))
    numbers = {"ratio": seen, "complete": share, "interval": interval, "forecast": forecast,
               "mean": sum(spent) / DRAWS, "p95": spent[math.ceil(0.95 * DRAWS) - 1]}
    if seen is None or interval is None or forecast is None:
        return "more: a ratio is undefined", numbers
    if min(share["sugu"], share["rust"]) > EASY and 1 / SAME < interval[0] and interval[1] < SAME:
        return "stop", numbers
    if forecast[0] < seen / SAME or forecast[1] > seen * SAME:
        return "more: 72 families aren't precise enough", numbers
    return "run", numbers


def decide(families, wrong=()):
    """The decision, which needs the whole plan and must not depend on one family alone."""
    if wrong:
        return "more: " + "; ".join(wrong), None
    decision, numbers = judge(families)
    if decision in ("run", "stop"):
        other = {name: judge({n: b for n, b in families.items() if n != name})[0] for name in families}
        changed = [f"{name} ({what})" for name, what in other.items() if what != decision]
        if changed:
            return f"more: `{decision}` depends on " + ", ".join(changed), numbers
    return decision, numbers


def self_test():
    """Made-up families whose decision is known."""
    def block(sugu, rust, done=True):
        return {"sugu": (sugu, done, 2 * sugu), "rust": (rust, True, 2 * rust), "typescript": (1, True, 2), "python": (1, True, 2)}
    same = {f"t{i}": [block(1 + i / 10, 1 + i / 10)] * 2 for i in range(9)}
    apart = {f"t{i}": [block(1.5 * (1 + i / 10), 1 + i / 10)] * 2 for i in range(9)}
    wild = {f"t{i}": [block(1 + 9 * (i % 2), 1), block(1, 1)] for i in range(9)}
    cases = {
        "stop": same,
        "run": apart,
        "more: 72": wild,
        "more: a ratio": {f"t{i}": [block(1, 1, False)] * 2 for i in range(9)},
    }
    for want, families in cases.items():
        got, numbers = decide(families)
        assert got.startswith(want), (want, got, numbers)
    assert abs(judge(apart)[1]["ratio"] - 1.5) < 1e-9
    assert middle([None] + [1] * 9999) is None
    # Failures count towards the price of the results that are complete.
    assert abs(ratio([block(1, 1, False), block(1, 1)]) - 2) < 1e-9
    # The whole plan passes. Anything missing, twice, mixed, cut short or unknown stops the decision.
    session = {"requests": [{"cost": 1}], "end": "submitted", "lost": [], "result": {"complete": True}}
    plan = [{"task": t, "trial": n, "lang": lang, "model": "m", "effort": "e", "version": "v", "harness": "h", "build": session, "change": session}
            for t in compare.TASKS for n in (1, 2) for lang in LANGS]
    first = plan[0]
    files = {
        "stop": plan,
        "more: 003-spine-break #1 python is there 0 times": [r for r in plan if (r["task"], r["trial"]) != ("003-spine-break", 1)],
        "more: 007-bolt-credit #1 sugu is there 2 times": [*plan, first],
        "more: 2 different setups": [first | {"version": "w"}, *plan[1:]],
        "more: 007-bolt-credit #1 sugu was cut short": [first | {"change": session | {"end": "stopped: x"}}, *plan[1:]],
        "more: 007-bolt-credit #1 sugu has a request": [first | {"build": session | {"lost": [1]}}, *plan[1:]],
        "more: 003-spine-break #1 python is there": [],
    }
    for want, records in files.items():
        with tempfile.NamedTemporaryFile("w", suffix=".jsonl") as file:
            file.write("".join(json.dumps(r) + "\n" for r in records))
            file.flush()
            got = decide(*load([file.name]))[0]
        assert got.startswith(want), (want, got)
    print("ok")


def main():
    if sys.argv[1:] == ["--self-test"]:
        return self_test()
    decision, n = decide(*load(sys.argv[1:]))
    if n:
        span = lambda pair: f"{pair[0]:.2f} to {pair[1]:.2f}" if pair else "undefined"
        held = len(LANGS) * compare.dearest_request("claude-haiku-5-5", compare.LONGEST_PROMPT, compare.OUTPUT_TOKENS)
        print("Complete first attempts: " + ", ".join(f"{lang} {part:.0%}" for lang, part in n["complete"].items()))
        print(f"Sugu's cost per complete result divided by Rust's: {n['ratio'] and round(n['ratio'], 2)}, middle 95%: {span(n['interval'])}")
        print(f"With {FAMILIES} families: {span(n['forecast'])}")
        print(f"Spent on them at list price: ${n['mean']:.2f} on average, ${n['p95']:.2f} or less in 95% of the runs. On top, one block of requests can set aside ${held:.2f} at the very most")
    print(f"Decision: {decision}")


if __name__ == "__main__":
    main()
