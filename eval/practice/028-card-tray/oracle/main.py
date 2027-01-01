"""Keep a volunteer's place in a tray of index cards."""


class Tray:
    """The open cards, each linked to its neighbours. Card 0 closes the ring."""

    def __init__(self, cards, done):
        gone = set(done)
        ring = [0, *(card for card in range(1, cards + 1) if card not in gone)]
        self.lower = [None] * (cards + 1)  # None marks a card that's gone
        self.higher = [None] * (cards + 1)
        for card, following in zip(ring, ring[1:] + ring[:1]):
            self.higher[card] = following
            self.lower[following] = card
        self.focus = self.higher[0]
        self.ticks = len(gone)

    def press(self, key, *target):
        """Carry out one command that doesn't read anything out."""
        if not self.focus:
            return
        if key == "down":
            self.focus = self.higher[self.focus] or self.focus
        elif key == "up":
            self.focus = self.lower[self.focus] or self.focus
        elif key == "first":
            self.focus = self.higher[0]
        elif key == "last":
            self.focus = self.lower[0]
        elif key == "click":
            if self.higher[target[0]] is not None:
                self.focus = target[0]
        elif key == "tick":
            self.tick()

    def tick(self):
        card = self.focus
        lower, higher = self.lower[card], self.higher[card]
        self.higher[lower], self.lower[higher] = higher, lower
        self.higher[card] = self.lower[card] = None
        self.focus = higher or lower
        self.ticks += 1


def solve(value):
    """Return what was read out and how many cards are ticked at the end."""
    tray = Tray(value["cards"], value["done"])
    read = []
    for key in value["keys"]:
        if key[0] == "read":
            read.append(tray.focus)
        else:
            tray.press(*key)
    return {"read": read, "done": tray.ticks}
