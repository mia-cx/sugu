"""Keep the pellet club's books: the yard, the houses' credit and the rounds under way."""

from dataclasses import dataclass, field

from pricing import price, rate_for, shares


@dataclass
class Round:
    houses: list
    rate: int  # cents per tonne for the total ordered
    holds: list
    on_board: int
    drops: list = field(default_factory=list)
    called_off: bool = False
    paid: list = field(default_factory=list)  # the bills as they stand once the round is over

    def bills(self, rates, trip):
        """Return [house, cents] for every house that got pellets."""
        rate = self.rate if self.called_off else rate_for(rates, sum(self.drops))
        served = [(house, kg) for house, kg in zip(self.houses, self.drops) if kg]
        if not served:
            return []
        parts = shares(0 if self.called_off else trip, len(served))
        return [[house, price(kg, rate) + part] for (house, kg), part in zip(served, parts)]


class Club:
    def __init__(self, value):
        self.yard = value["yard"]
        self.rates = value["rates"]
        self.trip = value["trip"]
        self.credit = dict(value["accounts"])
        self.held = dict.fromkeys(self.credit, 0)
        self.running = {}
        self.over = {}

    def load(self, name, orders):
        total = sum(kg for _, kg in orders)
        if total > self.yard:
            return "yard"
        rate = rate_for(self.rates, total)
        houses = [house for house, _ in orders]
        holds = [price(kg, rate) for _, kg in orders]
        if any(self.credit[house] - self.held[house] < hold for house, hold in zip(houses, holds)):
            return "credit"

        self.yard -= total
        for house, hold in zip(houses, holds):
            self.held[house] += hold
        self.running[name] = Round(houses, rate, holds, total)
        return holds

    def drop(self, tour, kg):
        if len(tour.drops) == len(tour.houses):
            return "no stop"
        if kg > tour.on_board:
            return "tanker"
        tour.drops.append(kg)
        tour.on_board -= kg
        return tour.on_board

    def finish(self, name, tour):
        if len(tour.drops) < len(tour.houses):
            return "unfinished"
        return self.close(name)

    def call_off(self, name, tour):
        tour.called_off = True
        return self.close(name)

    def close(self, name):
        """End a round: collect the bills, free its holds and empty the tanker."""
        tour = self.over[name] = self.running.pop(name)
        self.yard += tour.on_board
        for house, hold in zip(tour.houses, tour.holds):
            self.held[house] -= hold
        tour.paid = tour.bills(self.rates, self.trip)
        for house, cents in tour.paid:
            self.credit[house] -= cents
        return tour.paid

    def correct(self, name, house, kg):
        """Bill a round that is over again and move only the differences."""
        if name in self.running:
            return "running"
        tour = self.over.get(name)
        if tour is None:
            return "no round"
        reached = tour.houses[:len(tour.drops)]
        if house not in reached:
            return "no stop"
        tour.drops[reached.index(house)] = kg
        before = dict(tour.paid)
        tour.paid = tour.bills(self.rates, self.trip)
        after = dict(tour.paid)
        changes = [[h, after.get(h, 0) - before.get(h, 0)] for h in reached]
        changes = [change for change in changes if change[1]]
        for h, difference in changes:
            self.credit[h] -= difference
        return changes

    def apply(self, event):
        action, name, *rest = event
        if action == "load":
            return self.load(name, *rest)
        if action == "correct":
            return self.correct(name, *rest)
        tour = self.running.get(name)
        if tour is None:
            return "no round"
        if action == "drop":
            return self.drop(tour, *rest)
        if action == "finish":
            return self.finish(name, tour)
        return self.call_off(name, tour)


def solve(value):
    """Return the answer to every event and the books at the end."""
    club = Club(value)
    results = [club.apply(event) for event in value["events"]]
    accounts = {house: [credit, club.held[house]] for house, credit in club.credit.items()}
    return {"results": results, "yard": club.yard, "accounts": accounts}
