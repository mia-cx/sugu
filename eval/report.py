#!/usr/bin/env python3
"""Tables from eval runs.

report.py collect OUT.csv    one row of numbers per run in results/, without model output
report.py tables RUNS.csv    the tables, as Markdown
report.py syntax             tokens of the same code in each language and variation
"""

import csv
import json
import random
import re
import sys

import common

# Tokens the reference adds to a request, and tokens the gateway adds that no agent wrote.
REFERENCES = {("programs", "sugu"): 419, ("programs", "sugu-alpha"): 3621, "short": 1287, "tiny": 391}
OVERHEAD = 125
FIELDS = ["eval", "model", "task", "lang", "context", "variant", "reference", "trial", "passed", "attempts",
          "input", "cached", "output", "thinking", "reference_tokens", "first_error"]


def collect(path):
    rows = []
    for file in sorted(common.RESULTS.glob("*.jsonl")):
        kind = file.name.split("-")[0]
        for line in file.read_text().splitlines():
            r = json.loads(line)
            size = (REFERENCES.get((kind, r["lang"]), 0) if kind == "programs" else
                    REFERENCES.get(r["reference"], 0) if r["lang"] == "sugu" else 0)
            total = lambda *keys: sum(q[k] for q in r["requests"] for k in keys)
            codes = [w.strip(":") for w in (r["feedback"] or [""])[0].split() if w[1:4].isdigit() and len(w.strip(":")) == 4]
            rows.append({
                "eval": kind, "model": r["model"], "task": r["task"], "lang": r["lang"],
                "context": r.get("context", ""), "variant": r.get("variant", ""),
                "reference": r.get("reference") or ("" if kind == "programs" else "none"), "trial": r["trial"],
                "passed": int(r["passed"]), "attempts": r["attempts"],
                "input": total("input", "cache_write", "cache_read") - OVERHEAD * r["attempts"],
                "cached": total("cache_read"), "output": total("output"), "thinking": total("thinking"),
                "reference_tokens": size * r["attempts"],
                "first_error": codes[0] if codes else ("other" if r["feedback"] else ""),
            })
    with open(path, "w", newline="") as out:
        writer = csv.DictWriter(out, FIELDS, lineterminator="\n")
        writer.writeheader()
        writer.writerows(sorted(rows, key=lambda r: [str(r[f]) for f in FIELDS[:8]]))
    print(f"{len(rows)} runs")


def load(path):
    with open(path) as file:
        rows = list(csv.DictReader(file))
    for r in rows:
        for f in ("passed", "attempts", "input", "cached", "output", "thinking", "reference_tokens"):
            r[f] = int(r[f])
    return rows


def cost(r):
    """Dollars for one run, when the reference is always read from the cache and nothing else is."""
    price_in, price_read, price_out = common.PRICES[r["model"]]
    fresh = r["input"] - r["reference_tokens"]
    return (fresh * price_in + r["reference_tokens"] * price_read + r["output"] * price_out) / 1e6


def table(title, rows, key, order):
    print(f"\n### {title}\n")
    print("| | Runs | Passed | First try | Attempts | Tokens per correct change | Without reference | Written "
          "| Of that, thinking | Price of 1,000, reference cached |")
    print("| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |")
    for name in order:
        group = [r for r in rows if key(r) == name]
        if not group:
            continue
        passed = sum(r["passed"] for r in group)
        per = lambda f: f"{sum(map(f, group)) / passed:,.0f}" if passed else "none passed"
        price = f"${sum(map(cost, group)) / passed * 1000:,.2f}" if passed else ""
        print(f"| {' '.join(filter(None, name)) if isinstance(name, tuple) else name} | {len(group)} | {passed} "
              f"| {sum(r['passed'] and r['attempts'] == 1 for r in group)} "
              f"| {sum(r['attempts'] for r in group) / len(group):.2f} "
              f"| {per(lambda r: r['input'] + r['output'])} "
              f"| {per(lambda r: r['input'] + r['output'] - r['reference_tokens'])} "
              f"| {per(lambda r: r['output'])} | {per(lambda r: r['thinking'])} | {price} |")


