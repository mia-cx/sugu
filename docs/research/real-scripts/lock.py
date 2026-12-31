"""Compare installed versions by path in two npm lockfiles (v2 or v3)."""
import json
import sys


def versions(name):
    with open(name, encoding="utf-8") as file:
        packages = json.load(file)["packages"]
    return {path: p["version"] for path, p in packages.items()
            if path and isinstance(p.get("version"), str)}


if len(sys.argv) != 3:
    sys.exit("usage: lock.py BEFORE AFTER")
before, after = map(versions, sys.argv[1:])
changes = [f"+ {p} {after[p]}" for p in after.keys() - before.keys()]
changes += [f"- {p} {before[p]}" for p in before.keys() - after.keys()]
changes += [f"~ {p} {before[p]} -> {after[p]}" for p in before.keys() & after.keys()
            if before[p] != after[p]]
for line in sorted(changes):
    print(line)
