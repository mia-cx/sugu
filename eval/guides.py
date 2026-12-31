#!/usr/bin/env python3
"""Whether a draft of the guide should replace the shipped one.

    python3 eval/pilot.py --arms sugu-guide,sugu-compact --tasks rank-issues,test-times,report-errors,fix-undo,NEW
    python3 eval/scripts.py --version 4352d4b --guides sugu-guide=docs/for-agents.md,sugu-compact=eval/reference/compact.md
    python3 eval/guides.py sugu-guide sugu-compact RESULTS...

The rule was fixed before the first result. The draft wins if a correct answer is cheaper in at
least seven of ten tasks and over all of them, each weighing the same, and if no more answers
are refused or wrong. The price takes the fixed part of the prompt as read from the cache, which
is the instructions, the guide and the interfaces next to it, and the rest as new.
"""

import json
import statistics
import sys

import common
import pilot
import scripts

NEEDED = 0.7
OVERHEAD = 125  # What the API adds to each request, from `common.overhead`. No agent wrote it.


def head(record):
    """What goes along with every request of this run."""
    if record["task"] in {task.name for task in scripts.TASKS}:
        text = "docs/for-agents.md" if record["arm"] == "sugu-guide" else f"eval/reference/{pilot.DRAFTS[record['arm']]}.md"
        return scripts.PROTOCOL + (common.ROOT / text).read_text()
    return pilot.Case(record["task"], record["arm"]).system()


def main():
    old, new, *files = sys.argv[1:]
    records = [json.loads(line) for name in files for line in open(name)]
    stopped = [r for r in records if r["outcome"].startswith("stopped: ")]
    if stopped:
        sys.exit(f"{len(stopped)} runs were stopped from outside. Run them again first.")
    fresh, read, written = common.PRICES[records[0]["model"]]
    tasks = sorted({r["task"] for r in records})
    sums = {}
    for task in tasks:
        for arm in (old, new):
            runs = [r for r in records if (r["task"], r["arm"]) == (task, arm)]
            size = common.count(runs[0]["model"], head(runs[0]))
            asked = [q for r in runs for q in r["requests"]]
            prompt = sum(q["input"] + q["cache_write"] + q["cache_read"] - OVERHEAD for q in asked)
            output = sum(q["output"] for q in asked)
            good = sum(r["outcome"] == "passed" for r in runs)
            cost = lambda guide: (size * len(asked) * guide + (prompt - size * len(asked)) * fresh + output * written) / 1e3
            sums[task, arm] = {
                "runs": len(runs), "good": good, "first": sum(not r["feedback"] and r["outcome"] == "passed" for r in runs),
                "bad": sum(len(r["feedback"]) + (r["outcome"] != "passed") for r in runs), "looked": sum(len(r.get("looked_up", [])) for r in runs),
                "tokens": (prompt + output) / good if good else None, "output": output / good if good else None,
                # Dollars for 1,000 correct answers, with the guide from the cache and without a cache.
                "cached": cost(read) / good if good else float("inf"), "cold": cost(fresh) / good if good else float("inf"),
            }
    print("| Task | Guide | Correct | First try | Refused or wrong | Lookups | Tokens | Written | $ per 1,000, cached | $ cold |")
    print("| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |")
    for (task, arm), s in sums.items():
        print(f"| {task} | {arm} | {s['good']} of {s['runs']} | {s['first']} | {s['bad']} | {s['looked']} | {s['tokens'] or 0:,.0f} | {s['output'] or 0:,.0f} | {s['cached']:.3f} | {s['cold']:.3f} |")
    cheaper = [t for t in tasks if sums[t, new]["cached"] < sums[t, old]["cached"]]
    mean = {arm: statistics.mean(sums[t, arm]["cached"] for t in tasks) for arm in (old, new)}
    bad = {arm: sum(sums[t, arm]["bad"] for t in tasks) for arm in (old, new)}
    for arm in (old, new):
        print(f"\n{arm}: ${mean[arm]:.3f} per 1,000 correct answers cached, ${statistics.mean(sums[t, arm]['cold'] for t in tasks):.3f} cold, "
              f"{statistics.mean(sums[t, arm]['output'] or 0 for t in tasks):,.0f} tokens written, {bad[arm]} refused or wrong")
    print(f"\n{new} is cheaper in {len(cheaper)} of {len(tasks)} tasks: {', '.join(cheaper)}")
    wins = len(cheaper) >= NEEDED * len(tasks) and mean[new] < mean[old] and bad[new] <= bad[old]
    print(f"By the rule, {new if wins else old} it is.")


if __name__ == "__main__":
    main()
