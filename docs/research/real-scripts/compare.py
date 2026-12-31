"""Compares two logs of `go test -json ./...` and lists what changed."""
import json
import sys


def read(path):
    results = {}
    for line in open(path):
        # A broken build writes plain lines in between.
        if not line.startswith("{"):
            continue
        event = json.loads(line)
        if "Test" in event and event["Action"] in ("pass", "fail", "skip"):
            results[f"{event['Package']} {event['Test']}"] = event["Action"]
    return results


def show(title, names):
    if names:
        print(f"{title} ({len(names)}):")
        for name in sorted(names):
            print(f"  {name}")


before, after = read(sys.argv[1]), read(sys.argv[2])
failing = [n for n in after if after[n] == "fail" and before.get(n) != "fail"]
show("Newly failing", failing)
show("Fixed", [n for n in after if after[n] == "pass" and before.get(n) == "fail"])
show("Gone", before.keys() - after.keys())
still = sum(after[n] == "fail" for n in after) - len(failing)
print(f"{len(after)} tests, {still} still failing")
sys.exit(1 if failing else 0)