def ratio(rows, a, b, measure):
    """Sugu's tokens over another language's, resampling whole tasks for a 95% range."""
    tasks = sorted({r["task"] for r in rows})
    sums = {}
    for lang in (a, b):
        for t in tasks:
            group = [r for r in rows if r["lang"] == lang and r["task"] == t]
            sums[lang, t] = sum(map(measure, group)) / max(sum(r["passed"] for r in group), 1)
    value = lambda chosen: sum(sums[a, t] for t in chosen) / sum(sums[b, t] for t in chosen)
    rng = random.Random(0)
    samples = sorted(value(rng.choices(tasks, k=len(tasks))) for _ in range(4000))
    return f"{value(tasks):.2f} ({samples[100]:.2f}-{samples[3899]:.2f})"


def tables(path):
    rows = load(path)
    programs = [r for r in rows if r["eval"] == "programs"]
    edits = [r for r in rows if r["eval"] == "edits"]
    current = [r for r in edits if r["variant"] == "current" and r["reference"] == "short"]
    langs = ("sugu", "rust", "typescript")
    for model in common.PRICES:
        short = model.removeprefix("claude-")
        mine = [r for r in programs if r["model"] == model]
        table(f"Programs, {short}", mine, lambda r: r["lang"], ("sugu", "sugu-alpha", "sugu-none", "lua", "rust", "typescript"))
        mine = [r for r in current if r["model"] == model]
        table(f"Edits, {short}", mine, lambda r: (r["lang"], r["context"]),
              [(lang, c) for c in ("interfaces", "source") for lang in langs])
    print("\n### Sugu's tokens divided by another language's (95% range over tasks)\n")
    print("| | All tokens | Without reference | Written |\n| --- | ---: | ---: | ---: |")
    measures = (lambda r: r["input"] + r["output"], lambda r: r["input"] + r["output"] - r["reference_tokens"],
                lambda r: r["output"])
    for model in list(common.PRICES)[:2]:
        for label, group, others in (
            ("programs", [r for r in programs if r["lang"] in ("sugu", "lua", "rust", "typescript")], ("lua", "rust", "typescript")),
            ("edits, interfaces", [r for r in current if r["context"] == "interfaces"], ("rust", "typescript")),
            ("edits, source", [r for r in current if r["context"] == "source"], ("rust", "typescript")),
        ):
            mine = [r for r in group if r["model"] == model]
            for other in others:
                print(f"| {model.removeprefix('claude-')}, {label}, against {other} | "
                      + " | ".join(ratio(mine, "sugu", other, m) for m in measures) + " |")
    faces = [r for r in edits if r["lang"] == "sugu" and r["context"] == "interfaces" and "opus" not in r["model"]]
    varied = [r for r in faces if r["reference"] == "short"]
    table("Variations, both batch models", varied, lambda r: r["variant"], sorted({r["variant"] for r in varied}, key=lambda v: (v != "current", v)))
    table("Reference sizes, by model", [r for r in faces if r["variant"] == "current"],
          lambda r: (r["model"].removeprefix("claude-"), r["reference"]),
          [(m, s) for m in ("haiku-5-5", "sonnet-5-6") for s in ("short", "tiny", "none")])
    table("Edit tasks, interfaces, both batch models", [r for r in current if r["context"] == "interfaces" and "opus" not in r["model"]],
          lambda r: (r["task"], r["lang"]), [(t, lang) for t in sorted({r["task"] for r in edits}) for lang in langs])
    print("\nFirst error of each failed first attempt:\n")
    for label, group in (("Sugu, short reference", [r for r in edits if r["lang"] == "sugu" and r["reference"] == "short"]),
                         ("Rust and TypeScript", [r for r in edits if r["lang"] != "sugu"])):
        counts = {}
        for r in group:
            counts[r["first_error"]] = counts.get(r["first_error"], 0) + 1
        print(f"- {label}, {len(group)} runs: {counts}")


