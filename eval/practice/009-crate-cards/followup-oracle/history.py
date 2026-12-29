"""The active slips keep their original command numbers."""


class Journal:
    def __init__(self, register):
        self.register = register
        self.active = {}
        self.receipts = {}

    def invalidate(self, changes):
        """Later work permanently voids receipts on the same crates or seals."""
        touched = set().union(*(c.resources() for c in changes))
        for key, slips in list(self.receipts.items()):
            if any(touched.intersection(c.resources()) for c in slips.values()):
                del self.receipts[key]

    def record(self, number, change):
        """Apply one successful slip."""
        self.invalidate([change])
        self.register.cards.update(change.after)
        self.active[number] = change
        return "ok"

    def route(self, item):
        """A card's route includes only transfers still on the books."""
        origin = self.register.origin.get(item)
        if origin is None:
            return []
        visits = [[0, origin]]
        for number in sorted(self.active):
            destination = self.active[number].destination(item)
            if destination is not None:
                visits.append([number, destination])
        return visits

    def seal_log(self, serial):
        """Show each surviving use and release of this particular seal."""
        events = []
        for number in sorted(self.active):
            change = self.active[number]
            for name, card in change.before.items():
                if card.seal == serial:
                    events.append([number, "open", name])
                if change.after[name].seal == serial:
                    events.append([number, "seal", name])
        return events

    def affected(self, number):
        """Find the active slips that must be taken back with this one."""
        resources = self.active[number].resources()
        result = [number]
        for later in sorted(self.active):
            if later <= number:
                continue
            used = self.active[later].resources()
            if resources.intersection(used):
                result.append(later)
                resources.update(used)
        return result

    def undo(self, number, receipt):
        """Roll back newest first so an earlier card wins on overlap."""
        if number not in self.active:
            return "inactive"
        affected = self.affected(number)
        slips = {key: self.active[key] for key in affected}
        self.invalidate(slips.values())
        self.receipts[receipt] = slips
        for key in reversed(affected):
            change = self.active.pop(key)
            self.register.cards.update(change.before)
        return affected

    def reinstate(self, receipt):
        """Reapply saved slips at their original positions in the ledger."""
        if receipt not in self.receipts:
            return "void"
        slips = self.receipts.pop(receipt)
        self.invalidate(slips.values())
        for key, change in slips.items():
            self.register.cards.update(change.after)
            self.active[key] = change
        return list(slips)
