"""The weekly report on stalls without staff."""

from collections import defaultdict


def new_stall():
    return {"sold": defaultdict(int), "owed": 0, "taken": 0, "short_on": defaultdict(int)}


def worst_day(short_on):
    day = max(sorted(short_on), key=short_on.get, default=None)
    return day if day is not None and short_on[day] > 0 else None


def solve(week):
    stalls, queries = defaultdict(new_stall), []
    for name, day, item, put_out, left, price in week["sheets"]:
        stall = stalls[name]
        if left > put_out:
            queries.append([name, day, item])
            continue
        sold = put_out - left
        stall["sold"][item] += sold
        stall["owed"] += sold * price
        stall["short_on"][day] += sold * price
    for name, day, pence in week["tins"]:
        stalls[name]["taken"] += pence
        stalls[name]["short_on"][day] -= pence
    report = [
        {
            "stall": name,
            "sold": dict(stall["sold"]),
            "owed": stall["owed"],
            "taken": stall["taken"],
            "short": stall["owed"] - stall["taken"],
            "worst": worst_day(stall["short_on"]),
        }
        for name, stall in sorted(stalls.items())
    ]
    return {"stalls": report, "queries": queries}