def syntax():
    from edits import MODULES, Task, base, interfaces, messages, path_of
    from variants import VARIANTS
    common.build_tools()
    model = "claude-haiku-5-5"
    print("| | Source | Interfaces |\n| --- | ---: | ---: |")
    for lang in ("sugu", "rust", "typescript"):
        files = base(lang)
        shown = interfaces(lang, files, MODULES)
        source = "\n".join(files[path_of(lang, m)] for m in MODULES)
        print(f"| {lang} | {common.count(model, source):,} | {common.count(model, chr(10).join(shown.values())):,} |")
    print("\n| Variation | Source | Interfaces | Reference |\n| --- | ---: | ---: | ---: |")
    for name, kind in VARIANTS.items():
        variant = kind()
        files = variant.prepare(base("sugu"))
        shown = interfaces("sugu", files, MODULES)
        source = "\n".join(variant.show(files[path_of("sugu", m)]) for m in MODULES)
        face = "\n".join(variant.show(t) for t in shown.values())
        text = variant.reference(common.reference("core", "modules"))
        print(f"| {name} | " + " | ".join(f"{common.count(model, t):,}" for t in (source, face, text)) + " |")
    print("\n| Module, without comments | Sugu | Rust | TypeScript |\n| --- | ---: | ---: | ---: |")
    for m in MODULES:
        code = [without_comments(base(lang)[path_of(lang, m)]) for lang in ("sugu", "rust", "typescript")]
        print(f"| `{m}` | " + " | ".join(f"{common.count(model, t):,}" for t in code) + " |")
    print("\n| Shorthand Sugu does not have | Uses | Tokens saved |\n| --- | ---: | ---: |")
    source = "\n".join(base("sugu")[path_of("sugu", m)] for m in MODULES)
    full, text = common.count(model, source), source
    for name, shorten in SHORTHANDS.items():
        shorter, uses = shorten(source)
        text = shorten(text)[0]
        print(f"| {name} | {uses} | {full - common.count(model, shorter):,} |")
    print(f"| All of them | | {full - common.count(model, text):,} of {full:,} |")
    print("\n| First error message | Sugu | Rust | TypeScript |\n| --- | ---: | ---: | ---: |")
    for name in ("change-pixels", "change-files"):
        tasks = [Task(name, lang) for lang in ("sugu", "rust", "typescript")]
        texts = [messages(t, t.files, VARIANTS["current"]())[0] for t in tasks]
        print(f"| `{name}` | " + " | ".join(f"{common.count(model, t):,}" for t in texts) + " |")


def without_comments(text):
    return re.sub(r"(?m)^\s*(//|/\*\*| \*).*\n", "", text)


def for_loops(text):
    """`for i in a..b { }` for a counter that is declared, tested and increased by hand."""
    loop = re.compile(r"(?m)^( *)let (\w+) = (\w+)\n((?:\1let .*\n)*)\1while \2 < (.+) \{\n"
                      r"((?:(?!\1\}).*\n)*?)\1    \2 = \2 \+ 1\n\1\}")
    total, found = 0, 1
    while found:
        text, found = loop.subn(lambda m: f"{m[4]}{m[1]}for {m[2]} in {m[3]}..{m[5]} {{\n{m[6]}{m[1]}}}", text)
        total += found
    return text, total


def array_methods(text):
    text, a = re.subn(r"Array#length\(&([\w.]+)\)", r"\1.length", text)
    text, b = re.subn(r"Array#push\(&mut ([\w.]+), ", r"\1.push(", text)
    text, c = re.subn(r"Array#pop\(&mut ([\w.]+)\)", r"\1.pop()", text)
    return text, a + b + c


# Rewrites of the sample modules, for counting only. No checker accepts them.
SHORTHANDS = {
    "`for i in a..b`": for_loops,
    "`x += 1`": lambda t: re.subn(r"(?m)^( *)(\S+) = \2 ([+\-*/]) ", r"\1\2 \3= ", t),
    "`xs.length`, `xs.push(x)`, `xs.pop()`": array_methods,
    "`name:` for `name: name`": lambda t: re.subn(r"\b(\w+): \1(?=[,)])", r"\1:", t),
}


if __name__ == "__main__":
    {"collect": collect, "tables": tables, "syntax": syntax}[sys.argv[1]](*sys.argv[2:])
