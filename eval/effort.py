"""Compare Haiku's low and medium effort on the same public tasks. No model calls."""

import math

import early_draft
import versions

LANGS = ("sugu", "rust")
ARMS = ("medium", "low")
BUDGET = 4
MARGIN = 0.95


def assess(sugu, rust):
    """Compare the two effects within each family, keeping the languages paired."""
    verdicts = [early_draft.assess(rows)[0] for rows in (sugu, rust)]
    logs = [a[0] - b[0] for a, b in zip(sugu, rust, strict=True)]
    changes = [a[1] - b[1] for a, b in zip(sugu, rust, strict=True)]
    spend = tuple(map(math.exp, early_draft.interval(logs, early_draft.T95)))
    similar = tuple(map(math.exp, early_draft.interval(logs, early_draft.T90)))
    done = early_draft.interval(changes, early_draft.T90)
    ratio, low, high = spend

    def price_change(rows):
        _, _, medium, low, before, after = zip(*rows)
        if sum(before) and sum(after):
            return (math.fsum(low) / sum(after)) / (math.fsum(medium) / sum(before))

    a, b = price_change(sugu), price_change(rust)
    decision = "unresolved"
    if a is None or b is None:
        decision = "no decision: undefined price"
    elif verdicts[0] == "better" and ratio <= MARGIN and high < 1 and a < b:
        decision = "low effort helps Sugu more"
    elif verdicts[1] == "better" and 1 / ratio <= MARGIN and low > 1 and b < a:
        decision = "low effort helps Rust more"
    elif verdicts == ["better", "better"] and similar[1] >= MARGIN and similar[2] <= 1 / MARGIN:
        decision = "similar benefit"
    elif verdicts == ["worse", "worse"]:
        decision = "worse for both"
    return decision, spend, similar, done


def report(records, info, charged, seed, version, checksum):
    """Only the 33 complete four-attempt blocks can decide."""
    options = info["options"]
    names = versions.check_pairs(records, options, charged, seed, ARMS, 1, LANGS)
    if not names:
        return
    if (names != early_draft.families() or options["langs"] != list(LANGS) or options["trials"] != 1
            or options["model"] != versions.MODEL or options["version"] != version or options["effort"] != "medium"
            or info["sugu"] != {version: checksum} or not 0 <= charged <= options["max_dollars"] <= BUDGET
            or any(r["version"] != version or r["model"] != versions.MODEL for r in records)
            or any(run.get("effort") != arm or not any(q["cost"] for q in run["requests"])
                   for r in records for arm, run in r["attempts"].items())):
        return print("No decision. The setup or charges differ from the plan.")

    pairs = {(r["lang"], r["task"]): r["attempts"] for r in records}
    rows = {}
    for lang in LANGS:
        attempts = [pairs[lang, name] for name in names]
        rows[lang] = []
        for pair in attempts:
            values = [(math.fsum(q["cost"] for q in pair[arm]["requests"]), pair[arm]["result"]["complete"])
                      for arm in ARMS]
            rows[lang].append(early_draft.family([values]))
        for arm in ARMS:
            runs = early_draft.summarize(attempts, arm, f"{lang} {arm}")
            replies, tokens, untouched = zip(*(early_draft.before_edit(s, True) for s in runs))
            print(f"  Before editing: {sum(replies)} replies, {sum(tokens)} output tokens, {sum(untouched)} no edit")
            print(f"  Out of tokens: {sum(s['end'] == 'out of tokens' for s in runs)}")
        verdict, (ratio, low, high), (change, lower, upper) = early_draft.assess(rows[lang])
        print(f"Low/medium spend {ratio:.5f}, 95% interval {low:.5f} to {high:.5f}")
        print(f"Completion change {change:+.2%}, 90% interval {lower:+.2%} to {upper:+.2%}. Low effort: {verdict}")

    decision, (ratio, low, high), (_, a, b), (change, lower, upper) = assess(rows["sugu"], rows["rust"])
    print(f"Sugu/Rust ratio of spend ratios {ratio:.5f}, 95% interval {low:.5f} to {high:.5f}, 90% {a:.5f} to {b:.5f}")
    print(f"Difference in completion changes {change:+.2%}, 90% interval {lower:+.2%} to {upper:+.2%}")
    print(f"Decision: {decision}")
