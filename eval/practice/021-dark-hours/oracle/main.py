"""The desk has one booking per request and can quote alternatives."""

from pricing import NIGHT, Tariff, minute


class Booking:
    def __init__(self, start, tariff):
        self.start = start
        self.end = None
        self.tariff = tariff
        self.paid = 0
        self.closed = False

    def quote(self, end):
        return self.tariff.charge(self.start, end)

    def reserve(self, end):
        if self.end is not None:
            return "booked"
        self.end = end
        self.paid = self.tariff.charge(self.start, end)
        return self.paid

    def extend(self, end):
        if end <= self.end:
            return "short"
        total = self.tariff.charge(self.start, end)
        extra = total - self.paid
        self.end = end
        self.paid = total
        return extra

    def release(self, end):
        if end > self.end:
            return "late"
        final = self.tariff.charge(self.start, end)
        self.closed = True
        return self.paid - final

    def run(self, action, clock):
        end = minute(clock)
        if end > NIGHT or end < self.start:
            return "time"
        if action == "quote":
            return self.quote(end)
        if self.closed:
            return "closed"
        if action == "book":
            return self.reserve(end)
        if self.end is None:
            return "unbooked"
        if action == "extend":
            return self.extend(end)
        return self.release(end)


def solve(value):
    """Return one price, additional charge, refund or rejection per request."""
    booking = Booking(minute(value["start"]), Tariff(value))
    return [booking.run(*command) for command in value["commands"]]
