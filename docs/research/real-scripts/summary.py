from pathlib import Path
import json
import subprocess
import sys

def targets(folder):
    entries = sorted(p for p in folder.iterdir() if not p.is_symlink())
    if folder / "main.sg" in entries:
        yield folder
        return
    for p in entries:
        if p.is_dir():
            yield from targets(p)
        elif p.is_file() and p.name.endswith(".sg"):
            yield p

passed = failed = errors = 0
for path in targets(Path(".")):
    result = subprocess.run(["sugu", "test", "--json", path], capture_output=True)
    data = json.loads(result.stdout)
    passed += data["passed"]
    failed += len(data["failed"])
    errors += len(data["errors"])
    for failure in data["failed"]:
        print("FAIL", failure["test"], failure["message"])
    for error in data["errors"]:
        print("ERROR", error["file"], error["message"])
print(passed, "passed,", failed, "failed,", errors, "errors")
sys.exit(int(bool(failed or errors)))
