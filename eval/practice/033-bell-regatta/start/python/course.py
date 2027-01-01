"""Movement and prizes for a straight river course."""

from dataclasses import dataclass


@dataclass
class Course:
    currents: dict
    bells: list

    def landing(self, start, stroke, bonus):
        """Apply one current at the end of the stroke, even if it runs upstream."""
        if stroke == 0:
            return start
        square = start + stroke + bonus
        return max(0, square + self.currents.get(square, 0))

    def wake(self, start, rowing):
        """The water one square behind a moving boat carries the next crew."""
        return int(start + 1 in rowing)

    def advance(self, positions, strokes):
        """Move crews in seat order."""
        landings = list(positions)
        for seat, stroke in enumerate(strokes):
            rowing = {
                position
                for position, card in zip(landings, strokes)
                if card
            }
            start = landings[seat]
            bonus = self.wake(start, rowing)
            landings[seat] = self.landing(start, stroke, bonus)
        return landings

    def crossed(self, landings):
        """Only bells reached for the first time are still on the course."""
        front = max(landings)
        return [
            (square, purse)
            for square, purse in self.bells
            if square <= front
        ]

    def awards(self, landings, marker):
        """Split each purse separately, beginning at the marker each time."""
        leaders = clockwise_leaders(landings, marker)
        awards = []
        for square, purse in self.crossed(landings):
            shares = split(purse, leaders, len(landings))
            awards.append([square, shares])
        return awards

    def remove(self, awards):
        """Bells are listed upriver in increasing square order."""
        self.bells = self.bells[len(awards):]


def clockwise_leaders(positions, marker):
    """List the crews at the front in priority order for odd coins."""
    front = max(positions)
    count = len(positions)
    leaders = []
    for distance in range(count):
        seat = (marker + distance) % count
        if positions[seat] == front:
            leaders.append(seat)
    return leaders


def split(purse, leaders, count):
    """Return one share per crew in fixed seat order."""
    amount, extra = divmod(purse, len(leaders))
    shares = [0] * count
    for place, seat in enumerate(leaders):
        shares[seat] = amount
        if place < extra:
            shares[seat] += 1
    return shares
