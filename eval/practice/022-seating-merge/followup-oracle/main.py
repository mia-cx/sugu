"""Merge a seating plan that several people changed at the same time."""

from merge import Merge
from plan import Phone, Plan


def solve(evening):
    parties = evening.get("parties", {})
    members = {guest: party for party, guests in parties.items() for guest in guests}
    base = Plan(evening["tables"], evening["guests"], members)
    phones = [Phone(base) for _ in evening["phones"]]
    problems = [phone.make(edits) for phone, edits in zip(phones, evening["phones"])]
    plans = [phone.plan for phone in phones]
    merge = Merge(base, plans, plans[evening["host"] - 1] if "host" in evening else None)
    answer = {
        "problems": problems,
        "tables": merge.plan.tables,
        "guests": merge.plan.guests,
        "conflicts": merge.conflicts,
        "unseated": sorted(merge.unseated),
    }
    if "parties" in evening:
        answer["parties"] = merge.plan.parties()
    return answer
