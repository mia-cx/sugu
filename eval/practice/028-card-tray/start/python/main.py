"""Keep a volunteer's place in a tray of index cards."""


class Tray:
    def __init__(self, cards, done):
        self.cards = cards
        self.ticked = [False] * (cards + 1)  # position 0 is unused
        for card in done:
            self.ticked[card] = True
        self.focus = 1

    def press(self, key, *target):
        """Carry out one command that doesn't read anything out."""
        if key == "down":
            self.focus = min(self.focus + 1, self.cards)
        elif key == "up":
            self.focus = max(self.focus - 1, 1)
        elif key == "first":
            self.focus = 1
        elif key == "last":
            self.focus = self.cards
        elif key == "click":
            self.focus = target[0]
        elif key == "tick":
            self.ticked[self.focus] = not self.ticked[self.focus]


def solve(value):
    """Return what was read out and how many cards are ticked at the end."""
    tray = Tray(value["cards"], value["done"])
    read = []
    for key in value["keys"]:
        if key[0] == "read":
            read.append(tray.focus)
        else:
            tray.press(*key)
    return {"read": read, "done": sum(tray.ticked)}
