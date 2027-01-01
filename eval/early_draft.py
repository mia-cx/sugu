"""The two guide comparisons in docs/eval-plan.md. No model calls."""

import hashlib
import math
import statistics

import common
import versions

VERSION = "d4dd7f3"
SHA256 = "0df189fc8ed92a979ba77856a2ef9dc34635b2b6c11bceba4a0c2aaa575fc90b"
SENTENCE = "For a large change, write and check one working part before planning the rest."
CONTROL, EARLY = ARMS = ("control", "early")
EXAMPLE = "example"
EXAMPLE_ARMS = (CONTROL, EXAMPLE)
EXAMPLE_BUDGET = 6
LONG_REPLY = 4000
EXAMPLE_FILE = common.EVAL / "guide-example.md"
GUIDE_SHA256 = "0bb1f40f722cf007a4541c4e51286baf1bf907ae2bec1bc12eb55ee018eb4f9e"
TRIALS = 2
FAMILIES = 33
# Two-sided Student intervals across the 33 families (32 degrees of freedom).
T95, T90 = 2.037, 1.694


def with_example(guide):
    """Insert the example before the links and check the whole guide before spending anything."""
    links = "\n[Cookbook]"
    changed = guide.replace(links, EXAMPLE_FILE.read_text() + links)
    if hashlib.sha256(changed.encode()).hexdigest() != GUIDE_SHA256:
        raise SystemExit("The guide with the example differs from the plan.")
    return changed


def families():
    """Keep the original 33 even when new practice tasks appear."""
    names = sorted(p.parent.name for p in (common.EVAL / "practice").glob("[0-9][0-9][0-9]-*/task.json")
                   if int(p.parent.name[:3]) <= FAMILIES)
    if [int(name[:3]) for name in names] != list(range(1, FAMILIES + 1)):
        raise SystemExit("Expected one public task each for 001–033.")
    return names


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
    spend_t, done_t = {24: (2.069, 1.714), FAMILIES: (T95, T90)}[len(rows)]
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


def long_replies(run):
    """Total output through the first non-copy edit, and the part in later long replies."""
    before, _, _ = before_edit(run, ignore_copies=True)
    tokens = [q["output"] for q in run["requests"][:before + 1]]
    long = [n for n in tokens if n >= LONG_REPLY]
    return sum(tokens), sum(long[1:])


def summarize(pairs, arm, label):
    """Spend, completions and the effect of going first in a pair."""
    runs = [pair[arm] for pair in pairs]
    cost, count, *_ = versions.totals(runs)
    price = f"${cost / count:.5f}" if count else "—"
    print(f"{label}: ${cost:.5f}, {count}/{len(runs)} complete, {price} per complete")
    for i, position in enumerate(("first", "second")):
        group = [pair[arm] for pair in pairs if list(pair)[i] == arm]
        print(f"  {position}: {sum(r['result']['complete'] for r in group)}/{len(group)} complete")
    return runs


def planned_examples(prompts, names):
    """Every pair must differ only by the frozen example, in the planned position."""
    control, changed = (prompts.get(arm, {}) for arm in EXAMPLE_ARMS)
    if set(control) != set(changed) or set(control) != {name + " sugu" for name in names}:
        return False
    addition = EXAMPLE_FILE.read_text()
    for key, prompt in changed.items():
        guide = prompt[prompt.find("# Writing Sugu\n"):]
        if (hashlib.sha256(guide.encode()).hexdigest() != GUIDE_SHA256
                or addition not in guide or prompt.replace(addition, "", 1) != control[key]):
            return False
    return True


def describe_example(records, arm, runs):
    """Describe long replies and the mix of inputs without changing the decision."""
    total, later = zip(*(long_replies(run) for run in runs))
    print(f"  Through first non-copy edit: {statistics.mean(total):.1f} output tokens per attempt, "
          f"{sum(x > 0 for x in later)}/{len(runs)} with two or more replies of at least {LONG_REPLY} tokens, "
          f"{statistics.mean(later):.1f} tokens per attempt in second and later long replies")
    for kind in ("json", "text"):
        pairs = [r["attempts"] for r in records if r["input"] == kind]
        summarize(pairs, arm, f"  {kind} input")


def report(records, info, charged, seed, version=VERSION, checksum=SHA256):
    """Only matched attempts on the planned build and all 33 families can decide."""
    options = info["options"]
    example = options.get("guide_example")
    arms = EXAMPLE_ARMS if example else ARMS
    names = versions.check_pairs(records, options, charged, seed, arms, TRIALS)
    if not names:
        return
    if (names != families() or info["sugu"] != {version: checksum}
            or any(r["version"] != version or r["lang"] != "sugu" for r in records)):
        return print("No decision. These aren't the planned tasks or compiler.")
    if example and (options["langs"] != ["sugu"] or options["trials"] != TRIALS
                    or options["model"] != versions.MODEL or options["effort"] != "medium"
                    or options["version"] != version or not 0 <= charged <= options["max_dollars"] <= EXAMPLE_BUDGET
                    or not planned_examples(info.get("prompts", {}), names)
                    or any(r["model"] != versions.MODEL for r in records)
                    or any(not any(q["cost"] for q in run["requests"])
                           for r in records for run in r["attempts"].values())):
        return print("No decision. The setup or charges differ from the plan.")
    paired = {name: [] for name in names}
    for record in records:
        pair = [record["attempts"][arm] for arm in arms]
        paired[record["task"]].append([(math.fsum(q["cost"] for q in run["requests"]), run["result"]["complete"])
                                       for run in pair])
    for arm in arms:
        runs = summarize([r["attempts"] for r in records], arm, arm)
        if example:
            describe_example(records, arm, runs)
        for ignore, label in ((False, "any edit"), (True, "excluding copies")):
            replies, tokens, untouched = zip(*(before_edit(run, ignore) for run in runs))
            print(f"  Before edit ({label}): {sum(replies)} replies, {sum(tokens)} output tokens, {sum(untouched)} no edit")
    answer, (ratio, low, high), (change, lower, upper) = assess([family(pairs) for pairs in paired.values()])
    print(f"Spend ratio {ratio:.4f}, 95% interval {low:.4f} to {high:.4f}")
    print(f"Completion change {change:+.2%}, 90% interval {lower:+.2%} to {upper:+.2%}")
    print(f"Decision: {answer}")
