"""Put the plans of two phones together again."""

from plan import Plan

ABSENT = object()


def merge_values(base, one, other):
    """Take what either side changed. Where both changed it differently, the old value stays.

    Return the merged values and the names of the conflicts.
    """
    merged, conflicts = {}, []
    for name in sorted({*base, *one, *other}):
        old, left, right = (side.get(name, ABSENT) for side in (base, one, other))
        if left == right or right == old:
            value = left
        elif left == old:
            value = right
        else:
            conflicts.append(name)
            value = old
        if value is not ABSENT:
            merged[name] = value
    return merged, conflicts


class Merge:
    def __init__(self, base, one, other):
        self.base = base
        self.unseated = []
        tables, table_conflicts = merge_values(base.tables, one.tables, other.tables)
        guests, guest_conflicts = merge_values(base.guests, one.guests, other.guests)
        members, member_conflicts = merge_values(base.members, one.members, other.members)
        self.plan = Plan(tables, guests, {g: party for g, party in members.items() if g in guests})
        self.plan.drop_single_members()
        self.conflicts = [
            *(["table", name] for name in table_conflicts),
            *(["guest", name] for name in guest_conflicts),
            *(["member", name] for name in member_conflicts if name in guests),
        ]
        self.leave_missing_tables()
        self.keep_parties_together()
        for table, seats in tables.items():
            self.make_fit(table, seats)

    def unseat(self, guests):
        for guest in guests:
            if self.plan.guests[guest] is not None:
                self.unseated.append([guest, self.plan.guests[guest]])
        self.plan.place(guests, None)

    def leave_missing_tables(self):
        self.unseat([g for g, table in self.plan.guests.items() if table not in self.plan.tables])

    def keep_parties_together(self):
        for name, guests in sorted(self.plan.parties().items()):
            if len({self.plan.guests[guest] for guest in guests}) > 1:
                self.conflicts.append(["party", name])
                self.unseat(guests)

    def make_fit(self, table, seats):
        """Unseat parties and single guests until the others fit."""
        groups = {tuple(self.plan.together(guest)) for guest in self.plan.at(table)}

        def is_new(group):
            return any(self.base.guests.get(guest) != table for guest in group)

        for group in sorted(groups, key=lambda group: (is_new(group), group), reverse=True):
            if len(self.plan.at(table)) <= seats:
                return
            self.unseat(group)
