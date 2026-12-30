"""Shows each open pull request of a repository, and its checks that are pending or failed."""
import json
import subprocess
import sys

FIELDS = "number,title,headRefOid,mergeable,mergeStateStatus,statusCheckRollup"
FAILED = {"FAILURE", "ERROR", "CANCELLED", "TIMED_OUT", "ACTION_REQUIRED", "STARTUP_FAILURE"}

gh = subprocess.run(["gh", "pr", "list", "--repo", sys.argv[1], "--limit", "999", "--json", FIELDS], capture_output=True, text=True)
if gh.returncode:
    print(gh.stderr.strip(), file=sys.stderr)
    sys.exit(2)
status = 0
for pr in sorted(json.loads(gh.stdout), key=lambda pr: pr["number"]):
    # A check that ran again is in the list twice.
    newest = {}
    for check in pr["statusCheckRollup"]:
        name = check.get("name") or check["context"]
        if name not in newest or check["startedAt"] >= newest[name]["startedAt"]:
            newest[name] = check
    print(f"#{pr['number']} {pr['title']}")
    print(f"  {pr['headRefOid'][:7]} {pr['mergeable']} {pr['mergeStateStatus']}")
    results = {name: check.get("conclusion") or check.get("state") or "PENDING" for name, check in newest.items()}
    pending = [name for name, result in results.items() if result == "PENDING"]
    failed = [name for name, result in results.items() if result in FAILED]
    if pending:
        print("  pending:", ", ".join(pending))
    if failed:
        print("  failed:", ", ".join(failed))
        status = 1
sys.exit(status)
