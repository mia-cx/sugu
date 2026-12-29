"""Merge a seating plan that two people changed at the same time."""

from merge import Merge
from plan import Phone, Plan


def solve(evening):
    parties = evening.get("parties", {})
    members = {guest: party for party, guests in parties.items() for guest in guests}
    base = Plan(evening["tables"], evening["guests"], members)
    phones = [Phone(base), Phone(base)]
    problems = [phone.make(edits) for phone, edits in zip(phones, evening["phones"])]
    merge = Merge(base, *(phone.plan for phone in phones))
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
