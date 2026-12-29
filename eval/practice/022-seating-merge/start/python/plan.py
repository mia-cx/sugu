"""A seating plan, and the edits that people make to it on a phone."""


class Problem(Exception):
    """An edit that can't be made."""


class Plan:
    def __init__(self, tables, guests):
        self.tables = dict(tables)  # name: number of seats
        self.guests = dict(guests)  # name: table, or None without a seat

    def copy(self):
        return Plan(self.tables, self.guests)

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

    def seat(self, guest, table):
        self.need_guest(guest)
        self.need_table(table)
        others = [other for other in self.at(table) if other != guest]
        if len(others) >= self.tables[table]:
            raise Problem("table full")
        self.guests[guest] = table

    def unseat(self, guest):
        self.need_guest(guest)
        self.guests[guest] = None

    def swap(self, one, other):
        self.need_guest(one)
        self.need_guest(other)
        guests = self.guests
        guests[one], guests[other] = guests[other], guests[one]

    def table(self, name, seats):
        if len(self.at(name)) > seats:
            raise Problem("too small")
        self.tables[name] = seats

    def remove(self, table):
        self.need_table(table)
        for guest in self.at(table):
            self.guests[guest] = None
        del self.tables[table]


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
