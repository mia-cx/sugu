"""Price an observing run on a single night, with 18:00 as minute zero."""

DAY = 24 * 60
DUSK = 18 * 60
NIGHT = 12 * 60
BLOCK = 15


def minute(clock):
    """Translate a wall time to a minute on the desk's overnight scale."""
    hour, mins = map(int, clock.split(":"))
    return (hour * 60 + mins - DUSK) % DAY


class Tariff:
    def __init__(self, value):
        self.minimum = value["minimum"]
        self.lost = set()
        for start, end in value.get("outages", []):
            self.lost.update(range(minute(start), minute(end)))
        self.bands = {0: value["rate"]}
        for clock, price in value["changes"]:
            self.bands[minute(clock)] = price

    def charge(self, start, end):
        """One minimum per booking and a rate fixed at each block opening."""
        usable = [m for m in range(start, end) if m not in self.lost]
        if not usable:
            return 0
        changes = sorted(self.bands.items())
        index = 0
        total = 0
        for opening in usable[::BLOCK]:
            while index + 1 < len(changes) and changes[index + 1][0] <= opening:
                index += 1
            total += changes[index][1]
        return max(self.minimum, total)
