"""The weekly report on stalls without staff."""

from collections import defaultdict


def read_sheets(lines):
    """Sort the batches by stall and day, and set aside the lines that can't be right."""
    batches, queries = defaultdict(list), []
    for stall, day, item, put_out, left, price in lines:
        if left > put_out:
            queries.append([stall, day, item])
        else:
            batches[stall, day].append((item, put_out - left, price))
    return batches, queries


def report_stall(name, tins, batches):
    sold, short_on = defaultdict(int), defaultdict(int)
    owed = taken = 0
    for day, pence in tins:
        for item, count, price in batches[name, day]:
            sold[item] += count
            owed += count * price
            short_on[day] += count * price
        taken += pence
        short_on[day] -= pence
    worst = max(sorted(short_on), key=short_on.get, default=None)
    if worst is not None and short_on[worst] <= 0:
        worst = None
    return {
        "stall": name,
        "sold": dict(sold),
        "owed": owed,
        "taken": taken,
        "short": owed - taken,
        "worst": worst,
    }


def solve(week):
    batches, queries = read_sheets(week["sheets"])
    tins = {line[0]: [] for line in week["sheets"]}
    for stall, day, pence in week["tins"]:
        tins.setdefault(stall, []).append((day, pence))
    report = [report_stall(name, tins[name], batches) for name in sorted(tins)]
    return {"stalls": report, "queries": queries}
