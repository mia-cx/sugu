"""Put the plans of all phones together again."""

from plan import Plan

ABSENT = object()


def merge_values(base, phones, host):
    """Take what the phones changed. Where they changed it differently, the host has the last word.

    Without a host, or if the host didn't change it, the old value stays. Return the merged values
    and the names of the conflicts.
    """
    merged, conflicts = {}, []
    for name in sorted(set(base).union(*phones)):
        old = base.get(name, ABSENT)
        changes = {phone.get(name, ABSENT) for phone in phones} - {old}
        if len(changes) > 1:
            conflicts.append(name)
            value = old if host is None else host.get(name, ABSENT)
        else:
            value = changes.pop() if changes else old
        if value is not ABSENT:
            merged[name] = value
    return merged, conflicts


class Merge:
    def __init__(self, base, phones, host=None):
        self.base, self.host = base, host

        def merged(part):
            values = [getattr(phone, part) for phone in phones]
            return merge_values(getattr(base, part), values, host and getattr(host, part))

        self.unseated = []
        tables, table_conflicts = merged("tables")
        guests, guest_conflicts = merged("guests")
        members, member_conflicts = merged("members")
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

        def is_kept(group):
            return self.host and all(self.host.guests.get(guest) == table for guest in group)

        order = sorted(groups, key=lambda group: (is_new(group), group), reverse=True)
        for group in sorted(order, key=lambda group: bool(is_kept(group))):
            if len(self.plan.at(table)) <= seats:
                return
            self.unseat(group)
