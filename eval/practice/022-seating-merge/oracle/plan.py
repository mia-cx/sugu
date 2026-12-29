"""A seating plan, and the edits that people make to it on a phone."""


class Problem(Exception):
    """An edit that can't be made."""


class Plan:
    def __init__(self, tables, guests, members=()):
        self.tables = dict(tables)  # name: number of seats
        self.guests = dict(guests)  # name: table, or None without a seat
        self.members = dict(members)  # guest: name of their party, only for those who have one

    def copy(self):
        return Plan(self.tables, self.guests, self.members)

    def parties(self):
        parties = {}
        for guest, party in sorted(self.members.items()):
            parties.setdefault(party, []).append(guest)
        return parties

    def together(self, guest):
        """The guest and everybody else in their party, sorted by name."""
        party = self.members.get(guest)
        return self.parties()[party] if party else [guest]

    def drop_single_members(self):
        """A party of one is no party."""
        for guests in self.parties().values():
            if len(guests) < 2:
                del self.members[guests[0]]

    def place(self, guests, table):
        """Put guests at a table, or at none."""
        for guest in guests:
            self.guests[guest] = table

    def at(self, table):
        return [guest for guest, place in self.guests.items() if place == table]

    def need_guest(self, guest):
        if guest not in self.guests:
            raise Problem("no such guest")

    def need_table(self, table):
        if table not in self.tables:
            raise Problem("no such table")

    def invite(self, guest):
        if guest in self.guests:
            raise Problem("already invited")
        self.guests[guest] = None

    def cancel(self, guest):
        self.need_guest(guest)
        del self.guests[guest]
        self.members.pop(guest, None)
        self.drop_single_members()

    def seat(self, guest, table):
        self.need_guest(guest)
        self.need_table(table)
        group = self.together(guest)
        others = set(self.at(table)) - set(group)
        if len(others) + len(group) > self.tables[table]:
            raise Problem("table full")
        self.place(group, table)

    def unseat(self, guest):
        self.need_guest(guest)
        self.place(self.together(guest), None)

    def swap(self, one, other):
        self.need_guest(one)
        self.need_guest(other)
        groups = self.together(one), self.together(other)
        if groups[0] == groups[1]:
            return
        places = self.guests[one], self.guests[other]
        self.place(groups[0], places[1])
        self.place(groups[1], places[0])
        for table in places:
            if table is not None and len(self.at(table)) > self.tables[table]:
                raise Problem("table full")  # the phone throws this copy of the plan away

    def table(self, name, seats):
        if len(self.at(name)) > seats:
            raise Problem("too small")
        self.tables[name] = seats

    def remove(self, table):
        self.need_table(table)
        self.place(self.at(table), None)
        del self.tables[table]

    def party(self, name, guests):
        if name in self.members.values():
            raise Problem("party exists")
        for guest in guests:
            self.need_guest(guest)
        if any(guest in self.members for guest in guests):
            raise Problem("in a party")
        if len({self.guests[guest] for guest in guests}) > 1:
            raise Problem("not together")
        self.members.update(dict.fromkeys(guests, name))

    def split(self, name):
        if name not in self.members.values():
            raise Problem("no such party")
        for guest in self.parties()[name]:
            del self.members[guest]


class Phone:
    """One person's copy of the plan."""

    def __init__(self, plan):
        self.plan = plan
        self.earlier = []

    def make(self, edits):
        """Make all edits that are possible. Return the others as [number, problem]."""
        problems = []
        for number, edit in enumerate(edits, 1):
            try:
                self.edit(*edit)
            except Problem as problem:
                problems.append([number, str(problem)])
        return problems

    def edit(self, action, *details):
        if action == "undo":
            if not self.earlier:
                raise Problem("nothing to undo")
            self.plan = self.earlier.pop()
            return
        changed = self.plan.copy()
        getattr(changed, action)(*details)
        self.earlier.append(self.plan)
        self.plan = changed
