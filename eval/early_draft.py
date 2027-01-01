"""The early draft comparison in docs/eval-plan.md. No model calls."""

import hashlib
import math
import statistics

import common
import versions

VERSION = "d4dd7f3"
SHA256 = "0df189fc8ed92a979ba77856a2ef9dc34635b2b6c11bceba4a0c2aaa575fc90b"
SENTENCE = "For a large change, write and check one working part before planning the rest."
CONTROL, EARLY = ARMS = ("control", "early")
TRIALS = 2
FAMILIES = 33


def families():
    """Keep the original 33 even when new practice tasks appear."""
    names = sorted(p.parent.name for p in (common.EVAL / "practice").glob("[0-9][0-9][0-9]-*/task.json")
                   if int(p.parent.name[:3]) <= FAMILIES)
    if [int(name[:3]) for name in names] != list(range(1, FAMILIES + 1)):
        raise SystemExit("Expected one public task each for 001–033.")
    return names


def check_build(root):
    """A matching guide alone doesn't identify the compiler."""
    if hashlib.sha256((root / "sugu" / f"sugu-{VERSION}").read_bytes()).hexdigest() != SHA256:
        raise SystemExit(f"Wrong release build for {VERSION}.")


def family(pairs):
    """Average within a task. Each pair holds (spend, complete) for each guide."""
    logs = change = old = new = before = after = 0
    for (a, x), (b, y) in pairs:
        logs += math.log(b / a)
        change += y - x
        old += a
        new += b
        before += x
        after += y
    return logs / len(pairs), change / len(pairs), old, new, before, after


def interval(values, critical):
    """Student interval across tasks, keeping repeats together."""
    n = len(values)
    mean = statistics.fmean(values)
    radius = critical * math.sqrt(math.fsum((x - mean) ** 2 for x in values) / (n * (n - 1)))
    return mean, mean - radius, mean + radius


def assess(rows):
    """Use the same decision for the offline calibration and the experiment."""
    logs, changes, old, new, before, after = zip(*rows)
    # Two-sided 95% and 90% t intervals. Calibration also uses round four alone.
    spend_t, done_t = {24: (2.069, 1.714), FAMILIES: (2.037, 1.694)}[len(rows)]
    spend = tuple(map(math.exp, interval(logs, spend_t)))
    done = interval(changes, done_t)
    ratio, low, high = spend
    diff, lower, upper = done
    decision = "undecided"
    if sum(before) and sum(after):
        a = math.fsum(old) / sum(before)
        b = math.fsum(new) / sum(after)
        if ratio <= 0.95 and high < 1 and b < a and diff >= -0.05 and lower > -0.10:
            decision = "better"
        elif 1 / ratio <= 0.95 and low > 1 and a < b and diff <= 0.05 and upper < 0.10:
            decision = "worse"
    return decision, spend, done


def before_edit(run, ignore_copies):
    """Count only replies strictly before the first edit, or all if there was none."""
    first = next((c["reply"] for c in run["commands"]
                  if c["source_changed"] and not (ignore_copies and c["copy_only"])), None)
    requests = run["requests"] if first is None else run["requests"][:first - 1]
    return len(requests), sum(q["output"] for q in requests), first is None


def report(records, info, charged, seed):
    """Only matched attempts on the planned build and all 33 families can decide."""
    options = info["options"]
    names = versions.check_pairs(records, options, charged, seed, ARMS, TRIALS)
    if not names:
        return
    if (names != families() or info["sugu"] != {VERSION: SHA256}
            or any(r["version"] != VERSION or r["lang"] != "sugu" for r in records)):
        return print("No decision. These aren't the planned tasks or compiler.")
    paired = {name: [] for name in names}
    for record in records:
        pair = [record["attempts"][arm] for arm in ARMS]
        paired[record["task"]].append([(math.fsum(q["cost"] for q in run["requests"]), run["result"]["complete"])
                                       for run in pair])
    for arm in ARMS:
        runs = [r["attempts"][arm] for r in records]
        cost, count, *_ = versions.totals(runs)
        price = f"${cost / count:.5f}" if count else "—"
        print(f"{arm}: ${cost:.5f}, {count}/{len(runs)} complete, {price} per complete")
        for i, position in enumerate(("first", "second")):
            group = [r["attempts"][arm] for r in records if list(r["attempts"])[i] == arm]
            print(f"  {position}: {sum(r['result']['complete'] for r in group)}/{len(group)} complete")
        for ignore, label in ((False, "any edit"), (True, "excluding copies")):
            replies, tokens, untouched = zip(*(before_edit(run, ignore) for run in runs))
            print(f"  Before edit ({label}): {sum(replies)} replies, {sum(tokens)} output tokens, {sum(untouched)} no edit")
    answer, (ratio, low, high), (change, lower, upper) = assess([family(pairs) for pairs in paired.values()])
    print(f"Spend ratio {ratio:.4f}, 95% interval {low:.4f} to {high:.4f}")
    print(f"Completion change {change:+.2%}, 90% interval {lower:+.2%} to {upper:+.2%}")
    print(f"Decision: {answer}")
