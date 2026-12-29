"""Physical bays and the two queues leading into them."""

from dataclasses import dataclass


@dataclass
class Vehicle:
    name: str
    wash: int
    rinse: int
    brush: int | None = None

    def duration(self, stage):
        return self.wash if stage == "W" else self.rinse


@dataclass
class Run:
    vehicle: Vehicle
    ends: int


class Bank:
    """A numbered bank of identical bays, with some bays out of service."""

    def __init__(self, stage, capacity):
        self.stage = stage
        self.numbers = range(1, capacity + 1)
        self.down = set()
        self.running = {}
        self.line = []

    def next_due(self):
        return [run.ends for run in self.running.values()]

    def vacancies(self):
        """Return working, unoccupied bays in dispatch order."""
        return [
            n for n in self.numbers
            if n not in self.down and n not in self.running
        ]

    def finish(self, tick):
        """Detach this tick's completed vehicles in bay order."""
        vehicles = []
        for n in self.numbers:
            run = self.running.get(n)
            if run and run.ends == tick:
                vehicles.append(run.vehicle)
                del self.running[n]
        return vehicles

    def accept(self, vehicle):
        self.line.append(vehicle)

    def start(self, tick, bay):
        """Move the front of the queue into an available bay."""
        vehicle = self.line.pop(0)
        self.running[bay] = Run(vehicle, tick + vehicle.duration(self.stage))
        return vehicle

    def remove_waiting(self, name):
        """Return whether a queue entry was withdrawn."""
        for index, vehicle in enumerate(self.line):
            if vehicle.name == name:
                self.line.pop(index)
                return True
        return False

    def interrupt(self, name):
        """Pull a running vehicle out of its bay."""
        for n, run in self.running.items():
            if run.vehicle.name == name:
                return self.running.pop(n).vehicle
        return None

    def set_online(self, bay, online):
        """A failure ends the current run. A repair only restores capacity."""
        if online:
            self.down.remove(bay)
            return None
        self.down.add(bay)
        run = self.running.pop(bay, None)
        return run.vehicle if run else None

    def occupied(self):
        result = []
        for bay in sorted(self.running):
            run = self.running[bay]
            vehicle = run.vehicle
            result.append([self.stage, bay, vehicle.name, vehicle.brush, run.ends])
        return result

    def unavailable(self):
        return [[self.stage, n] for n in sorted(self.down)]
