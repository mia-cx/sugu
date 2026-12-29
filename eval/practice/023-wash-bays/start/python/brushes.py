"""A brush stays with one vehicle until it leaves the line."""

from dataclasses import dataclass, field


@dataclass
class Brushes:
    size: int
    delay: int
    drying: dict[int, int] = field(default_factory=dict)

    def __post_init__(self):
        self.clean = set(range(1, self.size + 1))

    def issue(self, vehicle):
        """Assign the lowest clean brush when a wash starts."""
        number = min(self.clean)
        self.clean.remove(number)
        vehicle.brush = number

    def receive(self, tick, vehicle):
        """Queue a used brush for cleaning, including after a partial run."""
        if vehicle.brush is not None:
            self.drying[vehicle.brush] = tick + self.delay

    def release(self, tick):
        """Return brushes due now, in brush order."""
        ready = sorted(
            number for number, due in self.drying.items()
            if due == tick
        )
        for number in ready:
            del self.drying[number]
            self.clean.add(number)
        return ready

    def schedule(self):
        return [[number, self.drying[number]] for number in sorted(self.drying)]
