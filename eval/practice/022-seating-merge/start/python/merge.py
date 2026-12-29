"""Put the plans of two phones together again."""

from plan import Plan

ABSENT = object()


def merge_values(kind, base, one, other, conflicts):
    """Take what either side changed. Where both changed it differently, the old value stays."""
    merged = {}
    for name in sorted({*base, *one, *other}):
        old, left, right = (side.get(name, ABSENT) for side in (base, one, other))
        if left == right or right == old:
            value = left
        elif left == old:
            value = right
        else:
            conflicts.append([kind, name])
            value = old
        if value is not ABSENT:
            merged[name] = value
    return merged


def merge(base, one, other):
    """Return the merged plan, the conflicts, and who lost their seat."""
    conflicts, unseated = [], []
    plan = Plan(
        merge_values("table", base.tables, one.tables, other.tables, conflicts),
        merge_values("guest", base.guests, one.guests, other.guests, conflicts),
    )
    for guest, table in plan.guests.items():
        if table is not None and table not in plan.tables:
            plan.guests[guest] = None
            unseated.append([guest, table])
    for table, seats in plan.tables.items():
        crowd = plan.at(table)
        # Newcomers go first, and of those the last by name.
        crowd.sort(key=lambda guest: (base.guests.get(guest) != table, guest))
        for guest in crowd[seats:]:
            plan.guests[guest] = None
            unseated.append([guest, table])
    return plan, conflicts, sorted(unseated)
