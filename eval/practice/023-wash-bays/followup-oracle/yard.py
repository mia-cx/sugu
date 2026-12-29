"""Fleet dispatch. Events at one tick settle before any bay is filled."""

from bays import Bank, Vehicle
from brushes import Brushes


class Yard:
    def __init__(self, config):
        self.wash = Bank("W", config["wash"])
        self.rinse = Bank("R", config["rinse"])
        self.brushes = Brushes(config["brushes"], config["delay"])
        self.names = set()
        self.log = []
        self.tick = 0

    def emit(self, *row):
        self.log.append([self.tick, *row])

    def release(self, vehicle):
        if vehicle.brush is not None:
            self.emit("cleaning", vehicle.brush)
            self.brushes.receive(self.tick, vehicle)

    def complete(self):
        """Settle equipment returns, departures and transfers in that order."""
        for number in self.brushes.release(self.tick):
            self.emit("clean", number)
        for vehicle in self.rinse.finish(self.tick):
            self.emit("done", vehicle.name)
            self.release(vehicle)
        for vehicle in self.wash.finish(self.tick):
            self.emit("ready", vehicle.name)
            self.rinse.accept(vehicle)

    def arrive(self, name, wash, rinse):
        if name in self.names:
            self.emit("duplicate", name)
            return
        self.names.add(name)
        self.wash.accept(Vehicle(name, wash, rinse))
        self.emit("queued", name)

    def cancel(self, name):
        vehicle = self.wash.withdraw(name) or self.rinse.withdraw(name)
        if not vehicle:
            self.emit("absent", name)
            return
        self.emit("cancel", name)
        self.release(vehicle)

    def equipment(self, action, stage, bay):
        bank = self.wash if stage == "W" else self.rinse
        if bay not in bank.numbers:
            self.emit("invalid", stage, bay)
            return
        online = action == "up"
        if online != (bay in bank.down):
            self.emit("unchanged", stage, bay)
            return
        self.emit(action, stage, bay)
        vehicle = bank.set_online(bay, online)
        if vehicle:
            self.emit("failed", vehicle.name)
            self.release(vehicle)

    def expedite(self, name):
        for bank in (self.wash, self.rinse):
            active = [run.vehicle for run in bank.running.values()]
            for vehicle in bank.line + active:
                if vehicle.name == name:
                    self.emit("already" if vehicle.urgent else "urgent", name)
                    vehicle.urgent = True
                    return
        self.emit("absent", name)

    def handle(self, event):
        _, action, *args = event
        if action == "arrive":
            self.arrive(*args)
        elif action == "rush":
            self.expedite(*args)
        elif action == "cancel":
            self.cancel(*args)
        else:
            self.equipment(action, *args)

    def dispatch(self):
        """Give rinse bays their waiting vehicles before issuing new brushes."""
        for bank in (self.rinse, self.wash):
            for bay in bank.vacancies():
                if not bank.line:
                    break
                if bank is self.wash and not self.brushes.clean:
                    break
                vehicle = bank.start(self.tick, bay)
                if bank is self.wash:
                    self.brushes.issue(vehicle)
                self.emit("start", bank.stage, bay, vehicle.name, vehicle.brush)

    def deadlines(self):
        """Only live runs and cleaning cycles can wake an idle yard."""
        return [
            *self.brushes.drying.values(),
            *self.rinse.next_due(),
            *self.wash.next_due(),
        ]

    def report(self):
        return {
            "log": self.log,
            "waiting": [vehicle.name for vehicle in self.wash.line],
            "transfer": [[vehicle.name, vehicle.brush] for vehicle in self.rinse.line],
            "running": self.wash.occupied() + self.rinse.occupied(),
            "down": self.wash.unavailable() + self.rinse.unavailable(),
            "clean": sorted(self.brushes.clean),
            "cleaning": self.brushes.schedule(),
        }
