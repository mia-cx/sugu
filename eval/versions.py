"""The two Sugu builds in docs/eval-plan.md. No model calls here."""

import math
import random
import shutil
import subprocess

import common

OLD, NEW = "560dec1", "1c09b89"
MODEL = "claude-haiku-5-5"
TRIALS = 3
SAVING = 0.15


def families(practice):
    """Require the whole first batch before starting a run."""
    names = sorted(p.parent.name for p in practice.glob("0[23][0-9]-*/task.json") if 25 <= int(p.parent.name[:3]) <= 33)
    if [int(name[:3]) for name in names] != list(range(25, 34)):
        raise SystemExit("Expected one public task each for 025–033. Use --tasks for an offline check.")
    return ",".join(names)


def prepare(folder, builds=(OLD, NEW)):
    """Give each sandbox only its own compiler, matching references and the same check/run scripts."""
    roots = {}
    for version in builds:
        root = roots[version] = folder / version
        (root / "sugu").mkdir(parents=True)
        (root / "docs").mkdir()
        (root / "compare").symlink_to((common.TOOLS / "compare").resolve())
        binary = f"sugu-{version}"
        shutil.copy(common.TOOLS / "sugu" / binary, root / "sugu" / binary)
        for name in ("alpha.md", "cookbook.md", "for-agents.md"):
            text = subprocess.check_output(["git", "show", f"{version}:docs/{name}"], cwd=common.ROOT)
            if name != "for-agents.md":
                (root / "docs" / name).write_bytes(text)
            elif subprocess.check_output([root / "sugu" / binary, "guide"]) != text:
                raise SystemExit(f"{binary} has the wrong guide")
    return roots


def order(names, trial, seed, arms=(OLD, NEW)):
    """Alternate within each family, balancing who goes first within and across trials."""
    shuffled = sorted(names)
    random.Random(seed).shuffle(shuffled)
    return {name: arms if (index + trial) % 2 else arms[::-1] for index, name in enumerate(shuffled)}


def totals(runs):
    """Include the full cost of a failed or never-edited attempt."""
    complete = sum(run["result"]["complete"] for run in runs)
    cost = math.fsum(q["cost"] for run in runs for q in run["requests"])
    before, untouched, drafts = [], 0, 0
    for run in runs:
        edit = next((c["reply"] for c in run["commands"] if c["source_changed"]), None)
        untouched += edit is None
        drafts += run.get("draft_complete", False)
        requests = run["requests"]
        before.extend(q["cost"] for q in (requests[:edit - 1] if edit else requests))
    return cost, complete, math.fsum(before), untouched, drafts


def decision(old, new):
    """A saving counts only if it costs at most one completion."""
    a, n = old[:2]
    b, m = new[:2]
    if not n or not m or not a or not b:
        return "undecided"
    if b / m <= (1 - SAVING) * a / n and m >= n - 1:
        return "better"
    if a / n <= (1 - SAVING) * b / m and n >= m - 1:
        return "worse"
    return "undecided"


def check_pairs(records, options, charged, seed, arms, trials, langs=("sugu",)):
    """Refuse a decision if a pair is missing, interrupted or out of order."""
    names = options["tasks"].split(",")
    expected = {(name, t, lang) for name in names for t in range(1, trials + 1) for lang in langs}
    print(f"Charged up to ${charged:.4f}, including probes and interrupted pairs.")
    if len(records) != len(expected) or {(r["task"], r["trial"], r["lang"]) for r in records} != expected:
        return print("No decision. Missing or duplicate pairs.")
    for record in records:
        attempts = record.get("attempts", {})
        if (tuple(attempts) != order(names, record["trial"], seed, arms)[record["task"]]
                or record["harness"] != options["harness"] or record["effort"] != "medium"
                or any(s["lost"] or s["end"].startswith("stopped") or not s["requests"]
                       or any(q["model"] != MODEL for q in s["requests"]) for s in attempts.values())):
            return print("No decision. Interrupted pair or unexpected setup.")
    return names


def report(records, options, charged, seed):
    """Only the planned 27 pairs can decide. Keep each family's repeats together."""
    names = check_pairs(records, options, charged, seed, (OLD, NEW), TRIALS)
    if not names:
        return
    print("Family  Version  Complete  Spend  Per complete  Before edit  No edit  First draft passed")
    for name in [*names, None]:
        for version in (OLD, NEW):
            runs = [r["attempts"][version] for r in records if name is None or r["task"] == name]
            cost, done, before, untouched, drafts = totals(runs)
            price = f"${cost / done:.5f}" if done else "—"
            print(f"{name[:3] if name else 'All'}  {version}  {done}/{len(runs)}  ${cost:.5f}  {price}  ${before:.5f}  {untouched}  {drafts}")
    if sorted(int(name[:3]) for name in names) != list(range(25, 34)):
        return print("No decision. These are not the nine planned families.")
    for name in [None, *names]:
        old, new = [totals([r["attempts"][v] for r in records if r["task"] != name]) for v in (OLD, NEW)]
        ratio = f"{(new[0] / new[1]) / (old[0] / old[1]):.3f}" if old[0] and old[1] and new[1] else "undefined"
        label = f"Without {name[:3]}" if name else f"Decision for {NEW}"
        print(f"{label}: new/old {ratio}, {decision(old, new)}")
