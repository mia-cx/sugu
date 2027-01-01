"""Keep a volunteer's place in a tray of index cards."""


class Tray:
    """The open cards, each linked to its neighbours. Card 0 closes the ring."""

    def __init__(self, cards, done):
        self.gone = [False] * (cards + 1)
        for card in done:
            self.gone[card] = True
        ring = [0, *(card for card in range(1, cards + 1) if not self.gone[card])]
        self.lower = [0] * (cards + 1)
        self.higher = [0] * (cards + 1)
        for card, following in zip(ring, ring[1:] + ring[:1]):
            self.higher[card] = following
            self.lower[following] = card
        self.focus = self.higher[0]
        self.ticks = len(done)
        self.undoable = []  # the cards ticked in this session

    def press(self, key, *target):
        """Carry out one command that doesn't read anything out."""
        if key == "undo":
            self.undo()
        if key == "undo" or not self.focus:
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
            if not self.gone[target[0]]:
                self.focus = target[0]
        elif key == "tick":
            self.tick()

    def tick(self):
        card = self.focus
        lower, higher = self.lower[card], self.higher[card]
        self.higher[lower], self.lower[higher] = higher, lower
        self.gone[card] = True  # it keeps its links for an undo
        self.focus = higher or lower
        self.ticks += 1
        self.undoable.append(card)

    def undo(self):
        """Ticks are taken back in reverse, so the old neighbours are neighbours again."""
        if not self.undoable:
            return
        card = self.undoable.pop()
        self.gone[card] = False
        lower, higher = self.lower[card], self.higher[card]
        self.higher[lower] = self.lower[higher] = self.focus = card
        self.ticks -= 1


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
