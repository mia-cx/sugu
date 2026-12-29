"""Plan moves against the cards as they stand at the start of a command."""

from dataclasses import dataclass, replace


class Rejected(Exception):
    """The entire packing slip stays out of the register."""


@dataclass(frozen=True)
class Card:
    capacity: int
    contents: tuple[str, ...]
    seal: str | None = None

    def display(self, name):
        return [name, list(self.contents), self.seal]


@dataclass
class Change:
    before: dict[str, Card]
    after: dict[str, Card]

    def resources(self):
        """Serial numbers can pass between crates. Track both ends of a change."""
        keys = {("crate", name) for name in self.before}
        for cards in (self.before, self.after):
            for card in cards.values():
                if card.seal is not None:
                    keys.add(("seal", card.seal))
        return keys

    def destination(self, item):
        """Return the new crate only if the object moved."""
        for name, card in self.after.items():
            if item in card.contents and item not in self.before[name].contents:
                return name
        return None


class Register:
    def __init__(self, crates):
        self.cards = {
            name: Card(capacity, tuple(objects))
            for name, capacity, objects in crates
        }
        self.origin = {
            item: name for name, card in self.cards.items() for item in card.contents
        }

    def display(self):
        return [self.cards[name].display(name) for name in sorted(self.cards)]

    def lookup(self, name):
        if name not in self.cards:
            raise Rejected("crate")
        return self.cards[name]

    def fasten(self, name, serial):
        card = self.lookup(name)
        if card.seal is not None:
            raise Rejected("sealed")
        if not card.contents:
            raise Rejected("empty")
        if any(other.seal == serial for other in self.cards.values()):
            raise Rejected("used")
        return Change({name: card}, {name: replace(card, seal=serial)})

    def open(self, name, serial):
        card = self.lookup(name)
        if card.seal != serial:
            raise Rejected("seal")
        return Change({name: card}, {name: replace(card, seal=None)})

    def pack(self, moves):
        """Validate all rows against the same snapshot, then check final loads."""
        touched = {}
        incoming = {}
        moved = set()
        for source, target, items in moves:
            start = self.lookup(source)
            end = self.lookup(target)
            if source == target:
                raise Rejected("same")
            if start.seal is not None or end.seal is not None:
                raise Rejected("sealed")
            touched[source] = start
            touched[target] = end
            for item in items:
                if item in moved:
                    raise Rejected("twice")
                if item not in start.contents:
                    raise Rejected("object")
                moved.add(item)
                incoming.setdefault(target, []).append(item)

        after = {}
        for name, card in touched.items():
            kept = [item for item in card.contents if item not in moved]
            contents = kept + incoming.get(name, [])
            if len(contents) > card.capacity:
                raise Rejected("full")
            after[name] = replace(card, contents=tuple(contents))
        return Change(touched, after)
