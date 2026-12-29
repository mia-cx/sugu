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
        self.rate = value["rate"]

    def charge(self, start, end):
        """One minimum per booking and a flat rate for each started block."""
        if start == end:
            return 0
        blocks = (end - start + BLOCK - 1) // BLOCK
        return max(self.minimum, blocks * self.rate)
