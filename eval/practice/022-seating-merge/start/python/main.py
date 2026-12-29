"""Merge a seating plan that two people changed at the same time."""

from merge import merge
from plan import Phone, Plan


def solve(evening):
    base = Plan(evening["tables"], evening["guests"])
    phones = [Phone(base), Phone(base)]
    problems = [phone.make(edits) for phone, edits in zip(phones, evening["phones"])]
    plan, conflicts, unseated = merge(base, *(phone.plan for phone in phones))
    return {
        "problems": problems,
        "tables": plan.tables,
        "guests": plan.guests,
        "conflicts": conflicts,
        "unseated": unseated,
    }
